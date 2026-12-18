//! CSV rows as the engines' importers read them: every value quoted, a quote doubled, a line break kept inside its quotes.

use std::io::{self, Write};

/// One row: each present value quoted, an absent one written bare as `absent` (nothing at all, or a marker the
/// importer is told reads as null).
///
/// # Errors
/// The writer refuses the bytes.
pub fn row<W: Write>(out: &mut W, cells: &[Option<&str>], absent: &str) -> io::Result<()> {
    for (at, cell) in cells.iter().enumerate() {
        if at > 0 {
            out.write_all(b",")?;
        }
        match cell {
            Some(text) => {
                out.write_all(b"\"")?;
                let mut rest = *text;
                while let Some(quote) = rest.find('"') {
                    out.write_all(&rest.as_bytes()[..=quote])?;
                    out.write_all(b"\"")?;
                    rest = &rest[quote + 1..];
                }
                out.write_all(rest.as_bytes())?;
                out.write_all(b"\"")?;
            }
            None => out.write_all(absent.as_bytes())?,
        }
    }
    out.write_all(b"\n")
}
