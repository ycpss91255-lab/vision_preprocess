#!/usr/bin/env bats
setup() {
  load test_helper
  PS="${RS_SRC}/script/lint/param_schema.sh"
  PF="${RS_FIXTURES}/param_schema"
  SCHEMA="${PF}/demo_node.schema.json"
}

check() {
  run "${PS}" "${PF}/$1" "${2:-${SCHEMA}}"
  echo "exit=${status}"
  echo "${output}"
}

@test "param_schema.sh exists and is executable" {
  [ -f "${PS}" ] || { echo "missing ${PS}"; false; }
  [ -x "${PS}" ] || { echo "not executable: ${PS}"; false; }
}

@test "valid param file passes (exit 0)" {
  check valid.param.yaml
  [ "${status}" -eq 0 ]
}

@test "wrong type fails (exit 1) and names the field" {
  check type_error.param.yaml
  [ "${status}" -eq 1 ]
  grep -q 'score_threshold' <<<"${output}"
}

@test "missing required parameter fails (exit 1) and names the field" {
  check missing_required.param.yaml
  [ "${status}" -eq 1 ]
  grep -q 'max_detections' <<<"${output}"
}

@test "value below minimum fails (exit 1) and names the field" {
  check below_minimum.param.yaml
  [ "${status}" -eq 1 ]
  grep -q 'score_threshold' <<<"${output}"
}

@test "value above maximum fails (exit 1) and names the field" {
  check above_maximum.param.yaml
  [ "${status}" -eq 1 ]
  grep -q 'max_detections' <<<"${output}"
}

@test "extra top-level key besides /** fails (exit 1) and names the key" {
  check extra_top_key.param.yaml
  [ "${status}" -eq 1 ]
  grep -q 'demo_node' <<<"${output}"
}

@test "valid fields are not reported as violations" {
  check below_minimum.param.yaml
  [ "${status}" -eq 1 ]
  ! grep -q 'max_detections' <<<"${output}"
  ! grep -q 'frame' <<<"${output}"
}

@test "unparsable YAML exits 2" {
  check broken.param.yaml
  [ "${status}" -eq 2 ]
}

@test "unparsable JSON schema exits 2" {
  check valid.param.yaml "${PF}/broken.schema.json"
  [ "${status}" -eq 2 ]
}

@test "missing param file exits 2" {
  check does_not_exist.param.yaml
  [ "${status}" -eq 2 ]
}

@test "missing schema file exits 2" {
  check valid.param.yaml "${PF}/does_not_exist.schema.json"
  [ "${status}" -eq 2 ]
}

@test "finite: .nan in a finite-marked field fails (exit 1) and names the field" {
  check finite_nan.param.yaml "${PF}/finite_node.schema.json"
  [ "${status}" -eq 1 ]
  grep -q 'max_range' <<<"${output}"
}

@test "finite: .inf in a finite-marked field fails (exit 1) and names the field" {
  check finite_inf.param.yaml "${PF}/finite_node.schema.json"
  [ "${status}" -eq 1 ]
  grep -q 'max_range' <<<"${output}"
}

@test "finite: -.inf in a finite-marked field fails (exit 1) and names the field" {
  check finite_neg_inf.param.yaml "${PF}/finite_node.schema.json"
  [ "${status}" -eq 1 ]
  grep -q 'max_range' <<<"${output}"
}

@test "finite: a finite value in a finite-marked field passes (exit 0)" {
  check finite_ok.param.yaml "${PF}/finite_node.schema.json"
  [ "${status}" -eq 0 ]
}

@test "finite: .inf in an unmarked number field still passes (exit 0)" {
  check unmarked_inf.param.yaml "${PF}/finite_node.schema.json"
  [ "${status}" -eq 0 ]
}

@test "finite: unmarked fields are not reported when a marked field fails" {
  check finite_nan.param.yaml "${PF}/finite_node.schema.json"
  [ "${status}" -eq 1 ]
  ! grep -q 'timeout_sec' <<<"${output}"
}

@test "--repo: every param file matches its schema (exit 0)" {
  run "${PS}" --repo "${PF}/repo_ok"
  echo "exit=${status}"; echo "${output}"
  [ "${status}" -eq 0 ]
}

@test "--repo: a param file with no schema fails (exit 1) and names it" {
  run "${PS}" --repo "${PF}/repo_missing_schema"
  echo "exit=${status}"; echo "${output}"
  [ "${status}" -eq 1 ]
  grep -q 'orphan_node' <<<"${output}"
}

@test "--repo: one invalid param file fails (exit 1), names file and field" {
  run "${PS}" --repo "${PF}/repo_invalid"
  echo "exit=${status}"; echo "${output}"
  [ "${status}" -eq 1 ]
  grep -q 'bad_node' <<<"${output}"
  grep -q 'score_threshold' <<<"${output}"
}

@test "--repo: nonexistent dir exits 2" {
  run "${PS}" --repo "${PF}/does_not_exist"
  echo "exit=${status}"; echo "${output}"
  [ "${status}" -eq 2 ]
}

@test "--repo: .inf in a finite-marked field fails (exit 1), names file and field" {
  run "${PS}" --repo "${PF}/repo_nonfinite"
  echo "exit=${status}"; echo "${output}"
  [ "${status}" -eq 1 ]
  grep -q 'finite_node' <<<"${output}"
  grep -q 'max_range' <<<"${output}"
}

@test "finite: a huge integer in a finite-marked integer field passes without a traceback" {
  check finite_big_int.param.yaml "${PF}/finite_int_node.schema.json"
  [ "${status}" -eq 0 ]
  ! grep -q 'Traceback' <<<"${output}"
}
