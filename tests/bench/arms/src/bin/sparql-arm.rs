//! `sparql-arm`: the SPARQL arm of the bench (`bench/1`).

use std::io::Write;
use std::process::ExitCode;

use arms::sparql::{Args, arm};
use clap::Parser;

fn main() -> ExitCode {
    match arm(&Args::parse()) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            writeln!(std::io::stderr(), "sparql-arm: {error}").ok();
            ExitCode::FAILURE
        }
    }
}
