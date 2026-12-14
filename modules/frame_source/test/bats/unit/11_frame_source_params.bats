#!/usr/bin/env bats
setup() {
  load test_helper
  PS="${RS_SRC}/script/lint/param_schema.sh"
  CONFIG="${RS_SRC}/config/frame_source.param.yaml"
  SCHEMA="${RS_SRC}/schema/frame_source.schema.json"
}

param_value() {
  python3 -c '
import json, sys, yaml
p = yaml.safe_load(open(sys.argv[1]))["/**"]["ros__parameters"]
if sys.argv[2] not in p:
    sys.exit("no ros__parameters.%s in %s" % (sys.argv[2], sys.argv[1]))
print(json.dumps(p[sys.argv[2]]))
' "${CONFIG}" "$1"
}

variant() {
  VARIANT="${BATS_TEST_TMPDIR}/variant.param.yaml"
  python3 -c '
import sys, yaml
doc = yaml.safe_load(open(sys.argv[1]))
p = doc["/**"]["ros__parameters"]
exec(sys.argv[3])
yaml.safe_dump(doc, open(sys.argv[2], "w"))
' "${CONFIG}" "${VARIANT}" "$1"
}

schema_declares() {
  python3 -c '
import json, sys
props = json.load(open(sys.argv[1]))["definitions"]["frame_source"]["properties"]
if sys.argv[2] not in props:
    sys.exit("schema declares no property %s (has: %s)" % (sys.argv[2], sorted(props)))
' "${SCHEMA}" "$1"
}

rejected() {
  schema_declares "$1"
  variant "$2"
  run "${PS}" "${VARIANT}" "${SCHEMA}"
  echo "exit=${status}"
  echo "${output}"
  [ "${status}" -eq 1 ]
  grep -q "$1" <<<"${output}"
}

