#!/usr/bin/env bats
# vision_preprocess#1 (R1): module.toml declares frame_source's ports for
# the scheduler (pipeline_scheduler#2 module contract, doc/contract.md
# section 2; D32).
#
# Interface under test (ros_layer_plan.md, set by the repo lead):
#   module.toml at the module root
#     [module] name = "frame_source"
#     inputs:  color (sensor_msgs/msg/Image), depth (sensor_msgs/msg/Image),
#              camera_info (sensor_msgs/msg/CameraInfo)
#     outputs: frame (vision_interfaces/msg/Frame)
#     no [request_params]
# Port names are the node's ~/input/<port> and ~/output/<port>; the node
# side is checked with the node integration (R3), not here.
#
# test/lib/module_toml_check.py applies the contract's parse rules; its own
# cases run on test/fixtures/module_toml/ first, so a pass on module.toml
# is not a checker that accepts everything.

setup() {
  load test_helper
  CHECK="${RS_SRC}/test/lib/module_toml_check.py"
  MF="${RS_FIXTURES}/module_toml"
  MODULE_TOML="${RS_SRC}/module.toml"
}

check() {
  run python3 -I "${CHECK}" "$1"
  echo "exit=${status}"
  echo "${output}"
}

# spec_field <python expression on s (= parsed spec)>: prints its value.
spec_field() {
  python3 -I "${CHECK}" "${MODULE_TOML}" | python3 -c '
import json, sys
s = json.load(sys.stdin)
print(json.dumps(eval(sys.argv[1]), sort_keys=True))
' "$1"
}

# --- the checker itself (contract rules) ---------------------------------------

@test "checker: a valid module.toml passes" {
  check "${MF}/ok.toml"
  [ "${status}" -eq 0 ]
}

@test "checker: a type that is not <pkg>/msg/<Type> fails and names it" {
  local f
  for f in type_no_msg type_srv type_empty_part; do
    check "${MF}/${f}.toml"
    [ "${status}" -eq 1 ] || { echo "${f}: not rejected"; false; }
    grep -q 'type' <<<"${output}"
  done
}

@test "checker: unknown fields fail (top level, [module], port)" {
  local f
  for f in unknown_top_key unknown_module_key unknown_port_key; do
    check "${MF}/${f}.toml"
    [ "${status}" -eq 1 ] || { echo "${f}: not rejected"; false; }
    grep -q 'unknown field' <<<"${output}"
  done
}

@test "checker: empty names fail (module name, port, request param key)" {
  local f
  for f in empty_name empty_port empty_request_key; do
    check "${MF}/${f}.toml"
    [ "${status}" -eq 1 ] || { echo "${f}: not rejected"; false; }
  done
}

@test "checker: a port name in both inputs and outputs fails" {
  check "${MF}/shared_port.toml"
  [ "${status}" -eq 1 ]
  grep -q 'image' <<<"${output}"
}

@test "checker: unparsable TOML and a missing file exit 2" {
  check "${MF}/broken.toml"
  [ "${status}" -eq 2 ]
  check "${MF}/does_not_exist.toml"
  [ "${status}" -eq 2 ]
}

# --- frame_source's module.toml ------------------------------------------------

@test "module.toml exists at the module root" {
  [ -f "${MODULE_TOML}" ] || { echo "missing ${MODULE_TOML}"; false; }
}

@test "module.toml follows the module contract" {
  check "${MODULE_TOML}"
  [ "${status}" -eq 0 ]
}

@test "module.toml: [module] name is frame_source" {
  run spec_field 's["name"]'
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ "${output}" = '"frame_source"' ]
}

@test "module.toml: inputs are color, depth (Image) and camera_info (CameraInfo)" {
  run spec_field 'sorted((p["port"], p["type"]) for p in s["inputs"])'
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ "${output}" = '[["camera_info", "sensor_msgs/msg/CameraInfo"], ["color", "sensor_msgs/msg/Image"], ["depth", "sensor_msgs/msg/Image"]]' ]
}

@test "module.toml: the only output is frame (vision_interfaces/msg/Frame)" {
  run spec_field '[(p["port"], p["type"]) for p in s["outputs"]]'
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ "${output}" = '[["frame", "vision_interfaces/msg/Frame"]]' ]
}

@test "module.toml: no [request_params]" {
  run spec_field 's["request_params"]'
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ "${output}" = 'null' ]
}
