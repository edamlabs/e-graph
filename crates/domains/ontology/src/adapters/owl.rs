//! The OWL syntaxes beside RDF — functional, Manchester, OWL/XML and OBO — read by horned-owl into the facts the RDF
//! reader gives, built only with the `owl` feature. Each reader streams the file's axioms in the order it states them,
//! so a fault keeps everything before it, as the RDF reader does; no import is ever fetched.

use std::collections::{HashMap, HashSet};

use horned_owl::error::HornedError;
use horned_owl::io::{ParserConfiguration, StreamComponent, obo, ofn, omn, owx};
use horned_owl::model::{
    AnnotatedComponent, AnnotationSubject, AnnotationValue, ClassExpression, Component, Individual, MutableOntology,
    ObjectPropertyExpression, RcStr,
};
use horned_owl::ontology::set::SetOntology;
use oxrdf::vocab::rdfs;

use crate::bank;
use crate::facts::{Facts, Kind, Property, Restriction};

/// What the stream collects before it is folded into [`Facts`].
#[derive(Default)]
struct Collected {
    facts: Facts,
    classes: HashSet<String>,
    labelled: HashSet<String>,
    kinds: Vec<(String, Kind)>,
    domains: HashMap<String, String>,
}

impl Collected {
    fn read_class(&mut self, iri: &str) {
        self.classes
            .insert(iri.to_owned())
            .then(|| self.facts.classes.push(iri.to_owned()));
    }

    fn read_label(&mut self, subject: &str, label: &str) {
        self.labelled
            .insert(subject.to_owned())
            .then(|| self.facts.labels.push((subject.to_owned(), label.to_owned())));
    }

    fn read_domain(&mut self, property: &str, domain: &ClassExpression<RcStr>) {
        if let ClassExpression::Class(class) = domain {
            self.domains
                .entry(property.to_owned())
                .or_insert_with(|| (***class).to_owned());
        }
    }

    /// `sub ⊑ sup`: a named superclass, an existential restriction over a named property and class, or a superclass
    /// the domain does not draw, counted in `dropped`.
    fn read_subclass(&mut self, sub: &ClassExpression<RcStr>, sup: &ClassExpression<RcStr>) {
        let ClassExpression::Class(sub) = sub else { return };
        let sub = (***sub).to_owned();
        self.read_class(&sub);
        match sup {
            ClassExpression::Class(sup) => {
                self.read_class(sup);
                self.facts.supers.push((sub, (***sup).to_owned()));
            }
            ClassExpression::ObjectSomeValuesFrom {
                ope: ObjectPropertyExpression::ObjectProperty(property),
                bce,
            } => match &**bce {
                ClassExpression::Class(filler) => self.facts.restrictions.push(Restriction {
                    class: sub,
                    property: (***property).to_owned(),
                    filler: (***filler).to_owned(),
                }),
                _ => self.facts.dropped += 1,
            },
            _ => self.facts.dropped += 1,
        }
    }

    fn read_annotation(&mut self, subject: &AnnotationSubject<RcStr>, property: &str, value: &AnnotationValue<RcStr>) {
        let (AnnotationSubject::IRI(subject), AnnotationValue::Literal(literal)) = (subject, value) else {
            return;
        };
        match property {
            _ if property == rdfs::LABEL.as_str() || property == bank::SKOS_PREF_LABEL => {
                self.read_label(subject, literal.literal());
            }
            bank::OWL_DEPRECATED => {
                (literal.literal() == "true").then(|| self.facts.deprecated.push((**subject).to_owned()));
            }
            _ => {}
        }
    }

