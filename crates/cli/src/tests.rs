use clap::Parser;

use crate::{Cli, Command};

fn reason_asked() -> Result<(), &'static str> {
    match Cli::try_parse_from(["egraph", "scan", ".", "--out", "o", "--domain", "ontology", "--reason"]) {
        Ok(Cli {
            command: Command::Scan { files, .. },
            ..
        }) => files
            .ontology(std::path::Path::new("o"))
            .map(drop)
            .map_err(|failure| failure.0),
        _ => Err("not parsed as a scan"),
    }
}

#[test]
#[cfg(feature = "reason")]
fn reason_is_taken_by_a_build_with_the_reasoner() {
    assert_eq!(reason_asked(), Ok(()));
}

#[test]
#[cfg(not(feature = "reason"))]
fn reason_is_refused_by_a_build_without_the_reasoner() {
    assert_eq!(reason_asked(), Err(kernel::error::DoorCode::Reason.as_str()));
}
