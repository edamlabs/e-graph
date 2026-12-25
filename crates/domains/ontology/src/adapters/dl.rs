//! The OWL 2 DL reasoner, built only with the `reason` feature: rustdl and horned-owl stay out of a build without it.

use std::borrow::Cow;

use horned_owl::io::ParserConfiguration;
use horned_owl::io::rdf::reader::{ConcreteRcRDFOntology, read};
use horned_owl::model::{ClassExpression, Component, RcStr};
use horned_owl::ontology::set::SetOntology;
use oxrdf::Triple;
use oxrdfio::{RdfFormat, RdfParser, RdfSerializer};

use crate::adapters::owl::OwlAdapter;
use crate::adapters::{RdfAdapter, Syntax};
use crate::bank;

/// The OWL 2 DL reasoner over a file and what it imports: the named classes it proves empty. RDF reaches it as RDF/XML,
/// the other syntaxes through their horned-owl readers; reasoning is complete and unbounded, never cut by a clock.
pub struct DlAdapter;

impl DlAdapter {
    fn xml(bytes: &[u8]) -> Result<Cow<'_, [u8]>, String> {
        let body = bytes.strip_prefix(bank::BOM).unwrap_or(bytes);
        let format = match RdfAdapter::sniff(bytes) {
            Syntax::Rdf(RdfFormat::RdfXml) => return Ok(Cow::Borrowed(body)),
            Syntax::Rdf(format) => format,
            Syntax::Foreign(name) => return Err(format!("{name}: not read as RDF")),
        };
        let mut xml = RdfSerializer::from_format(RdfFormat::RdfXml).for_writer(Vec::new());
        RdfParser::from_format(format).for_slice(body).try_for_each(|quad| {
            let quad = quad.map_err(|e| e.to_string())?;
            xml.serialize_triple(&Triple::from(quad)).map_err(|e| e.to_string())
        })?;
        xml.finish().map(Cow::Owned).map_err(|e| e.to_string())
    }

    /// The widest cardinality a class expression states, through every expression it nests.
    fn widest(ce: &ClassExpression<RcStr>) -> u32 {
        match ce {
            ClassExpression::ObjectIntersectionOf(all) | ClassExpression::ObjectUnionOf(all) => {
                all.iter().map(Self::widest).max().unwrap_or(0)
            }
            ClassExpression::ObjectComplementOf(bce)
            | ClassExpression::ObjectSomeValuesFrom { bce, .. }
            | ClassExpression::ObjectAllValuesFrom { bce, .. } => Self::widest(bce),
            ClassExpression::ObjectMinCardinality { n, bce, .. }
            | ClassExpression::ObjectMaxCardinality { n, bce, .. }
            | ClassExpression::ObjectExactCardinality { n, bce, .. } => (*n).max(Self::widest(bce)),
            ClassExpression::DataMinCardinality { n, .. }
            | ClassExpression::DataMaxCardinality { n, .. }
            | ClassExpression::DataExactCardinality { n, .. } => *n,
            _ => 0,
        }
    }

    /// The class expressions an axiom states.
    fn expressions(component: &Component<RcStr>) -> Vec<&ClassExpression<RcStr>> {
        match component {
            Component::SubClassOf(s) => vec![&s.sub, &s.sup],
            Component::EquivalentClasses(c) => c.0.iter().collect(),
            Component::DisjointClasses(c) => c.0.iter().collect(),
            Component::DisjointUnion(c) => c.1.iter().collect(),
            Component::ClassAssertion(a) => vec![&a.ce],
            Component::ObjectPropertyDomain(d) => vec![&d.ce],
            Component::ObjectPropertyRange(r) => vec![&r.ce],
            Component::DataPropertyDomain(d) => vec![&d.ce],
            _ => Vec::new(),
        }
    }

    /// Refuses an ontology whose cardinality restrictions exceed what the reasoner can hold: it allocates per unit of
    /// a bound, and 10^6 asks for terabytes.
    fn bounded(ontology: &SetOntology<RcStr>) -> Result<(), String> {
        let widest = (ontology.iter())
            .flat_map(|annotated| Self::expressions(&annotated.component))
            .map(Self::widest)
            .max()
            .unwrap_or(0);
        (u64::from(widest) <= bank::CARDINALITY_CAP)
            .then_some(())
            .ok_or_else(|| {
                format!(
                    "a cardinality of {widest} exceeds the reasoner's cap of {}",
                    bank::CARDINALITY_CAP
                )
            })
    }

    /// One file read into the reasoner's model, whatever its syntax: RDF through RDF/XML, the others by their reader.
    fn ontology(bytes: &[u8]) -> Result<SetOntology<RcStr>, String> {
        match RdfAdapter::sniff(bytes) {
            Syntax::Rdf(_) => {
                let xml = Self::xml(bytes)?;
                let (rdf, _): (ConcreteRcRDFOntology, _) =
                    read(&mut xml.as_ref(), ParserConfiguration::default().into()).map_err(|e| e.to_string())?;
                Ok(rdf.into())
            }
            Syntax::Foreign(name) => OwlAdapter::ontology(bytes, name),
        }
    }

    /// The named classes proved empty when `files` (path, bytes) are reasoned over as one ontology — the first file
    /// with what it imports — sorted, `owl:Nothing` aside; why they could not be classified otherwise.
    ///
    /// # Errors
    /// A file does not parse (an imported one named by its path), states a cardinality past the cap, or holds a
    /// construct the reasoner does not support.
    pub fn unsatisfiable(self, files: &[(&str, &[u8])]) -> Result<Vec<String>, String> {
        let mut ontology = SetOntology::<RcStr>::default();
        files.iter().enumerate().try_for_each(|(i, (path, bytes))| {
            Self::ontology(bytes).map(|one| ontology.extend(one)).map_err(|why| {
                if i == 0 {
                    why
                } else {
                    format!("{} {path}: {why}", bank::IMPORTED)
                }
            })
        })?;
        Self::bounded(&ontology)?;
        let classified = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| rustdl::classify(&ontology)))
            .map_err(|_| "the reasoner panicked".to_owned())?
            .map_err(|e| e.to_string())?;
        Ok(classified
            .unsatisfiable_classes()
            .into_iter()
            .filter(|c| *c != bank::OWL_NOTHING)
            .map(str::to_owned)
            .collect())
    }
}

#[cfg(test)]
mod tests;
