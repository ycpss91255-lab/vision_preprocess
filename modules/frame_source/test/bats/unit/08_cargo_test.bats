#!/usr/bin/env bats
setup_file() {
  load test_helper
  local src rc=0
  src="$(rs_stage_src)"
  cargo test --workspace --locked --manifest-path "${src}/Cargo.toml" \
    >"${RS_WS}/cargo_test.log" 2>&1 || rc=$?
  echo "${rc}" >"${RS_WS}/cargo_test.status"
}

setup() {
  load test_helper
  LOG="${RS_WS}/cargo_test.log"
}

@test "cargo test --workspace --locked passes (offline)" {
  local rc
  rc="$(cat "${RS_WS}/cargo_test.status")"
  echo "exit=${rc}"
  [ "${rc}" -eq 0 ] || { tail -n 80 "${LOG}"; false; }
}

@test "cargo test ran frame_source_ros library unit tests (more than 0 passed)" {
  local passed
  passed="$(awk '
    /^ *Running / { cur = ($0 ~ /unittests src\/lib\.rs/ && $0 ~ /\/frame_source_ros-[0-9a-f]+\)/) }
    cur && /^test result:/ {
      for (i = 1; i <= NF; i++) if ($(i + 1) == "passed;") { print $i; exit }
    }
  ' "${LOG}")"
  echo "frame_source_ros lib tests passed: [${passed}]"
  [ -n "${passed}" ] || { echo "no frame_source_ros lib test result in the log:"; grep -E '^ *Running |^test result:' "${LOG}"; false; }
  [ "${passed}" -gt 0 ]
}
