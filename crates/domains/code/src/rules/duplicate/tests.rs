//! `redundancy/duplicate-block` end to end on small trees: Archify's rule over jscpd 5.4.3's tokens, with its ids (the
//! digest of the rule and the identities of the two occurrences), its line ranges and its opt-in. The expected ids
//! and ranges are what Archify answers on the same files with jscpd 5.4.3 beside it.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a failed write or lookup is the test failing"
)]

use crate::rules::config::Settings;
use serde_json::{Value, json};

#[test]
fn a_malformed_duplicates_key_is_refused_with_archifys_reason() {
    let refused = |config: &str| Settings::parse(config).unwrap_err().0;
    let cases: [(Value, &str); 7] = [
        (json!([]), "duplicates.enabled must be configured in an object."),
        (json!({}), "duplicates.enabled must be true or false."),
        (
            json!({ "enabled": true, "mode": "mild" }),
            "duplicates.mode is not a supported setting.",
        ),
        (
            json!({ "enabled": true, "minTokens": 0 }),
            "duplicates.minTokens must be a whole number from 1 to 1000000.",
        ),
        (
            json!({ "enabled": true, "minLines": 1.5 }),
            "duplicates.minLines must be a whole number from 1 to 1000000.",
        ),
        (
            json!({ "enabled": true, "identifiers": "blind" }),
            "duplicates.identifiers must be \"exact\" or \"consistent\".",
        ),
        (
            json!({ "enabled": true, "executable": " " }),
            "duplicates.executable must name the jscpd executable.",
        ),
    ];
    for (duplicates, reason) in cases {
        assert_eq!(refused(&json!({ "duplicates": duplicates }).to_string()), reason);
    }
    assert!(
        Settings::parse(r#"{ "duplicates": { "enabled": false, "mode": "x" } }"#)
            .unwrap()
            .duplicates
            .is_none(),
        "a disabled rule reads nothing else"
    );
}