    fn read(&mut self, component: Component<RcStr>) {
        self.facts.triples += 1;
        match component {
            Component::OntologyID(id) => {
                id.iri
                    .map(|iri| self.facts.ontology.get_or_insert_with(|| (*iri).to_owned()));
            }
            Component::Import(import) => self.facts.imports.push((*import.0).to_owned()),
            Component::DeclareClass(class) => self.read_class(&class.0),
            Component::DeclareObjectProperty(p) => self.kinds.push(((**p.0).to_owned(), Kind::Object)),
            Component::DeclareDataProperty(p) => self.kinds.push(((**p.0).to_owned(), Kind::Data)),
            Component::DeclareAnnotationProperty(p) => self.kinds.push(((**p.0).to_owned(), Kind::Annotation)),
            Component::ObjectPropertyDomain(d) => {
                if let ObjectPropertyExpression::ObjectProperty(p) = &d.ope {
                    self.read_domain(&p.0, &d.ce);
                }
            }
            Component::DataPropertyDomain(d) => self.read_domain(&d.dp.0, &d.ce),
            Component::SubClassOf(s) => self.read_subclass(&s.sub, &s.sup),
            Component::ClassAssertion(a) => {
                if let (ClassExpression::Class(class), Individual::Named(individual)) = (&a.ce, &a.i) {
                    (!bank::VOCABULARIES.iter().any(|ns| class.0.starts_with(ns))).then(|| {
                        self.facts
                            .individuals
                            .push(((*individual.0).to_owned(), (*class.0).to_owned()));
                    });
                }
            }
            Component::AnnotationAssertion(a) => self.read_annotation(&a.subject, &a.ann.ap.0, &a.ann.av),
            _ => {}
        }
    }

    /// The collected statements as facts: a filler registered as the class its place makes it, as the RDF reader does.
    fn fold(mut self) -> Facts {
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

/// The reader of the syntaxes the sniff names and RDF does not hold.
#[derive(Debug, Clone, Copy, Default)]
pub struct OwlAdapter;

impl OwlAdapter {
    fn drain(
        mut items: impl Iterator<Item = Result<StreamComponent<AnnotatedComponent<RcStr>>, HornedError>>,
    ) -> Facts {
        let mut collected = Collected::default();
        let error = items.find_map(|item| match item {
            Ok(StreamComponent::Component(annotated)) => {
                collected.read(annotated.component);
                None
            }
            Ok(StreamComponent::Prefix(..)) => None,
            Err(e) => Some(e.to_string()),
        });
        Facts {
            error,
            ..collected.fold()
        }
    }

    /// One file in the syntax `syntax` names as the reasoner's model, every axiom it states.
    ///
    /// # Errors
    /// The file does not parse, or the syntax is not one horned-owl reads.
    pub fn ontology(bytes: &[u8], syntax: &str) -> Result<SetOntology<RcStr>, String> {
        let body = bytes.strip_prefix(bank::BOM).unwrap_or(bytes);
        let config = ParserConfiguration::<RcStr>::default();
        let mut ontology = SetOntology::default();
        let mut keep = |item: Result<StreamComponent<AnnotatedComponent<RcStr>>, HornedError>| match item {
            Ok(StreamComponent::Component(annotated)) => {
                ontology.insert(annotated);
                Ok(())
            }
            Ok(StreamComponent::Prefix(..)) => Ok(()),
            Err(e) => Err(e.to_string()),
        };
        match syntax {
            bank::FUNCTIONAL => ofn::reader::read_to_stream(body, config).try_for_each(&mut keep),
            bank::MANCHESTER => omn::reader::read_to_stream(body, config).try_for_each(&mut keep),
            bank::OWL_XML => owx::reader::read_to_stream(body, config).try_for_each(&mut keep),
            bank::OBO => obo::reader::read_to_stream(body, config).try_for_each(&mut keep),
            other => Err(format!("{other}: not read")),
        }?;
        Ok(ontology)
    }

    /// The facts of one file in the syntax `syntax` names (as [`bank::FOREIGN`] words it); a syntax error stops the
    /// read and is kept beside what came before it. `triples` counts the axioms read: these syntaxes have none.
    #[must_use]
    pub fn read(self, bytes: &[u8], syntax: &str) -> Facts {
        let body = bytes.strip_prefix(bank::BOM).unwrap_or(bytes);
        let config = ParserConfiguration::<RcStr>::default();
        match syntax {
            bank::FUNCTIONAL => Self::drain(ofn::reader::read_to_stream(body, config)),
            bank::MANCHESTER => Self::drain(omn::reader::read_to_stream(body, config)),
            bank::OWL_XML => Self::drain(owx::reader::read_to_stream(body, config)),
            bank::OBO => Self::drain(obo::reader::read_to_stream(body, config)),
            other => Facts {
                error: Some(format!("{other}: not read")),
                ..Facts::default()
            },
        }
    }
}

#[cfg(test)]
mod tests;
