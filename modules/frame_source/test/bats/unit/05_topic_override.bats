#!/usr/bin/env bats
# Issue #2 acceptance: every topic-override layer has a test (see the
# "topic 名稱覆蓋" section of doc/node-spec.md):
#   repo param file < deployment param file < -p ; -r only applies while the
#   parameter keeps its default ~/input/<port> (-p wins over -r).
#
# Fixture: test/fixtures/topic_probe, a standalone Cargo package depending
# on frame_source_ros (ros/). It declares the mandatory parameters
# topics.input.data / topics.output.data (no default in code), subscribes to
# the input and publishes the output (std_msgs/String). It carries a
# COLCON_IGNORE so the colcon fixture build (03_custom_msg) skips it.
#
# Each test starts the probe in namespace /t on its own ROS_DOMAIN_ID
# (localhost only), under a timeout, reads the actual topics with
# `ros2 node info`, and stops the node in teardown.

PROBE_NODE=/t/topic_probe

setup_file() {
  load test_helper
  rs_probe_build_once
}

setup() {
  load test_helper
  PROBE_SRC="$(rs_stage_src)/test/fixtures/topic_probe"
  PROBE_BIN="${RS_WS}/topic_probe_target/debug/topic_probe"
  PROBE_LOG="${BATS_TEST_TMPDIR}/probe.log"
  REPO_PARAMS="${PROBE_SRC}/config/topic_probe.param.yaml"
  DEPLOY_PARAMS="${PROBE_SRC}/deploy/topic_probe.param.yaml"
  PROBE_PID=""
  # Isolate each test's DDS traffic.
  export ROS_DOMAIN_ID=$((100 + BATS_TEST_NUMBER))
  export ROS_LOCALHOST_ONLY=1
}

teardown() {
  if [[ -n "${PROBE_PID}" ]] && kill -0 "${PROBE_PID}" 2>/dev/null; then
    kill -INT "${PROBE_PID}" 2>/dev/null || true
    for _ in 1 2 3 4 5 6 7 8 9 10; do
      kill -0 "${PROBE_PID}" 2>/dev/null || break
      sleep 0.5
    done
    kill -KILL "${PROBE_PID}" 2>/dev/null || true
  fi
  wait 2>/dev/null || true
}

# Build the fixture once per container run (writable staged copy; the
# path dependency ../../../ros resolves inside the staged repo).
rs_probe_build_once() {
  local status_file="${RS_WS}/topic_probe.status"
  if [[ ! -f "${status_file}" ]]; then
    local src rc=0
    src="$(rs_stage_src)/test/fixtures/topic_probe"
    # Resolve with the workspace's lock: the fixture has none, and offline
    # resolution refuses a locked crate version that was yanked since
    # (the image pre-fetches exactly the workspace lock's versions).
    [[ -f "${src}/Cargo.lock" ]] || cp "$(rs_stage_src)/Cargo.lock" "${src}/Cargo.lock"
    CARGO_TARGET_DIR="${RS_WS}/topic_probe_target" \
      cargo build --manifest-path "${src}/Cargo.toml" \
      >"${RS_WS}/topic_probe.build.log" 2>&1 || rc=$?
    echo "${rc}" >"${status_file}"
  fi
}

# Fail the test (with the build log) unless the fixture built.
require_probe() {
  if [[ "$(cat "${RS_WS}/topic_probe.status")" != "0" || ! -x "${PROBE_BIN}" ]]; then
    echo "topic_probe build failed:"
    cat "${RS_WS}/topic_probe.build.log"
    return 1
  fi
}

# start_probe <ros args...>: run the probe in namespace /t in the background.
start_probe() {
  require_probe || return 1
  timeout --signal=INT --kill-after=5 120 "${PROBE_BIN}" --ros-args -r __ns:=/t "$@" \
    >"${PROBE_LOG}" 2>&1 3>&- &
  PROBE_PID=$!
}

