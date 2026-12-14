#!/usr/bin/env bats
setup() {
  load test_helper
  IMG_DIR="${RS_SRC}/test/bats/image"
}

network_of() {
  grep -oE -- "--net(work)?[= ]+[\"']?[^ \"']+" <<<"$1" | head -n 1 | sed -E "s/^--net(work)?[= ]+[\"']?//"
}

assert_isolated() {
  local line="$1" net
  net="$(network_of "${line}")"
  [ -n "${net}" ] || { echo "docker run without --network: ${line}"; return 1; }
  case "${net}" in
    host | bridge | default | container:*)
      echo "docker run on shared network ${net}: ${line}"
      return 1
      ;;
  esac
}

assert_recipe_isolated() {
  local recipe="$1" out line n=0 bad=0
  out="$(dry_run_closure "" "${recipe}")" || { echo "${out}"; return 1; }
  while IFS= read -r line; do
    n=$((n + 1))
    assert_isolated "${line}" || bad=1
  done < <(grep -E 'docker (container )?(run|create)( |$)' <<<"${out}")
  echo "recipe ${recipe}: ${n} docker run line(s)"
  [ "${n}" -ge 1 ]
  [ "${bad}" -eq 0 ]
}

networks_removed_in_teardown() {
  local dir="$1" created fns body f
  created="$(grep -lE 'docker network create' "${dir}"/*.bats "${dir}"/*.bash || true)"
  [ -n "${created}" ] || return 0
  fns="$(cat "${dir}"/*.bats "${dir}"/*.bash | awk '/^[A-Za-z_][A-Za-z0-9_]*\(\)/{n=$1; sub(/\(\).*/, "", n)} /docker network rm/{print n} /^}/{n=""}' | sort -u)"
  body="$(cat "${dir}"/*.bats "${dir}"/*.bash | awk '/^(teardown|teardown_file)\(\)/{t=1} t{print} /^}/{t=0}')"
  grep -q 'docker network rm' <<<"${body}" && return 0
  for f in ${fns}; do
    grep -qw "${f}" <<<"${body}" && return 0
  done
  echo "networks created in: ${created}; not removed from teardown/teardown_file"
  return 1
}

@test "network: every docker run reached by module just test uses --network none or a dedicated network" {
  assert_recipe_isolated test
}

@test "network: every docker run in module just lint uses --network none or a dedicated network" {
  assert_recipe_isolated lint
}

@test "network: every docker run in module just test-readme uses --network none or a dedicated network" {
  assert_recipe_isolated test-readme
}

fake_docker() {
  local bin="${BATS_TEST_TMPDIR}/fakebin"
  mkdir -p "${bin}"
  cat >"${bin}/docker" <<'SH'
#!/usr/bin/env bash
echo "$*" >>"${FAKE_DOCKER_LOG}"
[[ "$1" == run ]] && exit "${FAKE_DOCKER_RUN_RC:-0}"
exit 0
SH
  chmod +x "${bin}/docker"
  echo "${bin}"
}

run_test_image() {
  local bin
  bin="$(fake_docker)"
  export FAKE_DOCKER_LOG="${BATS_TEST_TMPDIR}/docker_$1.log" FAKE_DOCKER_RUN_RC="$2"
  : >"${FAKE_DOCKER_LOG}"
  (cd "${RS_SRC}" && PATH="${bin}:${PATH}" just -f "${RS_SRC}/justfile" test-image)
}

created_network() {
  grep -E '^network create' "$1" | awk '{print $NF}'
}

