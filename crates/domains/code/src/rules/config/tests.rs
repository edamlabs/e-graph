//! The code rules end to end, one finding family at a time on small trees: Archify's six findings as signals, with
//! its ids (the digest of the rule and what the finding is about), its titles and the nodes it names.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failed write or lookup is the test failing"
)]

use crate::rules::config::Settings;

#[test]
fn a_malformed_configuration_is_refused_with_archifys_reason() {
    let refused = |config: &str| Settings::parse(config).unwrap_err().0;
    assert!(refused(r#"{ "boundaries": [] }"#).starts_with("\"boundaries\" must be an object"));
    assert!(refused(r#"{ "boundaries": { "layers": {}, "rules": [] } }"#).contains("at least one layer"));
    assert!(refused(r#"{ "boundaries": { "layers": { "a": [] }, "rules": [] } }"#).contains("Layer \"a\""));
    assert!(refused(r#"{ "boundaries": { "layers": { "a": "x/**" }, "rules": [] } }"#).contains("at least one rule"));
    let both =
        r#"{ "boundaries": { "layers": { "a": "x/**" }, "rules": [{ "from": "a", "allow": [], "disallow": [] }] } }"#;
    assert!(refused(both).contains("exactly one of"));
    let ghost = r#"{ "boundaries": { "layers": { "a": "x/**" }, "rules": [{ "from": "a", "disallow": ["b"] }] } }"#;
    assert!(refused(ghost).contains("unknown layer"));
    let stranger = r#"{ "boundaries": { "layers": { "a": "x/**" }, "rules": [{ "from": "z", "disallow": [] }] } }"#;
    assert!(refused(stranger).contains("unknown layer"));
    assert!(Settings::parse(r#"{ "ignore": [] }"#).unwrap().boundaries.is_none());
}
