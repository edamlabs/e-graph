//! The door codes are the words both doors print, and nothing else.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers: a failed serialization is the test failing"
)]

use crate::error::DoorCode;

#[test]
fn door_codes_are_their_wire_words() {
    let codes = [
        DoorCode::Io,
        DoorCode::Parse,
        DoorCode::Serialize,
        DoorCode::Annotators,
        DoorCode::Config,
        DoorCode::Job,
        DoorCode::Reason,
    ];
    let words: Vec<(String, &str)> = codes.iter().map(|code| (code.to_string(), code.as_str())).collect();
    let wire: Vec<String> = codes.iter().map(|code| serde_json::to_string(code).unwrap()).collect();
    let expected = ["io", "parse", "serialize", "annotators", "config", "job", "reason"];
    assert_eq!(words, expected.map(|w| (w.to_owned(), w)));
    assert_eq!(wire, expected.map(|w| format!("\"{w}\"")));
}

#[test]
fn door_codes_serialize_as_their_wire_words() {
    assert_eq!(serde_json::to_string(&DoorCode::Parse).unwrap(), "\"parse\"");
}
