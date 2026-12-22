//! The libraries that read a file's bytes: `memchr` for the NUL sniff and the newlines, `file-format` for a binary's
//! signature, `linguist` for a text's language, `tiktoken-rs` for an exact token count.

use file_format::FileFormat;
use linguist::detect_language;
use tiktoken_rs::o200k_base_singleton;

use crate::bank;
use crate::facts::{Content, Count, Facts};

/// Reads one file's facts, its tokens counted by `count`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FileAdapter {
    pub count: Count,
}

impl FileAdapter {
    fn read_tokens(self, bytes: &[u8]) -> u64 {
        match self.count {
            Count::Estimate => (bytes.len() as u64).div_ceil(bank::BYTES_PER_TOKEN),
            Count::O200k => o200k_base_singleton()
                .encode_ordinary(&String::from_utf8_lossy(bytes))
                .len() as u64,
        }
    }

    fn read_language(path: &str, head: &[u8]) -> Option<String> {
        match detect_language(path, Some(&String::from_utf8_lossy(head)))
            .ok()?
            .as_slice()
        {
            [language] => Some(language.name.to_owned()),
            _ => None,
        }
    }

    /// The facts of the file at `path` holding `bytes`: binary when a NUL sits in its head, its format then read from
    /// its signature; text otherwise, its lines its newlines, its tokens counted, and its language the one GitHub
    /// Linguist's strategies settle on from its name and head — none when they leave several.
    #[must_use]
    pub fn read(self, path: &str, bytes: &[u8]) -> Facts {
        let head = &bytes[..bytes.len().min(bank::HEAD)];
        let (format, content) = if memchr::memchr(0, head).is_some() {
            (
                Some(FileFormat::from_bytes(bytes).media_type().to_owned()),
                Content::Binary,
            )
        } else {
            (
                None,
                Content::Text {
                    lines: memchr::memchr_iter(b'\n', bytes).count() as u64,
                    tokens: self.read_tokens(bytes),
                    language: Self::read_language(path, head),
                },
            )
        };
        Facts {
            bytes: bytes.len() as u64,
            format,
            content,
        }
    }
}

#[cfg(test)]
mod tests;