# Topics listed under "<section>:" (Subscribers / Publishers) of
# `ros2 node info`, minus the ones every rclrs node has.
node_topics() {
  local section="$1" info="$2"
  awk -v want="  ${section}:" '
    /^  [A-Z][A-Za-z ]*:$/ { insec = ($0 == want); next }
    insec && /^    \// { sub(/^ +/, ""); sub(/:.*/, ""); print }
  ' <<<"${info}" | grep -vxE '/parameter_events|/rosout' | sort
}

# wait_for_endpoints: poll `ros2 node info` until the probe shows at least
# one subscriber and one publisher of its own, or give up after ~30 s.
# Sets SUBS / PUBS.
wait_for_endpoints() {
  local info i
  SUBS="" PUBS=""
  for i in $(seq 1 15); do
    if ! kill -0 "${PROBE_PID}" 2>/dev/null; then
      echo "probe exited early; log:"
      cat "${PROBE_LOG}"
      return 1
    fi
    info="$(ros2 node info --no-daemon --spin-time 1 "${PROBE_NODE}" 2>/dev/null)" || true
    SUBS="$(node_topics Subscribers "${info}")"
    PUBS="$(node_topics Publishers "${info}")"
    if [[ -n "${SUBS}" && -n "${PUBS}" ]]; then
      return 0
    fi
    sleep 1
  done
  echo "timed out waiting for ${PROBE_NODE} endpoints; last info:"
  echo "${info}"
  echo "probe log:"
  cat "${PROBE_LOG}"
  return 1
}

# expect_topics <input> <output>
expect_topics() {
  wait_for_endpoints || return 1
  echo "subscribers: ${SUBS}"
  echo "publishers:  ${PUBS}"
  [ "${SUBS}" = "$1" ] || { echo "expected input topic $1"; return 1; }
  [ "${PUBS}" = "$2" ] || { echo "expected output topic $2"; return 1; }
}

@test "topic_probe fixture builds against frame_source_ros" {
  require_probe
}

@test "repo param file only -> ~/input/data, ~/output/data under /t" {
  start_probe --params-file "${REPO_PARAMS}"
  expect_topics /t/topic_probe/input/data /t/topic_probe/output/data
}

@test "deployment param file overrides the repo param file" {
  start_probe --params-file "${REPO_PARAMS}" --params-file "${DEPLOY_PARAMS}"
  expect_topics /deploy/in /deploy/out
}

@test "-p topics.input.data:=/a overrides the param file" {
  start_probe --params-file "${REPO_PARAMS}" -p topics.input.data:=/a
  expect_topics /a /t/topic_probe/output/data
}

@test "-r ~/input/data:=/b applies while the param keeps its default" {
  start_probe --params-file "${REPO_PARAMS}" -r '~/input/data:=/b'
  expect_topics /b /t/topic_probe/output/data
}

@test "-p and -r together: -p wins" {
  start_probe --params-file "${REPO_PARAMS}" \
    -p topics.input.data:=/a -r '~/input/data:=/b'
  expect_topics /a /t/topic_probe/output/data
}

@test "deployment param file + -r: remap does not match a non-default name" {
  start_probe --params-file "${REPO_PARAMS}" --params-file "${DEPLOY_PARAMS}" \
    -r '~/input/data:=/b'
  expect_topics /deploy/in /deploy/out
}

@test "no param file: node exits non-zero and logs the missing parameter" {
  require_probe
  run timeout --signal=INT --kill-after=5 30 "${PROBE_BIN}" --ros-args -r __ns:=/t
  echo "exit=${status}"
  echo "${output}"
  [ "${status}" -ne 0 ]
  [ "${status}" -ne 124 ] && [ "${status}" -ne 137 ] || { echo "node did not exit by itself (timeout: exit ${status})"; false; }
  grep -qF 'topics.input.data' <<<"${output}"
}

@test "param_no_default lint: topic_probe fixture and ros/ are clean" {
  run sh "${RS_SRC}/script/lint/param_no_default.sh" \
    "${RS_SRC}/test/fixtures/topic_probe" "${RS_SRC}/ros"
  echo "exit=${status}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}
