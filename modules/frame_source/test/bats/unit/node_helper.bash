NODE=/t/frame_source
COLOR_TOPIC=/t/frame_source/input/color
DEPTH_TOPIC=/t/frame_source/input/depth
INFO_TOPIC=/t/frame_source/input/camera_info
OUT_TOPIC=/t/frame_source/output/frame
IN_TOPICS="$(printf '%s\n' "${COLOR_TOPIC}" "${DEPTH_TOPIC}" "${INFO_TOPIC}" | sort)"
PORTS=(input.color input.depth input.camera_info output.frame)
declare -gA PORT_TYPE=(
  [input.color]=sensor_msgs/msg/Image
  [input.depth]=sensor_msgs/msg/Image
  [input.camera_info]=sensor_msgs/msg/CameraInfo
  [output.frame]=vision_interfaces/msg/Frame
)
declare -gA PORT_TOPIC=(
  [input.color]="${COLOR_TOPIC}"
  [input.depth]="${DEPTH_TOPIC}"
  [input.camera_info]="${INFO_TOPIC}"
  [output.frame]="${OUT_TOPIC}"
)
RUN_NODE=(ros2 run frame_source_ros frame_source --ros-args -r __ns:=/t)
NODE_WS="${RS_WS}/node_ws"
NODE_SRC="${RS_WS}/node_src"

RS_PLANTED_CONFIG=(config/shell/x config/shell/extra.param.yaml config/notes.txt)

node_setup() {
  if [[ -f "${NODE_WS}/install/setup.bash" ]]; then
    # shellcheck disable=SC1091
    source "${NODE_WS}/install/setup.bash"
  fi
  NODE_LOG="${BATS_TEST_TMPDIR}/node.log"
  NODE_PID=""
  PUB_PID=""
  export ROS_DOMAIN_ID=$(($1 + BATS_TEST_NUMBER))
  ((ROS_DOMAIN_ID <= 232)) || { echo "ROS_DOMAIN_ID ${ROS_DOMAIN_ID} > 232" >&2; return 1; }
  export ROS_LOCALHOST_ONLY=1
}

node_teardown() {
  local pid
  for pid in "${PUB_PID}" "${NODE_PID}"; do
    [[ -n "${pid}" ]] || continue
    kill -INT -- "-${pid}" 2>/dev/null || kill -INT "${pid}" 2>/dev/null || true
    for _ in 1 2 3 4 5 6 7 8 9 10; do
      kill -0 "${pid}" 2>/dev/null || break
      sleep 0.5
    done
    kill -KILL -- "-${pid}" 2>/dev/null || kill -KILL "${pid}" 2>/dev/null || true
  done
  wait 2>/dev/null || true
  timeout --kill-after=5 30 ros2 daemon stop >/dev/null 2>&1 || true
}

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

require_build() {
  if [[ "$(cat "${NODE_WS}/build.status")" != "0" ]]; then
    echo "colcon build of frame_source_ros failed:"
    tail -n 60 "${NODE_WS}/build.log"
    return 1
  fi
  [[ -f "${NODE_WS}/install/setup.bash" ]] || { echo "no install/setup.bash"; return 1; }
}

share_dir() {
  timeout --kill-after=2 10 ros2 pkg prefix --share frame_source_ros 2>/dev/null
}

repo_params() {
  local f
  f="$(share_dir)/config/frame_source.param.yaml"
  [[ -f "${f}" ]] || { echo "not installed: ${f}" >&2; return 1; }
  echo "${f}"
}

start_node() {
  timeout --signal=INT --kill-after=5 120 "$@" >"${NODE_LOG}" 2>&1 3>&- &
  NODE_PID=$!
}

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

start_run() {
  require_build || return 1
  start_node "${RUN_NODE[@]}" "$@"
}

