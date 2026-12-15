setup() {
  bats_require_minimum_version 1.5.0
  load image_helper
}

@test "e2e: synthetic examples total less than 100 KB" {
  local bytes
  [ -d "${MOD_SRC}/example" ]
  bytes="$(find "${MOD_SRC}/example" -type f -exec wc -c '{}' \; | awk '{sum += $1} END {print sum+0}')"
  echo "example bytes=${bytes}"
  [ "${bytes}" -gt 0 ]
  [ "${bytes}" -lt 100000 ]
}

@test "e2e: root just e2e checks all four scenarios in the local isolated runtime" {
  just -f "${MOD_SRC}/justfile" --show e2e
  local root docker_bin
  root="$(cd "${MOD_SRC}/../.." && pwd)"
  docker_bin="$(command -v docker)"
  export DOCKER_LOG="${BATS_TEST_TMPDIR}/docker.log"
  printf '%s\n' '#!/bin/sh' 'echo "$*" >>"$DOCKER_LOG"' "exec \"${docker_bin}\" \"\$@\"" >"${BATS_TEST_TMPDIR}/docker"
  chmod +x "${BATS_TEST_TMPDIR}/docker"
  PATH="${BATS_TEST_TMPDIR}:${PATH}" run just -f "${root}/justfile" e2e
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ "${lines[-1]}" = "E2E PASS" ]
  local tag
  tag="$(awk '$1 == "build" && /--target[= ]runtime / {for (i=2;i<NF;i++) if ($i=="-t" || $i=="--tag") print $(i+1)}' "${DOCKER_LOG}" | head -1)"
  [ -n "${tag}" ]
  echo "tag=${tag} RUNTIME_IMAGE=${RUNTIME_IMAGE}"
  [ "${tag}" = "${RUNTIME_IMAGE}" ]
  awk -v tag="${tag}" '
    $1 == "run" || $1 == "create" {
      if ($0 !~ / --network[= ]none / || $0 !~ / --ipc[= ]private /) exit 1
      for (i=2;i<=NF;i++) {
        if ($i == tag) found=1
        if ($i ~ /^ROS_DOMAIN_ID=[0-9]+$/ && substr($i,15)+0 > 232) exit 1
      }
    }
    END {if (!found) exit 1}
  ' "${DOCKER_LOG}"
  assert_comparison once.request_id '[^ ]+'
  assert_comparison once.status 'STARTED.*DONE'
  assert_comparison no_input.status FAILED
  assert_comparison no_input.detail 'color.*depth.*camera_info'
  assert_comparison rgb_only.depth empty
  assert_comparison rgb_only.camera_info empty
  assert_comparison continuous.frames '[2-9]|[1-9][0-9]+'
  assert_comparison continuous.stop_status DONE
  assert_comparison continuous.frames_after_stop 0
}

assert_comparison() {
  grep -Ex "${1//./\\.} actual=($2) expected=\\1 tolerance=0" <<<"${output}"
}

@test "e2e: a wrong expected request_id reports the mismatch and ends with E2E FAIL" {
  local root="${BATS_TEST_TMPDIR}/repo"
  local copy="${root}/modules/frame_source"
  mkdir -p "${root}/modules"
  cp "${MOD_SRC}/../../justfile" "${root}/justfile"
  cp -R "${MOD_SRC}" "${copy}"
  jq -e '.once.request_id | strings | length > 0' "${copy}/example/expected.json"
  jq '.once.request_id = "wrong-id"' "${MOD_SRC}/example/expected.json" >"${copy}/example/expected.json"
  run just -f "${root}/justfile" e2e
  echo "${output}"
  [ "${status}" -ne 0 ]
  grep -Ex 'once\.request_id actual=[^ ]+ expected=wrong-id tolerance=0' <<<"${output}"
  [ "${lines[-1]}" = "E2E FAIL" ]
}
