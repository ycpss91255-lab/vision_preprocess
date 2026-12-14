#!/usr/bin/env bats

OUTER_LIMIT=60

setup() {
  load test_helper
  FAKE_BIN="${BATS_TEST_TMPDIR}/fake_bin"
  FAKE_COUNT="${BATS_TEST_TMPDIR}/ros2.count"
  mkdir -p "${FAKE_BIN}"
  cat >"${FAKE_BIN}/ros2" <<'SH'
#!/usr/bin/env bash
trap '' TERM INT HUP
n=$(($(cat "${FAKE_COUNT}" 2>/dev/null || echo 0) + 1))
echo "${n}" >"${FAKE_COUNT}"
if [[ "${FAKE_MODE}" == hang || "${n}" -le 1 ]]; then
  while :; do sleep 1; done
fi
case "$1" in
  node)
    echo "${FAKE_NODE}"
    echo '  Subscribers:'
    for t in ${FAKE_SUBS}; do echo "    ${t}: std_msgs/msg/String"; done
    echo '  Publishers:'
    for t in ${FAKE_PUBS}; do echo "    ${t}: std_msgs/msg/String"; done
    ;;
  topic)
    printf '%s\n' 'Type: sensor_msgs/msg/Image' '' 'Node name: frame_source' 'Node namespace: /t' \
      'Topic type: sensor_msgs/msg/Image' 'Endpoint type: SUBSCRIPTION' 'QoS profile:' \
      '  Reliability: RELIABLE' '  Durability: VOLATILE'
    ;;
esac
SH
  chmod +x "${FAKE_BIN}/ros2"
  export FAKE_BIN FAKE_COUNT BATS_TEST_TMPDIR
}

extract_fn() {
  awk -v fn="$1" '
    $0 ~ "^" fn "\\(\\) \\{" { p = 1 }
    p { print }
    p && /^}$/ { p = 0 }
  ' "$2"
}

run_bounded() {
  local mode="$1" prelude="$2" call="$3"
  local script="${BATS_TEST_TMPDIR}/driver.bash"
  {
    echo "${prelude}"
    cat <<'SH'
NODE_LOG="${BATS_TEST_TMPDIR}/node.log"
PROBE_LOG="${NODE_LOG}"
: >"${NODE_LOG}"
sleep 600 3>&- &
NODE_PID=$!
PROBE_PID="${NODE_PID}"
trap 'kill "${NODE_PID}" 2>/dev/null' EXIT
export PATH="${FAKE_BIN}:${PATH}"
SH
    echo "${call}"
  } >"${script}"
  local start=${SECONDS}
  run env FAKE_MODE="${mode}" FAKE_NODE="${FAKE_NODE}" FAKE_SUBS="${FAKE_SUBS}" FAKE_PUBS="${FAKE_PUBS}" \
    timeout --kill-after=5 "${OUTER_LIMIT}" bash "${script}" 3>&-
  ELAPSED=$((SECONDS - start))
  echo "mode=${mode} exit=${status} elapsed=${ELAPSED}s ros2_calls=$(cat "${FAKE_COUNT}" 2>/dev/null || echo 0)"
  echo "${output}"
}

assert_not_stuck() {
  [ "${status}" -ne 124 ] && [ "${status}" -ne 137 ] || {
    echo "helper did not return within ${OUTER_LIMIT}s (killed by the outer timeout)"
    return 1
  }
}

node_helper_prelude() {
  echo "source '${BATS_TEST_DIRNAME}/node_helper.bash'"
}

topic_override_prelude() {
  echo 'PROBE_NODE=/t/topic_probe'
  extract_fn node_topics "${BATS_TEST_DIRNAME}/05_topic_override.bats"
  extract_fn wait_for_endpoints "${BATS_TEST_DIRNAME}/05_topic_override.bats"
}

frame_source_endpoints() {
  FAKE_NODE=/t/frame_source
  FAKE_SUBS="/t/frame_source/input/camera_info /t/frame_source/input/color /t/frame_source/input/depth"
  FAKE_PUBS=/t/frame_source/output/frame
}

@test "node_helper wait_for_endpoints: a ros2 that never exits makes it fail within the total limit" {
  frame_source_endpoints
  run_bounded hang "$(node_helper_prelude)" 'wait_for_endpoints'
  assert_not_stuck
  [ "${status}" -ne 0 ]
}

@test "node_helper wait_for_endpoints: a ros2 call that hangs once is retried until it answers" {
  frame_source_endpoints
  run_bounded once "$(node_helper_prelude)" 'wait_for_endpoints && echo "SUBS=$(xargs <<<"${SUBS}")" && echo "PUBS=${PUBS}"'
  assert_not_stuck
  [ "${status}" -eq 0 ]
  grep -qx 'SUBS=/t/frame_source/input/camera_info /t/frame_source/input/color /t/frame_source/input/depth' <<<"${output}"
  grep -qx 'PUBS=/t/frame_source/output/frame' <<<"${output}"
}

@test "node_helper endpoint_info: a ros2 that never exits makes it fail within the total limit" {
  frame_source_endpoints
  run_bounded hang "$(node_helper_prelude)" 'endpoint_info /t/frame_source/input/color SUBSCRIPTION'
  assert_not_stuck
  [ "${status}" -ne 0 ]
}

@test "node_helper endpoint_info: a ros2 call that hangs once is retried until it answers" {
  frame_source_endpoints
  run_bounded once "$(node_helper_prelude)" 'endpoint_info /t/frame_source/input/color SUBSCRIPTION'
  assert_not_stuck
  [ "${status}" -eq 0 ]
  grep -qx 'sensor_msgs/msg/Image RELIABLE VOLATILE' <<<"${output}"
}

@test "05_topic_override wait_for_endpoints: a ros2 that never exits makes it fail within the total limit" {
  FAKE_NODE=/t/topic_probe FAKE_SUBS=/t/topic_probe/input/data FAKE_PUBS=/t/topic_probe/output/data
  run_bounded hang "$(topic_override_prelude)" 'wait_for_endpoints'
  assert_not_stuck
  [ "${status}" -ne 0 ]
}

@test "05_topic_override wait_for_endpoints: a ros2 call that hangs once is retried until it answers" {
  FAKE_NODE=/t/topic_probe FAKE_SUBS=/t/topic_probe/input/data FAKE_PUBS=/t/topic_probe/output/data
  run_bounded once "$(topic_override_prelude)" 'wait_for_endpoints && echo "SUBS=${SUBS}" && echo "PUBS=${PUBS}"'
  assert_not_stuck
  [ "${status}" -eq 0 ]
  grep -qx 'SUBS=/t/topic_probe/input/data' <<<"${output}"
  grep -qx 'PUBS=/t/topic_probe/output/data' <<<"${output}"
}
