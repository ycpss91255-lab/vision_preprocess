#!/usr/bin/env bats

READY_NAME=t.frame_source

setup_file() {
  load test_helper
  load node_helper
  rs_node_build_once
}

setup() {
  load test_helper
  load node_helper
  node_setup 222
  NODE_BIN="${NODE_WS}/install/frame_source_ros/lib/frame_source_ros/frame_source"
  export ROS_NODE_READY_DIR="${BATS_TEST_TMPDIR}/ready"
  mkdir -p "${ROS_NODE_READY_DIR}"
  READY_FILE="${ROS_NODE_READY_DIR}/${READY_NAME}"
}

teardown() {
  node_teardown
}

node_proc_pid() {
  pgrep -f -- "^${NODE_BIN}( |\$)" | head -n 1
}

alive() {
  local st
  st="$(ps -o stat= -p "$1" 2>/dev/null)"
  [[ -n "${st}" && "${st}" != Z* ]]
}

group_alive() {
  ps -e -o pgid=,stat= | awk -v g="$1" '$1 == g && $2 !~ /^Z/ { found = 1 } END { exit !found }'
}

wait_ready_file() {
  for _ in $(seq 1 60); do
    if ! alive "${NODE_PID}"; then
      echo "node exited early"
      dump_node_log
      return 1
    fi
    [[ -s "${READY_FILE}" ]] && return 0
    sleep 0.5
  done
  echo "no ready file ${READY_FILE} within 30 s"
  dump_node_log
  return 1
}

wait_group_gone() {
  local pgid="$1" limit="$2" t0
  t0="$(date +%s.%N)"
  for _ in $(seq 1 $((limit * 10))); do
    group_alive "${pgid}" || {
      echo "group ${pgid} gone after $(awk -v a="${t0}" -v b="$(date +%s.%N)" 'BEGIN { printf "%.1f", b - a }') s"
      return 0
    }
    sleep 0.1
  done
  echo "group ${pgid} still running ${limit} s after SIG${3:-INT}:"
  ps -e -o pid=,pgid=,stat=,args= | awk -v g="${pgid}" '$2 == g'
  return 1
}

@test "two SIGINTs in quick succession: the node exits 0 and deletes its ready file" {
  require_build
  start_node "${NODE_BIN}" --ros-args -r __ns:=/t --params-file "$(repo_params)"
  wait_ready_file
  local pid rc=0
  pid="$(node_proc_pid)"
  [ -n "${pid}" ]
  [ "$(ps -o comm= -p "${pid}")" = frame_source ] || { echo "pid ${pid} is $(ps -o args= -p "${pid}")"; false; }
  kill -INT "${pid}"
  sleep 0.05
  alive "${pid}" || { echo "node already gone 0.05 s after the first SIGINT"; dump_node_log; false; }
  kill -INT "${pid}"
  wait_group_gone "${NODE_PID}" 10 || { dump_node_log; false; }
  wait "${NODE_PID}" || rc=$?
  NODE_PID=""
  echo "node exit code: ${rc}"
  dump_node_log
  [ "${rc}" -eq 0 ]
  [ ! -e "${READY_FILE}" ] || { echo "ready file left: $(cat "${READY_FILE}")"; false; }
}

@test "two SIGTERMs in quick succession: the node exits 0 and deletes its ready file" {
  require_build
  start_node "${NODE_BIN}" --ros-args -r __ns:=/t --params-file "$(repo_params)"
  wait_ready_file
  local pid rc=0
  pid="$(node_proc_pid)"
  [ -n "${pid}" ]
  [ "$(ps -o comm= -p "${pid}")" = frame_source ] || { echo "pid ${pid} is $(ps -o args= -p "${pid}")"; false; }
  kill -TERM "${pid}"
  sleep 0.05
  alive "${pid}" || { echo "node already gone 0.05 s after the first SIGTERM"; dump_node_log; false; }
  kill -TERM "${pid}"
  wait_group_gone "${NODE_PID}" 10 || { dump_node_log; false; }
  wait "${NODE_PID}" || rc=$?
  NODE_PID=""
  echo "node exit code: ${rc}"
  dump_node_log
  [ "${rc}" -eq 0 ]
  [ ! -e "${READY_FILE}" ] || { echo "ready file left: $(cat "${READY_FILE}")"; false; }
}