accepted() {
  variant "$1"
  run "${PS}" "${VARIANT}" "${SCHEMA}"
  echo "exit=${status}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}

@test "param file sets tolerance_ns to an integer >= 0" {
  run param_value tolerance_ns
  echo "${output}"
  [ "${status}" -eq 0 ]
  [[ "${output}" =~ ^[0-9]+$ ]]
}

@test "param file sets buffer_size to an integer >= 1" {
  run param_value buffer_size
  echo "${output}"
  [ "${status}" -eq 0 ]
  [[ "${output}" =~ ^[1-9][0-9]*$ ]]
}

@test "repo param file passes its schema" {
  run "${PS}" "${CONFIG}" "${SCHEMA}"
  echo "exit=${status}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}

@test "schema rejects a param file without tolerance_ns" {
  rejected tolerance_ns 'p.pop("tolerance_ns", None)'
}

@test "schema rejects a negative tolerance_ns" {
  rejected tolerance_ns 'p["tolerance_ns"] = -1'
}

@test "schema rejects a non-integer tolerance_ns (float, string, bool)" {
  rejected tolerance_ns 'p["tolerance_ns"] = 1.5'
  rejected tolerance_ns 'p["tolerance_ns"] = "10000000"'
  rejected tolerance_ns 'p["tolerance_ns"] = True'
}

@test "schema accepts tolerance_ns 0" {
  accepted 'p["tolerance_ns"] = 0'
}

@test "schema rejects a param file without buffer_size" {
  rejected buffer_size 'p.pop("buffer_size", None)'
}

@test "schema rejects buffer_size 0 and a negative buffer_size" {
  rejected buffer_size 'p["buffer_size"] = 0'
  rejected buffer_size 'p["buffer_size"] = -1'
}

@test "schema rejects a non-integer buffer_size (float, string, bool)" {
  rejected buffer_size 'p["buffer_size"] = 2.5'
  rejected buffer_size 'p["buffer_size"] = "10"'
  rejected buffer_size 'p["buffer_size"] = True'
}

@test "schema accepts buffer_size 1" {
  accepted 'p["buffer_size"] = 1'
}

@test "param file sets max_age_ns to 0 (age check off)" {
  run param_value max_age_ns
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ "${output}" = "0" ]
}

@test "schema rejects a param file without max_age_ns" {
  rejected max_age_ns 'p.pop("max_age_ns", None)'
}

@test "schema rejects a negative max_age_ns" {
  rejected max_age_ns 'p["max_age_ns"] = -1'
}

@test "schema rejects a non-integer max_age_ns (float, string, bool)" {
  rejected max_age_ns 'p["max_age_ns"] = 1.5'
  rejected max_age_ns 'p["max_age_ns"] = "0"'
  rejected max_age_ns 'p["max_age_ns"] = True'
}

@test "schema accepts max_age_ns 0 and a positive max_age_ns" {
  accepted 'p["max_age_ns"] = 0'
  accepted 'p["max_age_ns"] = 500000000'
}

@test "param file has no template example parameter processing.*" {
  run param_value processing
  echo "${output}"
  [ "${status}" -ne 0 ]
}

@test "schema rejects the template example parameter processing.prefix" {
  run schema_declares processing
  echo "${output}"
  [ "${status}" -ne 0 ]
  variant 'p["processing"] = {"prefix": "processed: "}'
  run "${PS}" "${VARIANT}" "${SCHEMA}"
  echo "exit=${status}"
  echo "${output}"
  [ "${status}" -eq 1 ]
  grep -q processing <<<"${output}"
}

@test "param file topics.* and qos.* have exactly the frame_source ports (no data port)" {
  run python3 -c '
import json, sys, yaml
p = yaml.safe_load(open(sys.argv[1]))["/**"]["ros__parameters"]
want = {"input": ["camera_info", "color", "depth"], "output": ["frame"]}
for group in ("topics", "qos"):
    got = {d: sorted(p.get(group, {}).get(d, {})) for d in ("input", "output")}
    print(group, json.dumps(got, sort_keys=True))
    if got != want:
        sys.exit("%s ports %s, want %s" % (group, got, want))
' "${CONFIG}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}

@test "schema rejects the template example port data in topics and qos" {
  variant 'p["topics"]["input"]["data"] = "~/input/data"'
  run "${PS}" "${VARIANT}" "${SCHEMA}"
  echo "exit=${status}"; echo "${output}"
  [ "${status}" -eq 1 ]
  grep -q data <<<"${output}"
  variant 'p["qos"]["output"]["data"] = dict(p["qos"]["output"]["frame"])'
  run "${PS}" "${VARIANT}" "${SCHEMA}"
  echo "exit=${status}"; echo "${output}"
  [ "${status}" -eq 1 ]
  grep -q data <<<"${output}"
}

@test "param_no_default lint: ros/ and core/ declare no parameter default" {
  run sh "${RS_SRC}/script/lint/param_no_default.sh" "${RS_SRC}/ros" "${RS_SRC}/core"
  echo "exit=${status}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}

@test "param file sets inputs.depth.enabled and inputs.camera_info.enabled to true" {
  run python3 -c '
import json, sys, yaml
p = yaml.safe_load(open(sys.argv[1]))["/**"]["ros__parameters"]
got = {k: v.get("enabled") if isinstance(v, dict) else v for k, v in p.get("inputs", {}).items()}
print(json.dumps(got, sort_keys=True))
if got != {"depth": True, "camera_info": True}:
    sys.exit("inputs %s, want depth and camera_info enabled: true" % got)
' "${CONFIG}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}

@test "schema rejects a param file without inputs.depth.enabled or inputs.camera_info.enabled" {
  rejected inputs 'p["inputs"]["depth"].pop("enabled")'
  rejected inputs 'p["inputs"]["camera_info"].pop("enabled")'
  rejected inputs 'p["inputs"].pop("depth")'
  rejected inputs 'p["inputs"].pop("camera_info")'
  rejected inputs 'p.pop("inputs")'
}

@test "schema rejects a non-boolean inputs.<port>.enabled (int, string)" {
  rejected inputs 'p["inputs"]["depth"]["enabled"] = 1'
  rejected inputs 'p["inputs"]["depth"]["enabled"] = "false"'
  rejected inputs 'p["inputs"]["camera_info"]["enabled"] = 0'
  rejected inputs 'p["inputs"]["camera_info"]["enabled"] = "true"'
}

@test "schema accepts inputs.depth.enabled and inputs.camera_info.enabled false" {
  accepted 'p["inputs"]["depth"]["enabled"] = False; p["inputs"]["camera_info"]["enabled"] = False'
  accepted 'p["inputs"]["depth"]["enabled"] = False'
  accepted 'p["inputs"]["camera_info"]["enabled"] = False'
}

@test "schema rejects inputs.color (color is always on) and unknown keys under inputs.<port>" {
  rejected inputs 'p["inputs"]["color"] = {"enabled": True}'
  rejected inputs 'p["inputs"]["depth"]["topic"] = "~/input/depth"'
}
