#!/usr/bin/env bats

setup_file() {
  load image_helper
  build_once runtime-test "${RUNTIME_TEST_IMAGE}"
  BROKEN_CTX="${BATS_FILE_TMPDIR}/broken_ctx"
  rm -rf "${BROKEN_CTX}"
  cp -a "${MOD_SRC}/." "${BROKEN_CTX}/"
  rm -f "${BROKEN_CTX}"/test/bats/runtime/*.bats
  mkdir -p "${BROKEN_CTX}/test/bats/runtime"
  printf '%s\n' '#!/usr/bin/env bats' '@test "forced smoke failure marker" {' '  false' '}' \
    >"${BROKEN_CTX}/test/bats/runtime/00_broken.bats"
  build_once runtime-test "${RUNTIME_TEST_IMAGE}-broken" "${BROKEN_CTX}"
}

setup() {
  load image_helper
}

@test "runtime-test: the stage builds with the shipped smoke suite" {
  require_built "${RUNTIME_TEST_IMAGE}"
}

@test "runtime-test: the shipped smoke suite exists" {
  local n
  n="$(find "${MOD_SRC}/test/bats/runtime" -name '*.bats' 2>/dev/null | wc -l)"
  echo "smoke suites: ${n}"
  [ "${n}" -ge 1 ]
}

@test "runtime-test: a failing smoke suite fails the build" {
  require_built "${RUNTIME_TEST_IMAGE}"
  local key
  key="$(build_key "${RUNTIME_TEST_IMAGE}-broken")"
  echo "broken build status: $(cat "${key}.status")"
  [ "$(cat "${key}.status")" != "0" ]
  grep -q 'forced smoke failure marker' "${key}.log" || { tail -n 40 "${key}.log"; false; }
}
