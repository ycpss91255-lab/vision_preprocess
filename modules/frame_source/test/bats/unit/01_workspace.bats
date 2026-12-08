#!/usr/bin/env bats
# Issue #1 (first slice): Cargo workspace with a `core` crate (pure Rust)
# and a `ros` crate (rclrs wrapper). Acceptance gate: `core` does not
# depend on rclrs -- checked over the whole transitive tree, not only its
# Cargo.toml, so a ROS crate pulled in indirectly also fails.

setup() {
  load test_helper
}

@test "repo root has a Cargo workspace manifest" {
  [ -f "${RS_SRC}/Cargo.toml" ]
  grep -q '^\[workspace\]' "${RS_SRC}/Cargo.toml"
}

@test "cargo metadata resolves the workspace" {
  run rs_cargo_metadata
  [ "${status}" -eq 0 ] || { echo "${output}"; false; }
}

@test "workspace has a member crate at core/" {
  run rs_member_name core
  echo "${output}"
  [ "${status}" -eq 0 ]
}

@test "workspace has a member crate at ros/" {
  run rs_member_name ros
  echo "${output}"
  [ "${status}" -eq 0 ]
}

@test "core's dependency tree resolves and contains core itself" {
  local core
  core="$(rs_member_name core)"
  run rs_dep_tree_names "${core}"
  echo "${output}"
  [ "${status}" -eq 0 ]
  grep -qx "${core}" <<<"${output}"
}

@test "core's transitive dependency tree has no rclrs / rosidl / *_msgs / ROS crate" {
  local core ros_hits
  core="$(rs_member_name core)"
  run rs_dep_tree_names "${core}"
  [ "${status}" -eq 0 ] || { echo "${output}"; false; }
  ros_hits="$(grep -Ex "${RS_ROS_CRATE_RE}" <<<"${output}" || true)"
  echo "ROS crates in ${core}'s tree: ${ros_hits:-<none>}"
  [ -z "${ros_hits}" ]
}

@test "core builds on its own without a ROS environment" {
  local core src
  core="$(rs_member_name core)"
  src="$(rs_stage_src)"
  run env -u AMENT_PREFIX_PATH -u ROS_DISTRO -u LD_LIBRARY_PATH \
    cargo build --manifest-path "${src}/Cargo.toml" -p "${core}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}
