#!/usr/bin/env bats
# Issue #1 (first slice): the image is ROS 2 Humble with a Rust toolchain.
# Also the harness sanity check: if these fail, a RED result in the other
# unit specs says nothing about the crates.

setup() {
  load test_helper
}

@test "running on ROS 2 Humble (ROS_DISTRO=humble)" {
  echo "ROS_DISTRO=${ROS_DISTRO:-<unset>}"
  [ "${ROS_DISTRO:-}" = "humble" ]
}

@test "ROS 2 Humble is installed under /opt/ros/humble" {
  [ -f /opt/ros/humble/setup.bash ]
}

@test "ros2 and colcon are on PATH" {
  command -v ros2
  command -v colcon
}

@test "cargo is on PATH and runs" {
  run cargo --version
  echo "${output}"
  [ "${status}" -eq 0 ]
  [[ "${output}" == cargo\ * ]]
}

@test "rustc is on PATH and runs" {
  run rustc --version
  echo "${output}"
  [ "${status}" -eq 0 ]
  [[ "${output}" == rustc\ * ]]
}

@test "colcon can build Cargo packages (colcon-cargo / colcon-ros-cargo)" {
  run colcon build --help
  echo "${output}"
  [ "${status}" -eq 0 ]
  [[ "${output}" == *--cargo-args* ]]
}

@test "repo source is mounted at RS_SRC" {
  [ -f "${RS_SRC}/test/bats/unit/test_helper.bash" ]
}

@test "vision_interfaces v0.1.0 is installed with its Rust bindings" {
  run ros2 interface show vision_interfaces/msg/Frame
  echo "${output}"
  [ "${status}" -eq 0 ]
  grep -q 'RequestHeader header' <<<"${output}"
  local share
  share="$(ros2 pkg prefix --share vision_interfaces)"
  grep -qx '  <version>0.1.0</version>' "${share}/package.xml"
  [ -f "${share}/rust/Cargo.toml" ] || { echo "no Rust bindings under ${share}/rust"; false; }
}