assert_dedicated_bridge_lifecycle() {
  local log="$1" net create_n run_n rm_n
  cat "${log}"
  net="$(created_network "${log}")"
  [ -n "${net}" ] || { echo "no docker network create"; return 1; }
  [ "$(grep -cE '^network create' "${log}")" -eq 1 ]
  case "${net}" in
    none | host | bridge | default) echo "not a dedicated network: ${net}"; return 1 ;;
  esac
  if grep -E '^network create' "${log}" | grep -qE -- '(--driver|-d)[= ]+'; then
    grep -E '^network create' "${log}" | grep -qE -- '(--driver|-d)[= ]+bridge( |$)' || { echo "not a bridge network"; return 1; }
  fi
  create_n="$(grep -nE '^network create' "${log}" | cut -d: -f1)"
  run_n="$(grep -nE "^run .*--network[= ]${net}( |$)" "${log}" | head -n 1 | cut -d: -f1)"
  rm_n="$(grep -nE "^network rm( .*)? ${net}( |$)" "${log}" | tail -n 1 | cut -d: -f1)"
  [ -n "${run_n}" ] || { echo "suite container not run on ${net}"; return 1; }
  [ -n "${rm_n}" ] || { echo "network ${net} not removed"; return 1; }
  [ "${create_n}" -lt "${run_n}" ]
  [ "${run_n}" -lt "${rm_n}" ]
}

@test "network: the image suite container runs on a dedicated network, not none" {
  local out net
  out="$(dry_run_closure "" test-image)"
  echo "${out}"
  net="$(network_of "$(grep -E 'docker (container )?run( |$)' <<<"${out}" | head -n 1)")"
  [ -n "${net}" ]
  [ "${net}" != none ]
  assert_recipe_isolated test-image
}

@test "network: test-image creates a dedicated bridge network, runs the suite on it and removes it after a passing suite" {
  run run_test_image pass 0
  echo "${output}"
  [ "${status}" -eq 0 ]
  assert_dedicated_bridge_lifecycle "${BATS_TEST_TMPDIR}/docker_pass.log"
}

@test "network: test-image removes its dedicated network after a failing suite and still fails" {
  run run_test_image fail 1
  echo "${output}"
  [ "${status}" -ne 0 ]
  assert_dedicated_bridge_lifecycle "${BATS_TEST_TMPDIR}/docker_fail.log"
}

@test "network: each test-image run creates a network with a different name" {
  local a b
  run_test_image one 0
  a="$(created_network "${BATS_TEST_TMPDIR}/docker_one.log")"
  run_test_image two 0
  b="$(created_network "${BATS_TEST_TMPDIR}/docker_two.log")"
  echo "first=${a} second=${b}"
  [ -n "${a}" ]
  [ "${a}" != "${b}" ]
}

@test "network: the image suite starts runtime containers only with --network none" {
  local line n=0 bad=0
  while IFS= read -r line; do
    n=$((n + 1))
    [ "$(network_of "${line}")" = none ] || { echo "runtime container not on --network none: ${line}"; bad=1; }
  done < <(grep -hE 'docker (container )?(run|create)( |$)' "${IMG_DIR}"/*.bats "${IMG_DIR}"/*.bash)
  echo "image suite: ${n} docker run/create line(s)"
  [ "${n}" -ge 1 ]
  [ "${bad}" -eq 0 ]
}

@test "network: a network the image suite creates is removed in a teardown" {
  networks_removed_in_teardown "${IMG_DIR}"
}

@test "network: the teardown check rejects a network removed only in a test body after a helper that teardown calls" {
  local d="${BATS_TEST_TMPDIR}/img"
  mkdir -p "${d}"
  cat >"${d}/helper.bash" <<'SH'
log_done() {
  echo done
}
SH
  cat >"${d}/suite.bats" <<'SH'
teardown() {
  log_done
}

@test "x" {
  docker network create n
  docker network rm n
}
SH
  run networks_removed_in_teardown "${d}"
  echo "${output}"
  [ "${status}" -ne 0 ]
}

@test "network: the teardown check accepts a network removed by a helper that teardown calls" {
  local d="${BATS_TEST_TMPDIR}/img"
  mkdir -p "${d}"
  cat >"${d}/helper.bash" <<'SH'
remove_net() {
  docker network rm n >/dev/null 2>&1 || true
}
SH
  cat >"${d}/suite.bats" <<'SH'
teardown() {
  remove_net
}

@test "x" {
  docker network create n
}
SH
  run networks_removed_in_teardown "${d}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}
