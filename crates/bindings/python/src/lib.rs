//! e-graph for Python: one extension module, `egraph`. A graph crosses as `graph/0.1` JSON text and is parsed off the
//! GIL; every store call is an asyncio awaitable run on a tokio runtime, the synchronous stores on its blocking pool, so
//! the caller's event loop never waits on a store (`.ergon/reports/bindings/bench.md`).

pub mod answer;
pub mod document;
pub mod driver;
pub mod open;
pub mod request;
pub mod scan;
pub mod store;

use pyo3::prelude::*;

use crate::driver::{Driver, DriverError};

/// The module the interpreter imports.
#[pymodule]
fn egraph(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<Driver>()?;
    module.add("DriverError", module.py().get_type::<DriverError>())?;
    module.add_function(wrap_pyfunction!(open::cypher, module)?)?;
    module.add_function(wrap_pyfunction!(open::sparql, module)?)?;
    module.add_function(wrap_pyfunction!(open::endpoint, module)?)?;
    module.add_function(wrap_pyfunction!(open::reference, module)?)?;
    module.add_function(wrap_pyfunction!(document::relabel, module)?)?;
    module.add_function(wrap_pyfunction!(scan::scan, module)?)?;
    Ok(())
}
