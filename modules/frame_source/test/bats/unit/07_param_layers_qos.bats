#!/usr/bin/env bats
# Parameter layers and QoS of the node frame_source (template node-spec,
# "參數分層" and "QoS"), on its ports input.color, input.depth,
# input.camera_info and output.frame.
#
# Parameter layers, later wins: repo param file < deployment param file <
# ROS param at start (-p). launch/frame_source.launch.xml takes the deployment
# param file as the launch argument DEPLOY_ARG (default empty = none); when
# given, it is loaded after the repo param file. The layers are observed on
# the topic parameters topics.<dir>.<port>.
#
# QoS: every endpoint's QoS comes from the parameters
# qos.<dir>.<port>.{reliability,durability,history,depth}, one set per port;
# their defaults live in the repo param file only (no default in code). The
# schema requires them and restricts their values. `ros2 topic info -v` shows
# a remote endpoint's reliability and durability; history and depth show as
# UNKNOWN there, so those two are checked through the param file, the schema
# and the mandatory-parameter tests only.
#
# Install: only the top-level config/*.param.yaml files go to
# share/frame_source_ros/config/; node_helper.bash plants a base component dir
# (config/shell/) and a stray top-level file in the build copy.

DEPLOY_ARG=deploy_param_file
QOS_KEYS=(reliability durability history depth)

setup_file() {
  load test_helper
  load node_helper
  rs_node_build_once
}

setup() {
  load test_helper
  load node_helper
  node_setup 170
  REPO_CONFIG="${RS_SRC}/config/frame_source.param.yaml"
  SCHEMA="${RS_SRC}/schema/frame_source.schema.json"
  PS="${RS_SRC}/script/lint/param_schema.sh"
}

teardown() {
  node_teardown
}

# The other value of a two-valued QoS policy.
flip() {
  case "$1" in
    reliable) echo best_effort ;;
    best_effort) echo reliable ;;
    volatile) echo transient_local ;;
    transient_local) echo volatile ;;
    *) echo "flip: unexpected value $1" >&2; return 1 ;;
  esac
}

# expect_qos <port> <reliability> <durability> (param spelling): the node's
# endpoint of <port> on its repo-file topic has that QoS.
expect_qos() {
  local got want
  got="$(endpoint_info "${PORT_TOPIC[$1]}" "$(port_kind "$1")")" || return 1
  got="${got#* }"
  want="$(tr '[:lower:]' '[:upper:]' <<<"$2 $3")"
  echo "$1: got [${got}] want [${want}]"
  [ "${got}" = "${want}" ]
}

# repo_qos <port> <key>: the repo param file's qos.<port>.<key>.
repo_qos() {
  param_get "${REPO_CONFIG}" "qos.$1.$2"
}

# schema_check <param file>: run param_schema.sh against the repo schema.
schema_check() {
  run "${PS}" "$1" "${SCHEMA}"
  echo "exit=${status}"
  echo "${output}"
}

# --- parameter layers ----------------------------------------------------------

