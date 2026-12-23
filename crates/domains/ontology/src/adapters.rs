//! One file's bytes read as RDF into its facts: the syntax sniffed from the content, never from the extension (the
//! corpus holds functional syntax in `.owl` and Turtle in `.rdf`), the triples streamed once.

use std::collections::{HashMap, HashSet};

use oxrdf::vocab::{rdf, rdfs};
use oxrdf::{BlankNode, NamedOrBlankNode, Term};
use std::borrow::Cow;

use oxrdf::Triple;
use oxrdfio::{JsonLdProfileSet, RdfFormat, RdfParser, RdfSerializer};
use rustdl::horned_owl::io::ParserConfiguration;
use rustdl::horned_owl::io::rdf::reader::{ConcreteRcRDFOntology, read};
use rustdl::horned_owl::model::RcStr;
use rustdl::horned_owl::ontology::set::SetOntology;

use crate::bank;
use kernel::model::graph::Severity;
use purrdf_shapes::ShapesImports;
use purrdf_shapes::engine::validate_dataset;
use purrdf_shapes::report::Severity as Level;
use purrdf_shapes::shapes::from_dataset_with_base;
use purrdf_shapes::term::Term as Node;
use purrdf_shapes::text_ingest::parse_ntriples_to_dataset;

use crate::facts::{Facts, Kind, Property, Restriction, Violation};

/// How many bytes the sniff looks at.
const HEAD: usize = 4096;

/// What a file's first bytes say it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Syntax {
    Rdf(RdfFormat),
    /// A syntax the domain recognises and does not read yet, by its name.
    Foreign(&'static str),
}

/// What the stream collects before it is folded into [`Facts`].
#[derive(Default)]
struct Collected {
    facts: Facts,
    classes: HashSet<String>,
    labelled: HashSet<String>,
    kinds: Vec<(String, Kind)>,
    domains: HashMap<String, String>,
    blank_supers: Vec<(String, String)>,
    on: HashMap<String, String>,
    some: HashMap<String, String>,
    /// Some subject, named or blank, is typed by a class that is not vocabulary: the file holds instance data.
    instances: bool,
}

impl Collected {
    fn read_class(&mut self, iri: &str) {
        self.classes
            .insert(iri.to_owned())
            .then(|| self.facts.classes.push(iri.to_owned()));
    }

    fn read_type(&mut self, subject: &str, object: &str) {
        let kind = match object {
            bank::OWL_CLASS | bank::RDFS_CLASS => return self.read_class(subject),
            bank::OWL_DEPRECATED_CLASS => {
                self.read_class(subject);
                return self.facts.deprecated.push(subject.to_owned());
            }
            bank::OWL_DEPRECATED_PROPERTY => return self.facts.deprecated.push(subject.to_owned()),
            bank::OWL_ONTOLOGY => {
                self.facts.ontology.get_or_insert_with(|| subject.to_owned());
                return;
            }
            bank::OWL_OBJECT_PROPERTY => Kind::Object,
            bank::OWL_DATATYPE_PROPERTY => Kind::Data,
            bank::OWL_ANNOTATION_PROPERTY => Kind::Annotation,
            _ if object == rdf::PROPERTY.as_str() => Kind::Object,
            _ if object.starts_with(bank::SH) => {
                self.facts.shapes = true;
                return;
            }
            _ if bank::VOCABULARIES.iter().any(|ns| object.starts_with(ns)) => return,
            _ => {
                self.instances = true;
                return self.facts.individuals.push((subject.to_owned(), object.to_owned()));
            }
        };
        self.kinds.push((subject.to_owned(), kind));
    }

    fn read_label(&mut self, subject: &str, label: &str) {
        self.labelled
            .insert(subject.to_owned())
            .then(|| self.facts.labels.push((subject.to_owned(), label.to_owned())));
    }

