//! The door codes are the words both doors print, and nothing else.

#![allow(
    clippy::unwrap_used,
    reason = "test helpers: a failed serialization is the test failing"
)]

use crate::error::DoorCode;

#[test]
fn door_codes_are_their_wire_words() {
    let words = [DoorCode::Io, DoorCode::Parse, DoorCode::Serialize].map(|code| (code.to_string(), code.as_str()));
    assert_eq!(
        words,
        [
            ("io".into(), "io"),
            ("parse".into(), "parse"),
            ("serialize".into(), "serialize")
        ]
    );
}

#[test]
fn door_codes_serialize_as_their_wire_words() {
    assert_eq!(serde_json::to_string(&DoorCode::Parse).unwrap(), "\"parse\"");
}
