#!/usr/bin/env bats
# Issue #1, second slice, step 4: readiness and health check (Q6 decision
# on ros_node-rs#1; doc/node-spec.md, "就緒與健康檢查").
#
#   - frame_source_ros::ready: at start the node deletes its old ready file; once
#     initialisation (parameters, endpoints, core) is done it writes the
#     ready file with its PID; on a normal exit it deletes it.
#   - Ready file: <dir>/<node full name without the leading /, other /
#     replaced by .>, e.g. /t/frame_source -> t.frame_source. Content: the PID
#     and the process start time (field 22 of /proc/<pid>/stat), separated
#     by a space, e.g. "1234 567890" (a reused PID must not look ready). <dir> is
#     $ROS_NODE_READY_DIR, or /tmp/ros_node_ready when unset (a runtime
#     convention, not a ROS parameter).
#   - Check command: bin target node_ready of frame_source_ros,
#     `node_ready <node full name>`: 0 when the ready file exists, its PID
#     is alive and that process's start time matches; non-zero otherwise
#     (including the old PID-only format); 2 and a usage text without
#     argument.
#
# Every command runs under a timeout. Node helpers: node_helper.bash.

READY_NAME=t.frame_source

setup_file() {
  load test_helper
  load node_helper
  rs_node_build_once
}

setup() {
  load test_helper
  load node_helper
  node_setup 210
  READY_BIN="${NODE_WS}/install/frame_source_ros/lib/frame_source_ros/node_ready"
  export ROS_NODE_READY_DIR="${BATS_TEST_TMPDIR}/ready"
  mkdir -p "${ROS_NODE_READY_DIR}"
  READY_FILE="${ROS_NODE_READY_DIR}/${READY_NAME}"
  SLEEP_PID=""
}

teardown() {
  [[ -z "${SLEEP_PID}" ]] || kill -KILL "${SLEEP_PID}" 2>/dev/null || true
  node_teardown
}

# Fail unless the build installed node_ready.
require_ready_bin() {
  require_build || return 1
  [[ -x "${READY_BIN}" ]] || { echo "not installed: ${READY_BIN}"; return 1; }
}

# ready_check [args...]: run node_ready under a timeout (bats `run`).
ready_check() {
  run timeout --signal=INT --kill-after=5 10 "${READY_BIN}" "$@"
  echo "node_ready $*: exit=${status} ${output}"
}

# proc_starttime <pid>: field 22 of /proc/<pid>/stat (start time, clock
# ticks since boot). Fields are counted after the last ')' so a comm with
# spaces or ')' does not shift them: the text after ") " starts at field 3.
proc_starttime() {
  sed 's/.*) //' "/proc/$1/stat" | awk '{print $20}'
}

# start_sleep: a live process whose PID the specs write into ready files.
start_sleep() {
  sleep 300 &
  SLEEP_PID=$!
}

# PID of the running frame_source process (not ros2 run / ros2 launch).
node_proc_pid() {
  pgrep -f -- '/lib/frame_source_ros/frame_source( |$)' | head -n 1
}

# wait_ready: poll node_ready /t/frame_source until it returns 0 (~30 s).
wait_ready() {
  for _ in $(seq 1 30); do
    if ! alive "${NODE_PID}"; then
      echo "node exited early"
      dump_node_log
      return 1
    fi
    timeout --kill-after=5 10 "${READY_BIN}" /t/frame_source >/dev/null 2>&1 && return 0
    sleep 1
  done
  echo "node_ready /t/frame_source did not return 0 within 30 s"
  ls -la "${ROS_NODE_READY_DIR}"
  dump_node_log
  return 1
}

# alive <pid>: the process exists and is not a zombie (a background job
# of this shell, or an orphan in a container without a reaping init, stays
# a zombie after it exits; kill -0 still succeeds on it).
alive() {
  local st
  st="$(ps -o stat= -p "$1" 2>/dev/null)"
  [[ -n "${st}" && "${st}" != Z* ]]
}

# wait_gone <pid>: wait (~20 s) until the process has exited.
wait_gone() {
  for _ in $(seq 1 40); do
    alive "$1" || return 0
    sleep 0.5
  done
  echo "process $1 still running"
  return 1
}

# A param file without processing.prefix (initialisation fails when the
# node declares it). A parent map left empty is removed too: rcl's YAML
# parser rejects an empty map, which would fail argument parsing before
# the node is created.
partial_params() {
  local out="${BATS_TEST_TMPDIR}/partial.param.yaml"
  python3 -c '
import sys, yaml
d = yaml.safe_load(open(sys.argv[1]))
params = d["/**"]["ros__parameters"]
del params["processing"]["prefix"]
if not params["processing"]:
    del params["processing"]
yaml.safe_dump(d, open(sys.argv[2], "w"))
' "$(repo_params)" "${out}"
  echo "${out}"
}

@test "node_ready is the bin target node_ready, installed in lib/frame_source_ros" {
  require_ready_bin
}

@test "node_ready without an argument: exit 2 and a usage text" {
  require_ready_bin
  ready_check
  [ "${status}" -eq 2 ]
  grep -qiE 'usage|用法' <<<"${output}"
}

