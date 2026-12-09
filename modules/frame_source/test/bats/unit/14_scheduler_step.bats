#!/usr/bin/env bats
# vision_preprocess#1 (R5): frame_source directed by the scheduler through
# the integration package pipeline_scheduler_step v0.1.1 (pipeline_scheduler
# doc/contract.md section 5).
#
# Behaviour under test (spec vision_preprocess#1, ros_layer_plan.md R5):
#   - StepNode reads scheduler.step, scheduler.node, scheduler.wiring.enabled
#     and scheduler.input_buffer; a param file without one of them stops the
#     node at start, naming it.
#   - The node subscribes <scheduler.node>/step_command and /wiring and
#     publishes <scheduler.node>/step_status. Its ports are created through
#     StepNode (inputs color / depth / camera_info unpaired, output frame)
#     and stay ~/input/<port>, ~/output/frame (06 and 07 check these too).
#   - StepCommand(ONCE, r): the latest matched set goes out on
#     ~/output/frame with request_id r; StepStatus STARTED, then DONE.
#     No image yet -> FAILED, detail naming the missing inputs. Stamps
#     further apart than tolerance_ns -> FAILED, detail with the spread and
#     the tolerance.
#   - StepCommand(CONTINUOUS, r): every new set -> Frame with r; STOP -> DONE
#     and no more Frames.
#
# The node runs as /t/frame_source with the repo param file and the
# deployment param file test/fixtures/scheduler_step/deploy.param.yaml
# (scheduler.step = frame_e2e, scheduler.node = /e2e/pipeline_scheduler).
# The fake scheduler test/fixtures/scheduler_step/driver.py (rclpy) is node
# /e2e/pipeline_scheduler: it publishes the fake inputs, sends the commands
# and checks the reports and Frames; one scenario per test, a fresh node each.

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

# start_step_node [<ros args>...]: the node with repo + deployment param files.
start_step_node() {
  start_run --params-file "$(repo_params)" --params-file "${DEPLOY}" "$@"
}

# drive <scenario> [driver args...]: run the fake scheduler (bats `run`,
# 90 s timeout); prints its checks and, on failure, the node log.
drive() {
  run timeout --signal=INT --kill-after=5 90 python3 "${DRIVER}" "$@"
  echo "driver exit=${status}"
  echo "${output}"
  if [ "${status}" -ne 0 ]; then
    dump_node_log
    return 1
  fi
}

# missing_fails <dotted.name>: the repo param file without that parameter
# (and the deployment file, which would set step / node again, left out):
# the node exits by itself, naming it.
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

# --- mandatory parameters ----------------------------------------------------------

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

# --- scheduler endpoints and ports ---------------------------------------------------

@test "deployment scheduler.node: subscribes its step_command / wiring, publishes step_status; ports unchanged" {
  start_step_node
  drive endpoints
}

# --- ONCE ------------------------------------------------------------------------------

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

# --- CONTINUOUS --------------------------------------------------------------------------

@test "CONTINUOUS(r2): each new set gives a Frame with r2; STOP: DONE, no more Frames" {
  start_step_node
  drive continuous
}
