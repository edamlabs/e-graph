//! `cypher-arm`: the bench arm of the Cypher family.

use std::io::Write;
use std::process::ExitCode;

use arms::cypher::{Args, arm};
use clap::Parser;

#[tokio::main]
async fn main() -> ExitCode {
    match arm(&Args::parse()).await {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            writeln!(std::io::stderr(), "cypher-arm: {error}").ok();
            ExitCode::FAILURE
        }
    }
}
