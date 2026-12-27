# Development entry points. Run `just --list` for an overview.

# The Python environment: the active one, or the repository's .venv.
venv := env_var_or_default("VIRTUAL_ENV", justfile_directory() / ".venv")

# Format all files.
fmt:
    cargo fmt --all

# Run format all files in check mode.
fmt-check:
    cargo fmt --all -- --check

# Check the workspace to catch common mistakes
clippy:
    cargo clippy --workspace --all-targets --all-features

# Check the workspace to catch common mistakes (treat warnings as errors)
clippy-strict:
    cargo clippy --workspace --all-targets --all-features -- -D warnings

# Check the workspace to catch common mistakes (treat warnings as errors)
clippy-strict-ndf:
    cargo clippy --workspace --all-targets --no-default-features --exclude inchworm-core -- -D warnings

# Run the Rust test suites.
test:
    cargo test --workspace --all-features --color always

# Compile and open the docs.
doc:
    cargo doc --workspace --open

# Check dependencies' licenses, advisories, bans and sources.
deny:
    cargo update --dry-run
    cargo deny fetch
    cargo deny check

# Check that the pinned toolchain equals the MSRV (workspace rust-version).
toolchain-check:
    #!/usr/bin/env bash
    set -euo pipefail
    pin=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
    msrv=$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml)
    if [ -z "$pin" ] || [ "$pin" != "$msrv" ]; then
        echo "rust-toolchain.toml pins '$pin' but rust-version is '$msrv'" >&2
        exit 1
    fi

# Run toolchain-check, fmt-check, clippy, deny, and test
ci: toolchain-check fmt-check clippy-strict-ndf clippy-strict deny test

# Save a benchmark baseline named NAME
bench-save NAME:
    cargo bench -p inchworm-units -- --save-baseline {{NAME}}

# Compare the benchmarks against the baseline named NAME
bench-compare NAME:
    cargo bench -p inchworm-units -- --baseline {{NAME}}

# Format the Python files.
py-fmt:
    uvx ruff check --select I --fix python
    uvx ruff format python

# Check the Python files' format, and lint them.
py-lint:
    uvx ruff format --check python
    uvx ruff check python

# Build the Python core extension and install it, editable, into the Python environment (the active one, or .venv).
py-develop:
    VIRTUAL_ENV="{{venv}}" uvx maturin develop --manifest-path python/inchworm-core/Cargo.toml --uv
    uv pip install --quiet --python "{{venv}}" -e python/inchworm-dimensions -e python/inchworm-units -e python/inchworm-quantities

# Build the Python core extension optimised, for timing it, and install the packages like py-develop.
py-develop-release:
    VIRTUAL_ENV="{{venv}}" uvx maturin develop --release --manifest-path python/inchworm-core/Cargo.toml --uv
    uv pip install --quiet --python "{{venv}}" -e python/inchworm-dimensions -e python/inchworm-units -e python/inchworm-quantities

# Build the Python core extension, then run the Python tests.
py-test: py-develop
    uv pip install --quiet --python "{{venv}}" numpy pandas pytest
    "{{venv}}/bin/python" -m pytest --import-mode=importlib python

# Type-check the Python packages, and check their stubs against the compiled core.
py-typecheck: py-develop
    uv pip install --quiet --python "{{venv}}" mypy numpy pandas pandas-stubs pytest
    "{{venv}}/bin/python" -m mypy python/inchworm-dimensions
    "{{venv}}/bin/python" -m mypy.stubtest inchworm_dimensions --allowlist python/inchworm-dimensions/stubtest-allowlist.txt
    "{{venv}}/bin/python" -m mypy python/inchworm-units
    "{{venv}}/bin/python" -m mypy.stubtest inchworm_units --allowlist python/inchworm-units/stubtest-allowlist.txt
    "{{venv}}/bin/python" -m mypy python/inchworm-quantities
    "{{venv}}/bin/python" -m mypy.stubtest inchworm_quantities --allowlist python/inchworm-quantities/stubtest-allowlist.txt

# Run all the Python checks: lint, build the extension, and run the tests.
py-ci: py-lint py-test py-typecheck