node_topics() {
  local section="$1" info="$2" sched
  sched="$(param_get "$(repo_params)" scheduler.node 2>/dev/null)" || sched=""
  awk -v want="  ${section}:" '
    /^  [A-Z][A-Za-z ]*:$/ { insec = ($0 == want); next }
    insec && /^    \// { sub(/^ +/, ""); sub(/:.*/, ""); print }
  ' <<<"${info}" |
    awk -v sched="${sched}" '
      $0 == "/parameter_events" || $0 == "/rosout" { next }
      sched != "" && ($0 == sched "/step_command" || $0 == sched "/wiring" ||
        $0 == sched "/step_status") { next }
      { print }
    ' | sort
}

dump_node_log() {
  echo "node log:"
  cat "${NODE_LOG}"
}

node_exited_early() {
  kill -0 "${NODE_PID}" 2>/dev/null && return 1
  echo "node exited early"
  dump_node_log
}

wait_for_endpoints() {
  local info="" deadline=$((SECONDS + 30))
  SUBS="" PUBS=""
  while ((SECONDS < deadline)); do
    node_exited_early && return 1
    info="$(timeout --kill-after=2 10 ros2 node info --no-daemon --spin-time 1 "${NODE}" 2>/dev/null)" || true
    SUBS="$(node_topics Subscribers "${info}")"
    PUBS="$(node_topics Publishers "${info}")"
    [[ "$(grep -c . <<<"${SUBS}")" -ge 3 && -n "${PUBS}" ]] && return 0
    sleep 1
  done
  echo "timed out waiting for ${NODE} endpoints; last info:"
  echo "${info}"
  dump_node_log
  return 1
}

endpoint_info() {
  local topic="$1" kind="$2" info="" got="" deadline=$((SECONDS + 30))
  while ((SECONDS < deadline)); do
    node_exited_early >&2 && return 1
    info="$(timeout --kill-after=2 10 ros2 topic info -v --no-daemon "${topic}" 2>/dev/null)" || true
    got="$(awk -v kind="${kind}" '
      function flush() {
        if (name == "frame_source" && ns == "/t" && type == kind) print mtype, rel, dur
        name = ns = type = rel = dur = ""
      }
      /^Type:/ { mtype = $2 }
      /^Node name:/ { flush(); name = $3 }
      /^Node namespace:/ { ns = $3 }
      /^Endpoint type:/ { type = $3 }
      /^  Reliability:/ { rel = $2 }
      /^  Durability:/ { dur = $2 }
      END { flush() }
    ' <<<"${info}")"
    if [[ -n "${got}" ]]; then
      echo "${got}"
      return 0
    fi
    sleep 1
  done
  echo "timed out waiting for /t/frame_source ${kind} on ${topic}; last info:" >&2
  echo "${info}" >&2
  cat "${NODE_LOG}" >&2
  return 1
}

port_kind() {
  case "$1" in
    input.*) echo SUBSCRIPTION ;;
    output.*) echo PUBLISHER ;;
  esac
}

param_edit() {
  python3 -c '
import sys, yaml
d = yaml.safe_load(open(sys.argv[1]))
root = d["/**"]["ros__parameters"]
*path, last = sys.argv[3].split(".")
chain = [root]
for k in path:
    chain.append(chain[-1].setdefault(k, {}))
if len(sys.argv) > 4:
    chain[-1][last] = yaml.safe_load(sys.argv[4])
else:
    del chain[-1][last]
    for parent, k in reversed(list(zip(chain, path))):
        if parent[k]:
            break
        del parent[k]
yaml.safe_dump(d, open(sys.argv[2], "w"))
' "$@"
}

param_get() {
  python3 -c '
import sys, yaml
v = yaml.safe_load(open(sys.argv[1]))["/**"]["ros__parameters"]
for k in sys.argv[2].split("."):
    v = v[k]
print(v)
' "$1" "$2"
}

start_fails() {
  run timeout --signal=INT --kill-after=5 30 "${RUN_NODE[@]}" "$@"
  echo "exit=${status}"
  echo "${output}"
}

exited_by_itself() {
  [ "${status}" -ne 0 ] || { echo "node exited 0"; return 1; }
  [ "${status}" -ne 124 ] && [ "${status}" -ne 137 ] ||
    { echo "node did not exit by itself (timeout: exit ${status})"; return 1; }
}
