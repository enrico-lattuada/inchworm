//! Bindings for `inchworm-dimensions`: `Dimension`, `DimensionRegistry` and `DimensionError`.

use pyo3::prelude::*;

/// Fills the `inchworm_core.dimensions` submodule.
pub fn register(_m: &Bound<'_, PyModule>) -> PyResult<()> {
    Ok(())
}
