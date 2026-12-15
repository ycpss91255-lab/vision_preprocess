#!/usr/bin/env bats

setup() {
  export FAKE_DIR="${BATS_TEST_TMPDIR}"
  cp -R "${BATS_TEST_DIRNAME}/.." "${FAKE_DIR}/bats"
  cat >"${FAKE_DIR}/ros2" <<'SH'
#!/usr/bin/env bash
[[ "$1" == param ]] || exit 2
echo "$2" >>"${FAKE_DIR}/calls"
n="$(grep -cx "$2" "${FAKE_DIR}/calls")"
case "$2" in
  list)
    if [[ "${SCENARIO}" == missing ]]; then
      printf '%s\n' tolerance_ns buffer_size
      exit 0
    fi
    if [[ "${SCENARIO}" == list ]]; then
      case "${n}" in
        1) echo "Node not found" >&2; exit 1 ;;
        2) exit 0 ;;
        3) echo tolerance_ns; exit 0 ;;
      esac
    fi
    printf '%s\n' tolerance_ns buffer_size max_age_ns
    ;;
  get)
    if [[ "${SCENARIO}" == get && "${n}" == 1 ]]; then exit 0; fi
    echo "Integer value is: 10"
    ;;
  *) exit 2 ;;
esac
SH
  chmod +x "${FAKE_DIR}/ros2"
}

probe() {
  local suite="${FAKE_DIR}/bats/$1" filter="$2" scenario="$3"
  cat >>"${suite}" <<'SH'

setup_file() { :; }
teardown() { :; }
setup() {
  if [[ -f "${BATS_TEST_DIRNAME}/node_helper.bash" ]]; then
    load test_helper
    load node_helper
  elif [[ -f "${BATS_TEST_DIRNAME}/image_helper.bash" ]]; then
    load image_helper
  fi
  export PATH="${FAKE_DIR}:${PATH}"
  repo_params() { echo /config/frame_source.param.yaml; }
  start_run() { :; }
  wait_for_endpoints() { :; }
  start_default() { :; }
  wait_ready() { :; }
  require_built() { :; }
  docker() { :; }
  assert_isolated_network() { :; }
  rt_exec() { bash -c "$2"; }
}
SH
  run timeout --kill-after=5 60 env SCENARIO="${scenario}" bats --tap --filter "${filter}" "${suite}" 3>&-
  echo "exit=${status}"
  echo "${output}"
  cat "${FAKE_DIR}/calls"
}

assert_list_recovered() {
  [ "${status}" -eq 0 ]
  [ "$(grep -cx list "${FAKE_DIR}/calls")" -ge 4 ]
}

@test "example node retries failed, empty and partial parameter lists" {
  probe unit/06_example_node.bats 'no template example parameter' list
  assert_list_recovered
}

@test "runtime smoke retries failed, empty and partial parameter lists" {
  probe runtime/smoke.bats 'the ready node lists' list
  assert_list_recovered
}

@test "runtime image retries failed, empty and partial parameter lists" {
  probe image/runtime.bats 'lists its params' list
  assert_list_recovered
}

@test "runtime image retries an empty parameter value" {
  probe image/runtime.bats 'lists its params' get
  [ "${status}" -eq 0 ]
  [ "$(grep -cx get "${FAKE_DIR}/calls")" -ge 2 ]
}

@test "runtime smoke retries a missing max_age_ns and fails within the total limit" {
  probe runtime/smoke.bats 'the ready node lists' missing
  [ "${status}" -eq 1 ]
  [ "$(grep -cx list "${FAKE_DIR}/calls")" -gt 1 ]
}