    fn read(&mut self, subject: NamedOrBlankNode, predicate: &str, object: Term) {
        self.facts.triples += 1;
        self.facts.shapes |= predicate.starts_with(bank::SH);
        match (subject, object) {
            (NamedOrBlankNode::NamedNode(s), Term::NamedNode(o)) if predicate == rdf::TYPE.as_str() => {
                self.read_type(s.as_str(), o.as_str());
            }
            (NamedOrBlankNode::BlankNode(_), Term::NamedNode(o)) if predicate == rdf::TYPE.as_str() => {
                let object = o.as_str();
                self.facts.shapes |= object.starts_with(bank::SH);
                self.instances |=
                    !bank::VOCABULARIES.iter().any(|ns| object.starts_with(ns)) && !object.starts_with(bank::SH);
            }
            (NamedOrBlankNode::NamedNode(s), Term::NamedNode(o)) if predicate == rdfs::SUB_CLASS_OF.as_str() => {
                self.read_class(s.as_str());
                self.read_class(o.as_str());
                self.facts.supers.push((s.as_str().to_owned(), o.as_str().to_owned()));
            }
            (NamedOrBlankNode::NamedNode(s), Term::BlankNode(o)) if predicate == rdfs::SUB_CLASS_OF.as_str() => {
                self.read_class(s.as_str());
                self.blank_supers.push((s.as_str().to_owned(), o.as_str().to_owned()));
            }
            (NamedOrBlankNode::NamedNode(s), Term::NamedNode(o)) if predicate == rdfs::DOMAIN.as_str() => {
                self.domains
                    .entry(s.as_str().to_owned())
                    .or_insert_with(|| o.as_str().to_owned());
            }
            (NamedOrBlankNode::NamedNode(_), Term::NamedNode(o)) if predicate == bank::OWL_IMPORTS => {
                self.facts.imports.push(o.as_str().to_owned());
            }
            (NamedOrBlankNode::NamedNode(s), Term::Literal(l))
                if predicate == rdfs::LABEL.as_str() || predicate == bank::SKOS_PREF_LABEL =>
            {
                self.read_label(s.as_str(), l.value());
            }
            (NamedOrBlankNode::NamedNode(s), Term::Literal(l)) if predicate == bank::OWL_DEPRECATED => {
                (l.value() == "true").then(|| self.facts.deprecated.push(s.as_str().to_owned()));
            }
            (NamedOrBlankNode::BlankNode(b), Term::NamedNode(o)) if predicate == bank::OWL_ON_PROPERTY => {
                self.on.insert(b.as_str().to_owned(), o.as_str().to_owned());
            }
            (NamedOrBlankNode::BlankNode(b), Term::NamedNode(o)) if predicate == bank::OWL_SOME_VALUES_FROM => {
                self.some.insert(b.as_str().to_owned(), o.as_str().to_owned());
            }
            _ => {}
        }
    }

    /// The collected statements as facts: restrictions built, a filler registered as the class its place makes it.
    fn fold(mut self) -> Facts {
        let restrictions: Vec<Option<Restriction>> = (self.blank_supers.iter())
            .map(|(class, blank)| {
                self.on
                    .get(blank)
                    .zip(self.some.get(blank))
                    .map(|(property, filler)| Restriction {
                        class: class.clone(),
                        property: property.clone(),
                        filler: filler.clone(),
                    })
            })
            .collect();
        self.facts.dropped = restrictions.iter().filter(|r| r.is_none()).count();
        self.facts.restrictions = restrictions.into_iter().flatten().collect();
        let fresh: Vec<String> = (self.facts.restrictions.iter())
            .filter(|r| self.classes.insert(r.filler.clone()))
            .map(|r| r.filler.clone())
            .collect();
        self.facts.classes.extend(fresh);
        let mut seen = HashSet::new();
        self.facts.properties = (self.kinds.into_iter())
            .filter(|(iri, _)| seen.insert(iri.clone()))
            .map(|(iri, kind)| Property {
                domain: self.domains.get(&iri).cloned(),
                iri,
                kind,
            })
            .collect();
        self.facts
    }
}

/// The RDF reader of the ontology domain.
#[derive(Debug, Clone, Copy, Default)]
pub struct RdfAdapter;

impl RdfAdapter {
    fn sniff_head(bytes: &[u8]) -> &str {
        let body = bytes.strip_prefix(bank::BOM).unwrap_or(bytes);
        let head = &body[..body.len().min(HEAD)];
        std::str::from_utf8(head)
            .unwrap_or_else(|e| std::str::from_utf8(&head[..e.valid_up_to()]).unwrap_or_default())
            .trim_start()
    }

    /// The syntax of a file by its first bytes.
    #[must_use]
    pub fn sniff(bytes: &[u8]) -> Syntax {
        let head = Self::sniff_head(bytes);
        let foreign = bank::FOREIGN
            .iter()
            .find(|(start, _)| head.starts_with(start) || (start.starts_with(bank::XML) && head.contains(start)));
        match foreign {
            Some(&(_, name)) if !head.contains("rdf:RDF") => Syntax::Foreign(name),
            _ if head.starts_with(bank::XML) => Syntax::Rdf(RdfFormat::RdfXml),
            _ if bank::JSON.iter().any(|j| head.starts_with(j)) => Syntax::Rdf(RdfFormat::JsonLd {
                profile: JsonLdProfileSet::empty(),
            }),
            _ => Syntax::Rdf(RdfFormat::Turtle),
        }
    }

