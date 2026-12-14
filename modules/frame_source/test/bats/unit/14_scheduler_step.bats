#!/usr/bin/env bats
setup_file() {
  load test_helper
  load node_helper
  rs_node_build_once
}

setup() {
  load test_helper
  load node_helper
  node_setup 155
  DEPLOY="${RS_FIXTURES}/scheduler_step/deploy.param.yaml"
  DRIVER="${RS_FIXTURES}/scheduler_step/driver.py"
}

teardown() {
  node_teardown
}

start_step_node() {
  start_run --params-file "$(repo_params)" --params-file "${DEPLOY}" "$@"
}

drive() {
  run timeout --signal=INT --kill-after=5 90 python3 "${DRIVER}" "$@"
  echo "driver exit=${status}"
  echo "${output}"
  if [ "${status}" -ne 0 ]; then
    dump_node_log
    return 1
  fi
}

missing_fails() {
  require_build
  local f="${BATS_TEST_TMPDIR}/partial.param.yaml"
  param_get "$(repo_params)" "$1" >/dev/null ||
    { echo "repo param file has no $1"; return 1; }
  param_edit "$(repo_params)" "${f}" "$1"
  start_fails --params-file "${f}"
  exited_by_itself
  grep -qF "$1" <<<"${output}" || { echo "log does not name $1"; return 1; }
}

@test "a param file without scheduler.step: node fails naming it" {
  missing_fails scheduler.step
}

@test "a param file without scheduler.node: node fails naming it" {
  missing_fails scheduler.node
}

@test "a param file without scheduler.wiring.enabled: node fails naming it" {
  missing_fails scheduler.wiring.enabled
}

@test "a param file without scheduler.input_buffer: node fails naming it" {
  missing_fails scheduler.input_buffer
}

@test "deployment scheduler.node: subscribes its step_command / wiring, publishes step_status; ports unchanged" {
  start_step_node
  drive endpoints
}

@test "ONCE(r1) after one color/depth/camera_info set: Frame with request_id r1; STARTED, DONE" {
  start_step_node
  drive once
}

@test "ONCE with no image received: STARTED, FAILED naming every missing input, not stuck" {
  start_step_node
  drive no_input
}

@test "ONCE with only color received: FAILED naming depth and camera_info" {
  start_step_node
  drive partial
}

@test "ONCE with stamps beyond tolerance_ns: FAILED with the spread and the tolerance" {
  start_step_node -p tolerance_ns:=1000000
  drive tolerance --tolerance-ns 1000000
}

@test "CONTINUOUS(r2): each new set gives a Frame with r2; STOP: DONE, no more Frames" {
  start_step_node
  drive continuous
}

@test "a param file without inputs.depth.enabled: node fails naming it" {
  missing_fails inputs.depth.enabled
}

@test "a param file without inputs.camera_info.enabled: node fails naming it" {
  missing_fails inputs.camera_info.enabled
}

@test "color only (inputs.depth/camera_info.enabled false): subscribes only color, publishes frame" {
  start_step_node -p inputs.depth.enabled:=false -p inputs.camera_info.enabled:=false
  drive endpoints --inputs color
}

@test "color only: ONCE(r1) after a synthetic color image gives a Frame with r1, empty depth and camera_info; STARTED, DONE" {
  start_step_node -p inputs.depth.enabled:=false -p inputs.camera_info.enabled:=false
  drive once --inputs color
}

@test "color only: CONTINUOUS(r2) gives a Frame per color image, empty depth and camera_info; STOP: DONE" {
  start_step_node -p inputs.depth.enabled:=false -p inputs.camera_info.enabled:=false
  drive continuous --inputs color
}

@test "depth off, camera_info on: subscribes color and camera_info; ONCE Frame has camera_info and empty depth" {
  start_step_node -p inputs.depth.enabled:=false -p inputs.camera_info.enabled:=true
  drive endpoints --inputs color,camera_info
  drive once --inputs color,camera_info
}

@test "all three enabled explicitly: subscribes color, depth, camera_info; ONCE Frame carries all three" {
  start_step_node -p inputs.depth.enabled:=true -p inputs.camera_info.enabled:=true
  drive endpoints
  drive once
}
