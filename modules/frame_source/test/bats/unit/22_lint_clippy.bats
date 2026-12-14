#!/usr/bin/env bats
setup() {
  load test_helper
}

@test "module just lint runs cargo clippy --workspace --all-targets --locked -- -D warnings in docker" {
  local out
  out="$(dry_run_closure "" lint)"
  echo "${out}"
  grep -E 'docker (container )?run( |$)' <<<"${out}" | grep -qF 'cargo clippy --workspace --all-targets --locked -- -D warnings'
}

@test "module just lint runs cargo fmt --all --check in docker" {
  local out
  out="$(dry_run_closure "" lint)"
  echo "${out}"
  grep -E 'docker (container )?run( |$)' <<<"${out}" | grep -qF 'cargo fmt --all --check'
}
