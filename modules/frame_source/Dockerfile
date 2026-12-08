# Temporary dev image until the ros_node-rs#1 template (.base) lands:
# stock Rust toolchain plus clippy and rustfmt for `just lint`.
FROM rust:1-bookworm
RUN rustup component add clippy rustfmt
# python3-yaml: repo-level CI workflow test (tests/ci_gate_test.py, `just test-ci`).
RUN apt-get update \
    && apt-get install -y --no-install-recommends python3-yaml \
    && rm -rf /var/lib/apt/lists/*
