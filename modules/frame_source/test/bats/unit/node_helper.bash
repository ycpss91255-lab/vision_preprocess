# Shared helpers for the specs that run the example node frame_source
# (06_example_node, 07_param_layers_qos). Load after test_helper.
#
# The repo is colcon-built once per container run from its own writable
# copy (${RS_WS}/node_src). That copy also gets files planted under config/
# that are not top-level *.param.yaml (a base component directory
# config/shell/ and a stray top-level file): only the top-level
# *.param.yaml files may end up in share/frame_source_ros/config/ (07 checks this).
#
# Each node test runs on its own ROS_DOMAIN_ID (localhost only), under a
# timeout; node_teardown stops the node (and the launch process).

NODE=/t/frame_source
IN_TOPIC=/t/frame_source/input/data
OUT_TOPIC=/t/frame_source/output/data
NODE_WS="${RS_WS}/node_ws"
NODE_SRC="${RS_WS}/node_src"

# Files planted in the build copy, relative to its root (see above).
RS_PLANTED_CONFIG=(config/shell/x config/shell/extra.param.yaml config/notes.txt)

# Call from setup(): sources the install, sets the per-test node state.
# <domain base>: ROS_DOMAIN_ID = base + test number (one base per file).
node_setup() {
  if [[ -f "${NODE_WS}/install/setup.bash" ]]; then
    # shellcheck disable=SC1091
    source "${NODE_WS}/install/setup.bash"
  fi
  NODE_LOG="${BATS_TEST_TMPDIR}/node.log"
  NODE_PID=""
  PUB_PID=""
  export ROS_DOMAIN_ID=$(($1 + BATS_TEST_NUMBER))
  export ROS_LOCALHOST_ONLY=1
}

# Call from teardown().
node_teardown() {
  local pid
  for pid in "${PUB_PID}" "${NODE_PID}"; do
    [[ -n "${pid}" ]] || continue
    # GNU timeout leads its own process group: signal the whole group so
    # `ros2 launch` and the node it started both go.
    kill -INT -- "-${pid}" 2>/dev/null || kill -INT "${pid}" 2>/dev/null || true
    for _ in 1 2 3 4 5 6 7 8 9 10; do
      kill -0 "${pid}" 2>/dev/null || break
      sleep 0.5
    done
    kill -KILL -- "-${pid}" 2>/dev/null || kill -KILL "${pid}" 2>/dev/null || true
  done
  wait 2>/dev/null || true
  # `ros2 topic pub` has no --no-daemon and starts a ros2 daemon: stop it.
  ros2 daemon stop >/dev/null 2>&1 || true
}

# colcon build the build copy once per container run (frame_source_ros and what it
# depends on); records exit status and log.
rs_node_build_once() {
  local ws="${NODE_WS}"
  if [[ ! -f "${ws}/build.status" ]]; then
    local src="${NODE_SRC}" rc=0 f
    rm -rf "${src}"
    mkdir -p "${src}" "${ws}"
    cp -a "${RS_SRC}/." "${src}/"
    rm -rf "${src}/target"
    for f in "${RS_PLANTED_CONFIG[@]}"; do
      mkdir -p "$(dirname "${src}/${f}")"
      echo "planted by the spec: must not be installed" >"${src}/${f}"
    done
    (
      cd "${ws}" &&
        COLCON_LOG_PATH="${ws}/log" colcon build \
          --base-paths "${src}" \
          --packages-up-to frame_source_ros \
          --build-base "${ws}/build" \
          --install-base "${ws}/install" \
          --event-handlers console_direct+
    ) >"${ws}/build.log" 2>&1 || rc=$?
    echo "${rc}" >"${ws}/build.status"
  fi
}

# Fail the test (with the build log) unless colcon built frame_source_ros.
require_build() {
  if [[ "$(cat "${NODE_WS}/build.status")" != "0" ]]; then
    echo "colcon build of frame_source_ros failed:"
    tail -n 60 "${NODE_WS}/build.log"
    return 1
  fi
  [[ -f "${NODE_WS}/install/setup.bash" ]] || { echo "no install/setup.bash"; return 1; }
}

# share/frame_source_ros of the colcon install.
share_dir() {
  ros2 pkg prefix --share frame_source_ros 2>/dev/null
}

# Installed repo param file (fails if missing).
repo_params() {
  local f
  f="$(share_dir)/config/frame_source.param.yaml"
  [[ -f "${f}" ]] || { echo "not installed: ${f}" >&2; return 1; }
  echo "${f}"
}

