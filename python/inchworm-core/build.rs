//! Lets `cargo build` link the extension: on macOS, Python's symbols are left for the
//! interpreter to provide at load time, as maturin's own builds do.

fn main() {
    pyo3_build_config::add_extension_module_link_args();
}
