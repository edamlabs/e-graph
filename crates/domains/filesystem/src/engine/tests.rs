use engine::{Domain, Reading};

use crate::engine::Filesystem;

#[test]
fn files_are_read_as_bytes_never_decoded_to_text() {
    assert_eq!(Filesystem::default().reads(), Reading::Bytes);
}

#[test]
fn hidden_entries_are_left_out_unless_asked() {
    let quiet = Filesystem::default();
    assert!(!quiet.takes("a/.env"));
    assert!(!quiet.takes(".git"));
    assert!(quiet.takes("a/b.env"));
    assert!(Filesystem::default().with_hidden(true).takes("a/.env"));
}