@test "launch with deploy_param_file: the deployment file's topic wins over the repo file" {
  local deploy="${BATS_TEST_TMPDIR}/deploy.param.yaml"
  # Only one topic: every other parameter must still come from the repo file.
  cat >"${deploy}" <<'YAML'
/**:
  ros__parameters:
    topics:
      input:
        color: /deploy/color
YAML
  start_launch "${DEPLOY_ARG}:=${deploy}"
  wait_for_endpoints
  echo "subscribers: ${SUBS}"
  grep -qx /deploy/color <<<"${SUBS}"
  grep -qx "${DEPTH_TOPIC}" <<<"${SUBS}"
  grep -qx "${INFO_TOPIC}" <<<"${SUBS}"
  if grep -qx "${COLOR_TOPIC}" <<<"${SUBS}"; then echo "repo color topic still used"; false; fi
}

@test "launch with deploy_param_file: the deployment file overrides a QoS parameter" {
  local deploy="${BATS_TEST_TMPDIR}/deploy.param.yaml" rel dur
  rel="$(repo_qos output.frame reliability)"
  dur="$(repo_qos output.frame durability)"
  cat >"${deploy}" <<YAML
/**:
  ros__parameters:
    qos:
      output:
        frame:
          reliability: $(flip "${rel}")
YAML
  start_launch "${DEPLOY_ARG}:=${deploy}"
  expect_qos output.frame "$(flip "${rel}")" "${dur}"
}

@test "repo file < deployment file < -p: -p wins (ros2 run)" {
  local deploy="${BATS_TEST_TMPDIR}/deploy.param.yaml"
  cat >"${deploy}" <<'YAML'
/**:
  ros__parameters:
    topics:
      output:
        frame: /deploy/frame
YAML
  start_run --params-file "$(repo_params)" --params-file "${deploy}" \
    -p topics.output.frame:=/cli/frame
  wait_for_endpoints
  echo "publishers: ${PUBS}"
  [ "${PUBS}" = /cli/frame ]
}

# --- topics: param file ---------------------------------------------------------

@test "repo param file sets topics.<dir>.<port> to ~/<dir>/<port> for every port" {
  local port v
  for port in "${PORTS[@]}"; do
    v="$(param_get "${REPO_CONFIG}" "topics.${port}" 2>/dev/null)" ||
      { echo "missing topics.${port}"; return 1; }
    echo "topics.${port}=${v}"
    [ "${v}" = "~/${port%%.*}/${port#*.}" ] || return 1
  done
}

@test "schema requires topics.<dir>.<port> for every port" {
  local port f
  for port in "${PORTS[@]}"; do
    f="${BATS_TEST_TMPDIR}/no_topic_${port}.param.yaml"
    param_edit "${REPO_CONFIG}" "${f}" "topics.${port}"
    schema_check "${f}"
    [ "${status}" -eq 1 ] || { echo "accepted without topics.${port}"; return 1; }
    grep -q "${port#*.}" <<<"${output}" || { echo "does not name ${port}"; return 1; }
  done
}

# --- QoS: param file and schema -------------------------------------------------

@test "repo param file sets qos.<dir>.<port>.{reliability,durability,history,depth} for every port" {
  local port key v
  for port in "${PORTS[@]}"; do
    for key in "${QOS_KEYS[@]}"; do
      v="$(repo_qos "${port}" "${key}" 2>/dev/null)" ||
        { echo "missing qos.${port}.${key}"; return 1; }
      echo "qos.${port}.${key}=${v}"
    done
  done
}

@test "schema requires every qos.<dir>.<port>.* key" {
  local port key f
  for port in "${PORTS[@]}"; do
    for key in "${QOS_KEYS[@]}"; do
      f="${BATS_TEST_TMPDIR}/no_${port}_${key}.param.yaml"
      param_edit "${REPO_CONFIG}" "${f}" "qos.${port}.${key}"
      schema_check "${f}"
      [ "${status}" -eq 1 ] || { echo "accepted without qos.${port}.${key}"; return 1; }
      grep -q "${key}" <<<"${output}" || { echo "does not name ${key}"; return 1; }
    done
  done
}

@test "schema rejects reliability/durability/history values outside the enum" {
  local port key f
  for port in "${PORTS[@]}"; do
    for key in reliability durability history; do
      repo_qos "${port}" "${key}" >/dev/null || { echo "repo file lacks qos.${port}.${key}"; return 1; }
      f="${BATS_TEST_TMPDIR}/bad_${port}_${key}.param.yaml"
      param_edit "${REPO_CONFIG}" "${f}" "qos.${port}.${key}" bogus
      schema_check "${f}"
      [ "${status}" -eq 1 ] || { echo "accepted qos.${port}.${key}: bogus"; return 1; }
      grep -q "${key}" <<<"${output}" || { echo "does not name ${key}"; return 1; }
    done
  done
}

@test "schema rejects depth 0, a negative depth and a non-integer depth" {
  local port v f n=0
  for port in "${PORTS[@]}"; do
    repo_qos "${port}" depth >/dev/null || { echo "repo file lacks qos.${port}.depth"; return 1; }
    for v in 0 -1 2.5 '"ten"'; do
      n=$((n + 1))
      f="${BATS_TEST_TMPDIR}/depth_${n}.param.yaml"
      param_edit "${REPO_CONFIG}" "${f}" "qos.${port}.depth" "${v}"
      schema_check "${f}"
      [ "${status}" -eq 1 ] || { echo "accepted qos.${port}.depth: ${v}"; return 1; }
      grep -q depth <<<"${output}" || { echo "does not name depth"; return 1; }
    done
  done
}

@test "schema accepts the other value of each two-valued policy" {
  local port key v f
  for port in "${PORTS[@]}"; do
    for key in reliability durability; do
      v="$(repo_qos "${port}" "${key}")"
      f="${BATS_TEST_TMPDIR}/alt_${port}_${key}.param.yaml"
      param_edit "${REPO_CONFIG}" "${f}" "qos.${port}.${key}" "$(flip "${v}")"
      schema_check "${f}"
      [ "${status}" -eq 0 ] || { echo "rejected qos.${port}.${key}: $(flip "${v}")"; return 1; }
    done
  done
}

# --- QoS: running node ----------------------------------------------------------

@test "every endpoint's QoS matches the repo param file (topic info -v)" {
  start_run --params-file "$(repo_params)"
  local port
  for port in "${PORTS[@]}"; do
    expect_qos "${port}" "$(repo_qos "${port}" reliability)" "$(repo_qos "${port}" durability)" ||
      return 1
  done
}

@test "-p qos.output.frame.reliability/durability changes the publisher QoS" {
  local rel dur
  rel="$(flip "$(repo_qos output.frame reliability)")"
  dur="$(flip "$(repo_qos output.frame durability)")"
  start_run --params-file "$(repo_params)" \
    -p "qos.output.frame.reliability:=${rel}" -p "qos.output.frame.durability:=${dur}"
  expect_qos output.frame "${rel}" "${dur}"
}

@test "-p qos.output.frame.reliability:=best_effort makes the publisher BEST_EFFORT" {
  start_run --params-file "$(repo_params)" -p qos.output.frame.reliability:=best_effort
  expect_qos output.frame best_effort "$(repo_qos output.frame durability)"
}

@test "-p qos.input.<port>.reliability/durability changes only that subscription's QoS" {
  local port other rel dur args=()
  for port in input.color input.depth input.camera_info; do
    rel="$(flip "$(repo_qos "${port}" reliability)")"
    dur="$(flip "$(repo_qos "${port}" durability)")"
    start_run --params-file "$(repo_params)" \
      -p "qos.${port}.reliability:=${rel}" -p "qos.${port}.durability:=${dur}"
    expect_qos "${port}" "${rel}" "${dur}" || return 1
    for other in input.color input.depth input.camera_info; do
      [ "${other}" = "${port}" ] && continue
      expect_qos "${other}" "$(repo_qos "${other}" reliability)" "$(repo_qos "${other}" durability)" ||
        { echo "changing ${port} changed ${other}"; return 1; }
    done
    node_teardown
    NODE_PID=""
  done
}

@test "a param file without a qos.<dir>.<port>.* key: node fails naming it" {
  require_build
  local params port key f
  params="$(repo_params)"
  for port in "${PORTS[@]}"; do
    for key in "${QOS_KEYS[@]}"; do
      f="${BATS_TEST_TMPDIR}/no_${port}_${key}.param.yaml"
      param_edit "${params}" "${f}" "qos.${port}.${key}"
      start_fails --params-file "${f}"
      echo "(without qos.${port}.${key})"
      exited_by_itself || return 1
      grep -qF "qos.${port}.${key}" <<<"${output}" || return 1
    done
  done
}

@test "an invalid QoS value at start: node fails naming the parameter" {
  require_build
  start_fails --params-file "$(repo_params)" -p qos.output.frame.reliability:=bogus
  exited_by_itself
  grep -qF 'qos.output.frame.reliability' <<<"${output}"
}

# --- install: only top-level config/*.param.yaml -------------------------------

@test "share/frame_source_ros/config holds exactly the top-level config/*.param.yaml files" {
  require_build
  local share want got
  share="$(share_dir)"
  want="$(cd "${RS_SRC}/config" && find . -maxdepth 1 -type f -name '*.param.yaml' | sort)"
  got="$(cd "${share}/config" && find . ! -type d | sort)"
  echo "want:"; echo "${want}"
  echo "got:"; echo "${got}"
  [ -n "${want}" ]
  [ "${got}" = "${want}" ]
}

@test "the planted base component dir config/shell/ is not installed" {
  require_build
  local share
  share="$(share_dir)"
  [ ! -e "${share}/config/shell" ] || { echo "installed: ${share}/config/shell"; ls -R "${share}/config"; false; }
  [ ! -e "${share}/config/notes.txt" ] || { echo "installed: ${share}/config/notes.txt"; false; }
}