@test "node not started: node_ready /t/frame_source is non-zero" {
  require_ready_bin
  ready_check /t/frame_source
  [ "${status}" -ne 0 ]
  [ "${status}" -ne 124 ] && [ "${status}" -ne 137 ] || { echo "node_ready timed out"; false; }
}

@test "after ros2 launch: node_ready returns 0 within 30 s; the ready file holds the node's PID and start time" {
  require_ready_bin
  start_launch
  wait_ready
  local pid start content
  pid="$(node_proc_pid)"
  [ -n "${pid}" ]
  start="$(proc_starttime "${pid}")"
  content="$(cat "${READY_FILE}")"
  echo "ready file ${READY_FILE}: [${content}] frame_source: pid [${pid}] starttime [${start}]"
  [ "$(xargs <<<"${content}")" = "${pid} ${start}" ]
  # Also through ros2 run, as the healthcheck docs show it.
  run timeout --signal=INT --kill-after=5 20 ros2 run frame_source_ros node_ready /t/frame_source
  echo "ros2 run frame_source_ros node_ready /t/frame_source: exit=${status} ${output}"
  [ "${status}" -eq 0 ]
}

@test "stale ready file with a live PID, failing initialisation: node deletes it, node_ready non-zero" {
  require_build
  start_sleep
  # A ready file that would pass the check: live PID, its real start time.
  echo "${SLEEP_PID} $(proc_starttime "${SLEEP_PID}")" >"${READY_FILE}"
  local params
  params="$(partial_params)"
  start_run --params-file "${params}"
  wait_gone "${NODE_PID}" || { dump_node_log; false; }
  dump_node_log
  # The node got as far as declaring parameters (not an argument parse error).
  grep -qF 'processing.prefix' "${NODE_LOG}" || { echo "log does not name processing.prefix"; false; }
  [ ! -e "${READY_FILE}" ] || { echo "stale ready file still there: $(cat "${READY_FILE}")"; false; }
  require_ready_bin
  ready_check /t/frame_source
  [ "${status}" -ne 0 ]
}

@test "ready file: live PID with a wrong start time -> node_ready non-zero (PID reused)" {
  require_ready_bin
  start_sleep
  local start
  start="$(proc_starttime "${SLEEP_PID}")"
  echo "${SLEEP_PID} $((start + 1))" >"${READY_FILE}"
  echo "ready file: [$(cat "${READY_FILE}")] (real start time ${start})"
  ready_check /t/frame_source
  [ "${status}" -ne 0 ]
  [ "${status}" -ne 124 ] && [ "${status}" -ne 137 ] || { echo "node_ready timed out"; false; }
}

@test "ready file: the same live PID with its right start time -> node_ready 0" {
  require_ready_bin
  start_sleep
  echo "${SLEEP_PID} $(proc_starttime "${SLEEP_PID}")" >"${READY_FILE}"
  echo "ready file: [$(cat "${READY_FILE}")]"
  ready_check /t/frame_source
  [ "${status}" -eq 0 ]
}

@test "ready file: old PID-only format (live PID) -> node_ready non-zero" {
  require_ready_bin
  start_sleep
  echo "${SLEEP_PID}" >"${READY_FILE}"
  ready_check /t/frame_source
  [ "${status}" -ne 0 ]
  [ "${status}" -ne 124 ] && [ "${status}" -ne 137 ] || { echo "node_ready timed out"; false; }
}

@test "SIGINT: the node exits normally and deletes its ready file" {
  require_ready_bin
  start_run --params-file "$(repo_params)"
  wait_ready
  local pid
  pid="$(node_proc_pid)"
  [ -n "${pid}" ]
  [ -e "${READY_FILE}" ]
  kill -INT "${pid}"
  wait_gone "${pid}"
  [ ! -e "${READY_FILE}" ] || { echo "ready file left after SIGINT: $(cat "${READY_FILE}")"; dump_node_log; false; }
}

@test "SIGKILL: the ready file stays, but node_ready is non-zero" {
  require_ready_bin
  start_run --params-file "$(repo_params)"
  wait_ready
  local pid
  pid="$(node_proc_pid)"
  [ -n "${pid}" ]
  kill -KILL "${pid}"
  wait_gone "${pid}"
  [ -e "${READY_FILE}" ] || { echo "ready file gone after SIGKILL (nothing could delete it)"; false; }
  ready_check /t/frame_source
  [ "${status}" -ne 0 ]
  [ "${status}" -ne 124 ] && [ "${status}" -ne 137 ] || { echo "node_ready timed out"; false; }
}

@test "ROS_NODE_READY_DIR unset: the ready file is /tmp/ros_node_ready/t.frame_source" {
  require_ready_bin
  unset ROS_NODE_READY_DIR
  rm -f "/tmp/ros_node_ready/${READY_NAME}"
  start_run --params-file "$(repo_params)"
  wait_ready
  [ -e "/tmp/ros_node_ready/${READY_NAME}" ] || { echo "no /tmp/ros_node_ready/${READY_NAME}"; ls -la /tmp/ros_node_ready; false; }
}
