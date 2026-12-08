#!/usr/bin/env bats
# vision_preprocess#1 (R3): the node frame_source, end to end (structure
# from the ros_node-rs template).
#
# Structure under test (ros_layer_plan.md, set by the repo lead):
#   - node `frame_source`: the bin target of the ros crate (ros/src/main.rs,
#     Cargo package frame_source_ros). It subscribes ~/input/color and
#     ~/input/depth (sensor_msgs/msg/Image) and ~/input/camera_info
#     (sensor_msgs/msg/CameraInfo), and publishes ~/output/frame
#     (vision_interfaces/msg/Frame). Frames go out on a scheduler command
#     (ONCE / CONTINUOUS), which needs the integration package
#     (pipeline_scheduler#2); until then only the endpoints are checked here
#     and the frame logic in ros/tests/hooks.rs.
#   - tolerance_ns and buffer_size are mandatory parameters (no default in
#     code); a missing or invalid one stops the node at start, naming it.
#   - ROS package frame_source_ros: ros/package.xml, built with colcon
#     (colcon-ros-cargo), runnable as `ros2 run frame_source_ros frame_source`.
#   - config/frame_source.param.yaml, schema/frame_source.schema.json and
#     launch/frame_source.launch.xml live at the repo root and are installed to
#     share/frame_source_ros/{config,schema,launch}/ (how is up to the
#     implementation; only the result is checked).
#
# Build, node start/stop and topic helpers: node_helper.bash (the repo is
# colcon-built once per container run from a writable copy; each node test
# has its own ROS_DOMAIN_ID and stops the node in teardown).

setup_file() {
  load test_helper
  load node_helper
  rs_node_build_once
}

setup() {
  load test_helper
  load node_helper
  node_setup 140
}

teardown() {
  node_teardown
}

# --- build and install -------------------------------------------------------

@test "colcon builds the repo: ROS package frame_source_ros with executable frame_source" {
  require_build
  run ros2 pkg executables frame_source_ros
  echo "${output}"
  [ "${status}" -eq 0 ]
  grep -qx 'frame_source_ros frame_source' <<<"${output}"
}

@test "frame_source is the bin target of the ros crate (ros/src/main.rs)" {
  local meta
  meta="$(rs_cargo_metadata)"
  python3 -c '
import json, os, sys
meta = json.load(sys.stdin)
want = os.path.realpath(os.path.join(sys.argv[1], "ros", "src", "main.rs"))
for p in meta["packages"]:
    if p["name"] != "frame_source_ros":
        continue
    for t in p["targets"]:
        if t["name"] == "frame_source" and "bin" in t["kind"]:
            got = os.path.realpath(t["src_path"])
            if got != want:
                sys.exit("frame_source bin src_path %s, want %s" % (got, want))
            sys.exit(0)
    sys.exit("frame_source_ros has no bin target frame_source: %s"
             % [(t["name"], t["kind"]) for t in p["targets"]])
sys.exit("no package frame_source_ros")
' "$(rs_stage_src)" <<<"${meta}"
}

@test "config, schema and launch files are installed to share/frame_source_ros" {
  require_build
  local share f
  share="$(share_dir)"
  echo "share=${share}"
  for f in config/frame_source.param.yaml schema/frame_source.schema.json launch/frame_source.launch.xml; do
    [[ -f "${share}/${f}" ]] || { echo "missing ${share}/${f}"; return 1; }
    cmp -s "${share}/${f}" "${RS_SRC}/${f}" || { echo "${f} differs from the repo copy"; return 1; }
  done
}

# --- running node ------------------------------------------------------------

@test "ros2 launch (namespace /t): /t/frame_source subscribes color, depth, camera_info and publishes frame" {
  start_launch
  wait_for_endpoints
  echo "subscribers: ${SUBS}"
  echo "publishers:  ${PUBS}"
  [ "${SUBS}" = "${IN_TOPICS}" ]
  [ "${PUBS}" = "${OUT_TOPIC}" ]
}

@test "endpoint message types: Image, Image, CameraInfo in; vision_interfaces Frame out (topic info -v)" {
  start_launch
  local port got want
  for port in "${PORTS[@]}"; do
    got="$(endpoint_info "${PORT_TOPIC[${port}]}" "$(port_kind "${port}")")" || return 1
    want="${PORT_TYPE[${port}]}"
    echo "${port}: ${got} (want type ${want})"
    [ "${got%% *}" = "${want}" ] || return 1
  done
}