    /// The facts of one file; a syntax error stops the read and is kept beside what came before it.
    #[must_use]
    pub fn read(self, bytes: &[u8]) -> Facts {
        let format = match Self::sniff(bytes) {
            Syntax::Rdf(format) => format,
            Syntax::Foreign(name) => {
                return Facts {
                    error: Some(format!("{name}: not read as RDF")),
                    ..Facts::default()
                };
            }
        };
        let body = bytes.strip_prefix(bank::BOM).unwrap_or(bytes);
        let mut collected = Collected::default();
        let mut quads = RdfParser::from_format(format).for_slice(body);
        let error = quads.find_map(|quad| match quad {
            Ok(quad) => {
                collected.read(quad.subject, quad.predicate.as_str(), quad.object);
                None
            }
            Err(e) => Some(e.to_string()),
        });
        let keep = collected.facts.shapes || collected.instances;
        let facts = collected.fold();
        let statements = keep.then(|| body.to_vec());
        Facts {
            error,
            statements,
            ..facts
        }
    }

    /// A file's triples up to its first fault, blank nodes named `<prefix>b0`, `<prefix>b1`… by first appearance, so
    /// the same bytes always give the same triples and two files never share a blank node.
    #[must_use]
    pub fn statements(bytes: &[u8], prefix: &str) -> Vec<Triple> {
        let body = bytes.strip_prefix(bank::BOM).unwrap_or(bytes);
        let Syntax::Rdf(format) = Self::sniff(bytes) else {
            return Vec::new();
        };
        let mut minted: HashMap<String, BlankNode> = HashMap::new();
        let mut mint = |blank: &BlankNode| {
            let next = minted.len();
            minted
                .entry(blank.as_str().to_owned())
                .or_insert_with(|| BlankNode::new_unchecked(format!("{prefix}b{next}")))
                .clone()
        };
        RdfParser::from_format(format)
            .for_slice(body)
            .map_while(Result::ok)
            .map(|quad| {
                let subject = match quad.subject {
                    NamedOrBlankNode::BlankNode(b) => NamedOrBlankNode::BlankNode(mint(&b)),
                    iri @ NamedOrBlankNode::NamedNode(_) => iri,
                };
                let object = match quad.object {
                    Term::BlankNode(b) => Term::BlankNode(mint(&b)),
                    other => other,
                };
                Triple::new(subject, quad.predicate, object)
            })
            .collect()
    }
}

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

/// The SHACL validator over the tree's statements, one graph serving as data and as shapes, as the W3C suite does.
pub struct ShaclAdapter;

impl ShaclAdapter {
    fn show(node: &Node) -> String {
        match node {
            Node::NamedNode(iri) => iri.as_str().to_owned(),
            Node::Literal(literal) => literal.value().to_owned(),
            _ => bank::ANONYMOUS.to_owned(),
        }
    }

    fn severity(level: &Level) -> Severity {
        match level {
            Level::Violation => Severity::Error,
            Level::Warning => Severity::Warning,
            _ => Severity::Info,
        }
    }

    /// Every result of validating `statements` (N-Triples) against the shapes it holds, sorted.
    ///
    /// # Errors
    /// The statements do not parse, a shape is not one the validator supports, or validation fails.
    pub fn violations(self, statements: &str) -> Result<Vec<Violation>, String> {
        let dataset = parse_ntriples_to_dataset(statements).map_err(|e| format!("{e:?}"))?;
        let shapes = from_dataset_with_base(&dataset, None, &[], None, None, &ShapesImports::default())
            .map_err(|e| format!("{e:?}"))?;
        let report = validate_dataset(&dataset, &shapes).map_err(|e| format!("{e:?}"))?;
        let mut violations: Vec<Violation> = (report.results.iter())
            .map(|r| Violation {
                focus: Self::show(&r.focus_node),
                component: r.source_constraint_component.as_str().to_owned(),
                path: r.result_path.as_ref().map(Self::show),
                value: r.value.as_ref().map(Self::show),
                severity: Self::severity(&r.severity),
                message: r.messages.first().map(|m| m.value().to_owned()),
            })
            .collect();
        violations.sort();
        Ok(violations)
    }
}

#[cfg(test)]
mod tests;
