//! The OWL 2 DL reasoner, built only with the `reason` feature: rustdl and horned-owl stay out of a build without it.

use std::borrow::Cow;

use oxrdf::{Term, Triple};
use oxrdfio::{RdfFormat, RdfParser, RdfSerializer};
use rustdl::horned_owl::io::ParserConfiguration;
use rustdl::horned_owl::io::rdf::reader::{ConcreteRcRDFOntology, read};
use rustdl::horned_owl::model::RcStr;
use rustdl::horned_owl::ontology::set::SetOntology;

use crate::adapters::{RdfAdapter, Syntax};
use crate::bank;

/// The OWL 2 DL reasoner over one file: the named classes it proves empty. Its reader takes RDF/XML only, so any
/// other RDF syntax is rewritten to it first; reasoning is complete and unbounded, never cut by a clock.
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

    /// Refuses a file whose cardinality restrictions exceed what the reasoner can hold.
    fn bounded(bytes: &[u8]) -> Result<(), String> {
        let Syntax::Rdf(format) = RdfAdapter::sniff(bytes) else {
            return Ok(());
        };
        let body = bytes.strip_prefix(bank::BOM).unwrap_or(bytes);
        let over = RdfParser::from_format(format)
            .for_slice(body)
            .map_while(Result::ok)
            .filter(|q| bank::OWL_CARDINALITIES.contains(&q.predicate.as_str()))
            .find_map(|q| match q.object {
                Term::Literal(l) => l
                    .value()
                    .parse::<u64>()
                    .map_or(Some(u64::MAX), |n| (n > bank::CARDINALITY_CAP).then_some(n)),
                _ => None,
            });
        over.map_or(Ok(()), |n| {
            Err(format!(
                "a cardinality of {n} exceeds the reasoner's cap of {}",
                bank::CARDINALITY_CAP
            ))
        })
    }

    /// The file's named classes proved empty, sorted, `owl:Nothing` aside; why it could not be classified otherwise.
    ///
    /// # Errors
    /// The file is not RDF, does not parse, or holds a construct the reasoner does not support.
    pub fn unsatisfiable(self, bytes: &[u8]) -> Result<Vec<String>, String> {
        Self::bounded(bytes)?;
        let xml = Self::xml(bytes)?;
        let (rdf, _): (ConcreteRcRDFOntology, _) =
            read(&mut xml.as_ref(), ParserConfiguration::default().into()).map_err(|e| e.to_string())?;
        let ontology: SetOntology<RcStr> = rdf.into();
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
