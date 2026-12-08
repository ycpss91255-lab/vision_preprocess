#!/usr/bin/env bats
# vision_preprocess#1 (R1): frame_source parameters.
#
# Interface under test (ros_layer_plan.md, set by the repo lead):
#   config/frame_source.param.yaml, "/**" -> "ros__parameters":
#     tolerance_ns  integer >= 0  max stamp spread of color/depth/camera_info
#     buffer_size   integer >= 1  messages kept per input
#   Defaults live only in the param file (no default in code, D46/D50) and
#   schema/frame_source.schema.json validates it. The template example's
#   parameters (processing.*) and its port `data` do not belong to this
#   module: topics.* / qos.* have exactly the ports input.color,
#   input.depth, input.camera_info and output.frame.
#
# Each schema case writes a modified copy of the repo param file to
# BATS_TEST_TMPDIR and validates it with script/lint/param_schema.sh.

setup() {
  load test_helper
  PS="${RS_SRC}/script/lint/param_schema.sh"
  CONFIG="${RS_SRC}/config/frame_source.param.yaml"
  SCHEMA="${RS_SRC}/schema/frame_source.schema.json"
}

# param_value <key>: the value of ros__parameters.<key> in the repo param
# file as JSON (exit 1 if absent).
param_value() {
  python3 -c '
import json, sys, yaml
p = yaml.safe_load(open(sys.argv[1]))["/**"]["ros__parameters"]
if sys.argv[2] not in p:
    sys.exit("no ros__parameters.%s in %s" % (sys.argv[2], sys.argv[1]))
print(json.dumps(p[sys.argv[2]]))
' "${CONFIG}" "$1"
}

# variant <python statement on p (= ros__parameters)>: writes the repo param
# file changed by the statement to ${VARIANT}.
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

# schema_declares <field>: the node's schema has a property <field> (so a
# rejection below is about its value, not "additional property").
schema_declares() {
  python3 -c '
import json, sys
props = json.load(open(sys.argv[1]))["definitions"]["frame_source"]["properties"]
if sys.argv[2] not in props:
    sys.exit("schema declares no property %s (has: %s)" % (sys.argv[2], sorted(props)))
' "${SCHEMA}" "$1"
}

# rejected <field> <python statement>: the schema declares <field>, and
# rejects the variant (exit 1) naming the field.
rejected() {
  schema_declares "$1"
  variant "$2"
  run "${PS}" "${VARIANT}" "${SCHEMA}"
  echo "exit=${status}"
  echo "${output}"
  [ "${status}" -eq 1 ]
  grep -q "$1" <<<"${output}"
}

# accepted <python statement>: the schema accepts the variant (exit 0).
accepted() {
  variant "$1"
  run "${PS}" "${VARIANT}" "${SCHEMA}"
  echo "exit=${status}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}

# --- param file ----------------------------------------------------------------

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

# --- schema: tolerance_ns ------------------------------------------------------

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

# --- schema: buffer_size -------------------------------------------------------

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

# --- template example removed --------------------------------------------------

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

# --- no default in code --------------------------------------------------------

@test "param_no_default lint: ros/ and core/ declare no parameter default" {
  run sh "${RS_SRC}/script/lint/param_no_default.sh" "${RS_SRC}/ros" "${RS_SRC}/core"
  echo "exit=${status}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}