# The processing.prefix value written in a param file.
prefix_in() {
  python3 -c '
import sys, yaml
p = yaml.safe_load(open(sys.argv[1]))["/**"]["ros__parameters"]["processing"]["prefix"]
if not isinstance(p, str):
    sys.exit("processing.prefix is not a string: %r" % (p,))
print(p)
' "$1"
}

# start_node <cmd...>: run cmd under timeout (its own process group), in
# the background.
start_node() {
  timeout --signal=INT --kill-after=5 120 "$@" >"${NODE_LOG}" 2>&1 3>&- &
  NODE_PID=$!
}

# start_launch [<name>:=<value>...]: `ros2 launch` the installed
# frame_source.launch.xml pushed into namespace /t, via a wrapper launch file
# that passes the given launch arguments to the include.
start_launch() {
  require_build || return 1
  local wrapper="${BATS_TEST_TMPDIR}/wrap.launch.xml" a args=""
  for a in "$@"; do
    args+="      <arg name=\"${a%%:=*}\" value=\"${a#*:=}\"/>"$'\n'
  done
  cat >"${wrapper}" <<XML
<launch>
  <group>
    <push-ros-namespace namespace="t"/>
    <include file="\$(find-pkg-share frame_source_ros)/launch/frame_source.launch.xml">
${args}    </include>
  </group>
</launch>
XML
  start_node ros2 launch "${wrapper}"
}

# start_run <ros args...>: `ros2 run frame_source_ros frame_source` in namespace /t.
start_run() {
  require_build || return 1
  start_node ros2 run frame_source_ros frame_source --ros-args -r __ns:=/t "$@"
}

# Topics listed under "<section>:" of `ros2 node info`, minus the ones
# every node has.
node_topics() {
  local section="$1" info="$2"
  awk -v want="  ${section}:" '
    /^  [A-Z][A-Za-z ]*:$/ { insec = ($0 == want); next }
    insec && /^    \// { sub(/^ +/, ""); sub(/:.*/, ""); print }
  ' <<<"${info}" | grep -vxE '/parameter_events|/rosout' | sort
}

dump_node_log() {
  echo "node log:"
  cat "${NODE_LOG}"
}

# wait_for_endpoints: poll `ros2 node info /t/frame_source` until it shows a
# subscriber and a publisher of its own (~30 s). Sets SUBS / PUBS.
wait_for_endpoints() {
  local info=""
  SUBS="" PUBS=""
  for _ in $(seq 1 15); do
    if ! kill -0 "${NODE_PID}" 2>/dev/null; then
      echo "node exited early"
      dump_node_log
      return 1
    fi
    info="$(ros2 node info --no-daemon --spin-time 1 "${NODE}" 2>/dev/null)" || true
    SUBS="$(node_topics Subscribers "${info}")"
    PUBS="$(node_topics Publishers "${info}")"
    [[ -n "${SUBS}" && -n "${PUBS}" ]] && return 0
    sleep 1
  done
  echo "timed out waiting for ${NODE} endpoints; last info:"
  echo "${info}"
  dump_node_log
  return 1
}

# roundtrip <text>: publish std_msgs/String <text> on the input until one
# message arrives on the output; prints the received data.
roundtrip() {
  local text="$1" got="${BATS_TEST_TMPDIR}/echo.out"
  wait_for_endpoints || return 1
  timeout --kill-after=5 30 ros2 topic echo --no-daemon --once --field data "${OUT_TOPIC}" std_msgs/msg/String \
    >"${got}" 2>&1 &
  local echo_pid=$!
  timeout --signal=INT --kill-after=5 40 ros2 topic pub -r 2 "${IN_TOPIC}" std_msgs/msg/String \
    "{data: '${text}'}" >/dev/null 2>&1 3>&- &
  PUB_PID=$!
  local rc=0
  wait "${echo_pid}" || rc=$?
  kill -INT "${PUB_PID}" 2>/dev/null || true
  if [[ "${rc}" -ne 0 ]]; then
    echo "no message on ${OUT_TOPIC} (echo exit ${rc}):"
    cat "${got}"
    dump_node_log
    return 1
  fi
  # `--field data` prints the value, then a `---` separator. Read by the specs.
  # shellcheck disable=SC2034
  RECEIVED="$(sed '/^---$/d' "${got}")"
}
