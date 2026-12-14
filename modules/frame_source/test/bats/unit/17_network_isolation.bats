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

@test "network: the image suite container itself uses --network none or a dedicated network" {
  assert_recipe_isolated test-image
}

@test "network: the image suite starts runtime containers only with --network none or a dedicated network" {
  local line n=0 bad=0
  while IFS= read -r line; do
    n=$((n + 1))
    assert_isolated "${line}" || bad=1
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