@test "ros2 run without a param file: exits non-zero and logs a missing parameter" {
  require_build
  local params names
  params="$(repo_params)"
  # Every parameter the repo file sets (dotted names); the log must name one.
  names="$(python3 -c '
import sys, yaml
def walk(d, pre):
    for k, v in d.items():
        if isinstance(v, dict):
            yield from walk(v, pre + k + ".")
        else:
            yield pre + k
for n in walk(yaml.safe_load(open(sys.argv[1]))["/**"]["ros__parameters"], ""):
    print(n)
' "${params}")"
  start_fails
  exited_by_itself
  grep -qFf <(printf '%s\n' "${names}") <<<"${output}" ||
    { echo "log names none of: ${names}"; false; }
}

# --- tolerance_ns / buffer_size at start ---------------------------------------

@test "a param file without tolerance_ns: node fails naming it" {
  require_build
  local f="${BATS_TEST_TMPDIR}/partial.param.yaml"
  param_edit "$(repo_params)" "${f}" tolerance_ns
  start_fails --params-file "${f}"
  exited_by_itself
  grep -qF tolerance_ns <<<"${output}"
}

@test "a param file without buffer_size: node fails naming it" {
  require_build
  local f="${BATS_TEST_TMPDIR}/partial.param.yaml"
  param_edit "$(repo_params)" "${f}" buffer_size
  start_fails --params-file "${f}"
  exited_by_itself
  grep -qF buffer_size <<<"${output}"
}

@test "a negative tolerance_ns at start: node fails naming it" {
  require_build
  start_fails --params-file "$(repo_params)" -p tolerance_ns:=-1
  exited_by_itself
  grep -qF tolerance_ns <<<"${output}"
}

@test "buffer_size 0 or negative at start: node fails naming it" {
  require_build
  local v
  for v in 0 -1; do
    start_fails --params-file "$(repo_params)" -p "buffer_size:=${v}"
    exited_by_itself || { echo "buffer_size ${v}"; return 1; }
    grep -qF buffer_size <<<"${output}" || { echo "buffer_size ${v}: not named"; return 1; }
  done
}

@test "a non-integer tolerance_ns at start: node fails naming it" {
  require_build
  start_fails --params-file "$(repo_params)" -p tolerance_ns:=ten
  exited_by_itself
  grep -qF tolerance_ns <<<"${output}"
}

@test "tolerance_ns 0 and buffer_size 1 are accepted: node comes up" {
  start_run --params-file "$(repo_params)" -p tolerance_ns:=0 -p buffer_size:=1
  wait_for_endpoints
}

# --- template example removed ----------------------------------------------------

@test "the node has no template example parameter processing.prefix" {
  start_run --params-file "$(repo_params)"
  wait_for_endpoints
  run timeout --kill-after=5 20 ros2 param list --no-daemon "${NODE}"
  echo "${output}"
  [ "${status}" -eq 0 ]
  grep -q tolerance_ns <<<"${output}" || { echo "param list shows no tolerance_ns"; false; }
  if grep -q processing <<<"${output}"; then echo "has processing.*"; false; fi
  if grep -qE '\.data$' <<<"${output}"; then echo "has a data port parameter"; false; fi
}

# --- repo param file vs schema (gate) -----------------------------------------
# In this suite, not test/bats/repo: param_schema.sh needs PyYAML and
# jsonschema, which the devel-test image has and the test-tools image lacks.

@test "repo root has config/frame_source.param.yaml and schema/frame_source.schema.json" {
  [ -f "${RS_SRC}/config/frame_source.param.yaml" ] || { echo "missing config/frame_source.param.yaml"; false; }
  [ -f "${RS_SRC}/schema/frame_source.schema.json" ] || { echo "missing schema/frame_source.schema.json"; false; }
}

@test "param_schema.sh --repo . passes on the repo root" {
  [ -f "${RS_SRC}/config/frame_source.param.yaml" ] || { echo "missing config/frame_source.param.yaml"; false; }
  cd "${RS_SRC}"
  run script/lint/param_schema.sh --repo .
  echo "exit=${status}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}
