use crate::adapters::FileAdapter;
use crate::facts::{Content, Count, Facts};

const PNG: [u8; 16] = [
    0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', 0, 0, 0, 13, b'I', b'H', b'D', b'R',
];

fn read(path: &str, bytes: &[u8], count: Count) -> Facts {
    FileAdapter { count }.read(path, bytes)
}

fn language(path: &str, bytes: &[u8]) -> Option<String> {
    match read(path, bytes, Count::Estimate).content {
        Content::Text { language, .. } => language,
        Content::Binary => None,
    }
}

#[test]
fn text_counts_newlines_and_estimates_tokens_by_bytes() {
    let facts = read("src/main.rs", b"fn main() {}\nlet x = 1;\nend!", Count::Estimate);
    assert_eq!(facts.bytes, 28);
    assert_eq!(facts.format, None);
    assert_eq!(
        facts.content,
        Content::Text {
            lines: 2,
            tokens: 10,
            language: Some("Rust".to_owned()),
        }
    );
}

#[test]
fn a_nul_in_the_head_makes_binary_with_its_format() {
    let facts = read("logo.rs", &PNG, Count::Estimate);
    assert_eq!(facts.content, Content::Binary);
    assert_eq!(facts.format.as_deref(), Some("image/png"));
}

#[test]
fn a_nul_past_the_head_stays_text() {
    let mut bytes = vec![b'a'; 8192];
    bytes.push(0);
    assert!(matches!(
        read("a.txt", &bytes, Count::Estimate).content,
        Content::Text { .. }
    ));
}

#[test]
fn exact_count_tokenizes_with_o200k() {
    let facts = read("a.txt", b"hello world", Count::O200k);
    assert!(matches!(facts.content, Content::Text { tokens: 2, .. }));
}

#[test]
fn invalid_utf8_is_counted_lossily() {
    let facts = read("a.txt", &[0xff, b'a', b'\n'], Count::O200k);
    assert!(matches!(facts.content, Content::Text { lines: 1, .. }));
}

#[test]
fn language_comes_from_the_name_then_the_head() {
    assert_eq!(language("Makefile", b"all:\n").as_deref(), Some("Makefile"));
    assert_eq!(
        language("bin/deploy", b"#!/usr/bin/env bash\nset -e\n").as_deref(),
        Some("Shell")
    );
    assert_eq!(language("notes.unknownext", b"plain\n"), None);
    assert_eq!(language("a.m", b"\n"), None);
}