@test "ros2 launch, Ctrl-C (SIGINT to ros2 launch and the node): the node exits 0 in the launch log, the group is gone within 5 s" {
  require_build
  export ROS_LOG_DIR="${BATS_TEST_TMPDIR}/roslog"
  start_launch
  wait_ready_file
  local pgid="${NODE_PID}" gone=0 launch_log launch_pid node_pid
  launch_pid="$(pgrep -P "${pgid}" | head -n 1)"
  node_pid="$(node_proc_pid)"
  [ -n "${launch_pid}" ] && [ -n "${node_pid}" ]
  [ "$(ps -o args= -p "${launch_pid}" | grep -c 'ros2 launch')" -eq 1 ] || { echo "pid ${launch_pid} is $(ps -o args= -p "${launch_pid}")"; false; }
  [ "$(ps -o comm= -p "${node_pid}")" = frame_source ] || { echo "pid ${node_pid} is $(ps -o args= -p "${node_pid}")"; false; }
  kill -INT "${launch_pid}" "${node_pid}"
  wait_group_gone "${pgid}" 5 || gone=$?
  [ "${gone}" -eq 0 ] || kill -KILL -- "-${pgid}" 2>/dev/null || true
  wait "${pgid}" 2>/dev/null || true
  NODE_PID=""
  dump_node_log
  launch_log="$(find "${ROS_LOG_DIR}" -name launch.log | head -n 1)"
  [ -n "${launch_log}" ] || { echo "no launch.log under ${ROS_LOG_DIR}"; false; }
  echo "launch.log:"
  cat "${launch_log}"
  [ "${gone}" -eq 0 ]
  ! grep -E '\[frame_source-[0-9]+\]: process has died' "${launch_log}" || false
  grep -E '\[frame_source-[0-9]+\]: process has finished cleanly' "${launch_log}"
}

@test "ros2 run, SIGINT to the process group: the group is gone within 5 s, 10 times in a row" {
  require_build
  local i pgid gone
  for i in $(seq 1 10); do
    rm -f "${READY_FILE}"
    start_run --params-file "$(repo_params)"
    wait_ready_file
    pgid="${NODE_PID}"
    gone=0
    kill -INT -- "-${pgid}"
    echo "run ${i}:"
    wait_group_gone "${pgid}" 5 || gone=$?
    [ "${gone}" -eq 0 ] || kill -KILL -- "-${pgid}" 2>/dev/null || true
    wait "${pgid}" 2>/dev/null || true
    NODE_PID=""
    [ "${gone}" -eq 0 ] || { dump_node_log; false; }
  done
}

check_pre_spin_shutdown() {
  require_build
  local sig="$1" hook="${BATS_TEST_TMPDIR}/pre_spin_signal.so" gate="${BATS_TEST_TMPDIR}/spin"
  local rc=0
  cc -shared -fPIC -o "${hook}" "${RS_FIXTURES}/pre_spin_signal.c" -ldl
  start_node env LD_PRELOAD="${hook}" TEST_READY_FILE="${READY_FILE}" TEST_SIGNAL="${sig}" TEST_ALLOW_SPIN="${gate}" \
    "${NODE_BIN}" --ros-args -r __ns:=/t --params-file "$(repo_params)"
  wait_ready_file
  for _ in $(seq 1 50); do
    grep -q "raised SIG${sig} before spin" "${NODE_LOG}" && break
    sleep 0.1
  done
  grep -q "raised SIG${sig} before spin" "${NODE_LOG}" || { dump_node_log; false; }
  sleep 1
  touch "${gate}"
  wait_group_gone "${NODE_PID}" 10 "${sig}" || { dump_node_log; false; }
  wait "${NODE_PID}" || rc=$?
  NODE_PID=""
  echo "node exit code: ${rc}"
  [ "${rc}" -eq 0 ]
  [ ! -e "${READY_FILE}" ]
}

@test "shutdown before spin: SIGINT exits 0 and deletes the ready file" {
  check_pre_spin_shutdown INT
}

@test "shutdown before spin: SIGTERM exits 0 and deletes the ready file" {
  check_pre_spin_shutdown TERM
}
