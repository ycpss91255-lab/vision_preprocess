#!/usr/bin/env bats

NODE_FQN=/frame_source

setup() {
  export ROS_LOCALHOST_ONLY=1
  export ROS_DOMAIN_ID=$((60 + BATS_TEST_NUMBER))
  export ROS_NODE_READY_DIR="${BATS_TEST_TMPDIR}/ready"
  LAUNCH_LOG="${BATS_TEST_TMPDIR}/launch.log"
  LAUNCH_PID=""
}

teardown() {
  if [[ -n "${LAUNCH_PID}" ]]; then
    kill -INT -- "-${LAUNCH_PID}" 2>/dev/null || kill -INT "${LAUNCH_PID}" 2>/dev/null || true
    for _ in $(seq 1 10); do
      kill -0 "${LAUNCH_PID}" 2>/dev/null || break
      sleep 0.5
    done
    kill -KILL -- "-${LAUNCH_PID}" 2>/dev/null || kill -KILL "${LAUNCH_PID}" 2>/dev/null || true
  fi
  wait 2>/dev/null || true
  timeout --kill-after=5 30 ros2 daemon stop >/dev/null 2>&1 || true
}

start_default() {
  setsid timeout --signal=INT --kill-after=5 120 \
    ros2 launch frame_source_ros frame_source.launch.xml >"${LAUNCH_LOG}" 2>&1 3>&- &
  LAUNCH_PID=$!
}

wait_ready() {
  for _ in $(seq 1 60); do
    if ! kill -0 "${LAUNCH_PID}" 2>/dev/null; then
      echo "launch exited early:"
      cat "${LAUNCH_LOG}"
      return 1
    fi
    timeout --kill-after=2 10 ros2 run frame_source_ros node_ready "${NODE_FQN}" >/dev/null 2>&1 && return 0
    sleep 1
  done
  echo "node_ready ${NODE_FQN} did not succeed within 60 s:"
  cat "${LAUNCH_LOG}"
  return 1
}

@test "smoke: runs as a non-root user" {
  run id -u
  echo "uid=${output}"
  [ "${output}" != 0 ]
}

@test "smoke: launched with the default params the node becomes ready" {
  start_default
  wait_ready
}

@test "smoke: the ready node lists tolerance_ns, buffer_size and max_age_ns" {
  start_default
  wait_ready
  local out p
  out="$(timeout --kill-after=5 30 ros2 param list "${NODE_FQN}" 2>&1)" || { echo "${out}"; false; }
  echo "${out}"
  for p in tolerance_ns buffer_size max_age_ns; do
    grep -Eq "^[[:space:]]*${p}\$" <<<"${out}" || { echo "missing param ${p}"; false; }
  done
}
