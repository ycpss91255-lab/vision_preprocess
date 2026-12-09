#!/usr/bin/env bats
# vision_preprocess#1 (R5): parameters of the scheduler integration package
# (pipeline_scheduler v0.1.1 doc/contract.md 5.1), in the param file and the
# schema. StepNode reads four mandatory parameters (no default in code, D50):
#   scheduler.step            string, the node's step name (non-empty)
#   scheduler.node            string, the scheduler's absolute node name
#   scheduler.wiring.enabled  bool, whether wiring layer 4 applies
#   scheduler.input_buffer    integer > 0, request_ids kept per paired port
# The repo param file gives each a value (a deployment param file overrides
# step / node); the schema requires them and restricts their types.
#
# Each schema case writes a modified copy of the repo param file to
# BATS_TEST_TMPDIR and validates it with script/lint/param_schema.sh.

setup() {
  load test_helper
  PS="${RS_SRC}/script/lint/param_schema.sh"
  CONFIG="${RS_SRC}/config/frame_source.param.yaml"
  SCHEMA="${RS_SRC}/schema/frame_source.schema.json"
}

# param_value <dotted.name>: the value under ros__parameters in the repo
# param file as JSON (exit 1 if absent).
param_value() {
  python3 -c '
import json, sys, yaml
v = yaml.safe_load(open(sys.argv[1]))["/**"]["ros__parameters"]
for k in sys.argv[2].split("."):
    if not isinstance(v, dict) or k not in v:
        sys.exit("no ros__parameters.%s in %s" % (sys.argv[2], sys.argv[1]))
    v = v[k]
print(json.dumps(v))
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

# rejected <word> <python statement>: the schema rejects the variant (exit
# 1) and the output names <word>.
rejected() {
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

@test "param file sets scheduler.step to a non-empty string" {
  run param_value scheduler.step
  echo "${output}"
  [ "${status}" -eq 0 ]
  [[ "${output}" =~ ^\"[^\"]+\"$ ]]
}

@test "param file sets scheduler.node to an absolute node name" {
  run param_value scheduler.node
  echo "${output}"
  [ "${status}" -eq 0 ]
  [[ "${output}" =~ ^\"/[^\"]+\"$ ]]
  [[ "${output}" != *'//'* && "${output}" != *'/"' ]]
}

@test "param file sets scheduler.wiring.enabled to a bool" {
  run param_value scheduler.wiring.enabled
  echo "${output}"
  [ "${status}" -eq 0 ]
  [[ "${output}" == true || "${output}" == false ]]
}

@test "param file sets scheduler.input_buffer to an integer >= 1" {
  run param_value scheduler.input_buffer
  echo "${output}"
  [ "${status}" -eq 0 ]
  [[ "${output}" =~ ^[1-9][0-9]*$ ]]
}

@test "repo param file with scheduler.* passes its schema" {
  param_value scheduler
  run "${PS}" "${CONFIG}" "${SCHEMA}"
  echo "exit=${status}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}

# --- schema: required ----------------------------------------------------------

@test "schema rejects a param file without scheduler.step" {
  param_value scheduler.step
  rejected step 'p["scheduler"].pop("step")'
}

@test "schema rejects a param file without scheduler.node" {
  param_value scheduler.node
  rejected node 'p["scheduler"].pop("node")'
}

@test "schema rejects a param file without scheduler.wiring.enabled" {
  param_value scheduler.wiring.enabled
  rejected enabled 'p["scheduler"]["wiring"].pop("enabled")'
}

@test "schema rejects a param file without scheduler.input_buffer" {
  param_value scheduler.input_buffer
  rejected input_buffer 'p["scheduler"].pop("input_buffer")'
}

@test "schema rejects a param file without scheduler" {
  param_value scheduler
  rejected scheduler 'p.pop("scheduler")'
}

# --- schema: types and ranges ----------------------------------------------------

@test "schema rejects an empty or non-string scheduler.step" {
  param_value scheduler.step
  rejected step 'p["scheduler"]["step"] = ""'
  rejected step 'p["scheduler"]["step"] = 3'
}

@test "schema rejects a relative or non-string scheduler.node" {
  param_value scheduler.node
  rejected node 'p["scheduler"]["node"] = "pipeline_scheduler"'
  rejected node 'p["scheduler"]["node"] = ""'
  rejected node 'p["scheduler"]["node"] = 3'
}

@test "schema rejects a non-bool scheduler.wiring.enabled" {
  param_value scheduler.wiring.enabled
  rejected enabled 'p["scheduler"]["wiring"]["enabled"] = "true"'
  rejected enabled 'p["scheduler"]["wiring"]["enabled"] = 1'
}

@test "schema rejects scheduler.input_buffer 0, negative or non-integer" {
  param_value scheduler.input_buffer
  rejected input_buffer 'p["scheduler"]["input_buffer"] = 0'
  rejected input_buffer 'p["scheduler"]["input_buffer"] = -1'
  rejected input_buffer 'p["scheduler"]["input_buffer"] = 1.5'
  rejected input_buffer 'p["scheduler"]["input_buffer"] = "8"'
}

@test "schema rejects an unknown key under scheduler" {
  param_value scheduler
  rejected extra 'p["scheduler"]["extra"] = 1'
}

@test "schema accepts another step, scheduler node, wiring off and input_buffer 1" {
  param_value scheduler
  accepted 'p["scheduler"].update(step="frame_b", node="/vision/pipeline_scheduler", input_buffer=1); p["scheduler"]["wiring"]["enabled"] = False'
}
