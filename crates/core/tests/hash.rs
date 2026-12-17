//! The hex SHA-256 every locator names a file's bytes by.

use egraph_core::hash::sha256;

#[test]
fn the_digest_is_lowercase_hex_of_the_bytes() {
    assert_eq!(
        sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}
