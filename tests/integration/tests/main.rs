//! Every integration test of the workspace, one binary mirroring `crates/`: `cargo test -p integration <module>::`.

#![allow(
    clippy::module_inception,
    reason = "the modules mirror `crates/`: `cli::cli` holds the tests of the `cli` crate's commands"
)]

mod support {
    pub mod bin;
    pub mod toy;
}

mod cli {
    mod annotators;
    mod cli;
    mod serve;
    mod work;
}
mod code {
    mod annotators;
    mod duplicates;
    mod engine;
    mod locator;
    mod repos;
    mod rules;
    mod strategies;
}
mod content {
    mod resolver;
}
mod drivers {
    mod cypher {
        mod compat;
        mod driver;
        mod engines;
        mod native;
        mod retrieve;
        mod typed;
    }
    mod port {
        mod compat;
    }
    mod sparql {
        mod compat;
        mod driver;
        mod engines;
        mod native;
        mod retrieve;
        mod typed;
    }
}
mod engine {
    mod annotate;
    mod stdio;
    mod walk;
}
mod filesystem {
    mod engine;
}
mod jobs {
    mod local;
    mod slice;
}
mod sdk {
    mod typed;
}
