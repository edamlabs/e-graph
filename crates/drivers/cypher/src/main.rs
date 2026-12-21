//! `cypher-arm`: the bench arm of the Cypher family.

use std::io::Write;
use std::process::ExitCode;

use clap::Parser;
use cypher::arm::{self, Args};

#[tokio::main]
async fn main() -> ExitCode {
    match arm::run(&Args::parse()).await {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            writeln!(std::io::stderr(), "cypher-arm: {error}").ok();
            ExitCode::FAILURE
        }
    }
}
