#!/usr/bin/env bats
DOMAIN_ID_MAX=232

setup() {
  load test_helper
}

domain_id_ranges() {
  cd "$1" || return 1
  local f base n
  while IFS= read -r f; do
    n="$(grep -c '^@test ' "${f}")"
    while IFS= read -r base; do
      [ -n "${base}" ] || continue
      echo "${f} ${base} $((base + n))"
    done < <(grep -oE '(^|[[:space:]])node_setup[[:space:]]+[0-9]+|ROS_DOMAIN_ID=\$\(\([[:space:]]*[0-9]+[[:space:]]*\+[[:space:]]*BATS_TEST_NUMBER' "${f}" | grep -oE '[0-9]+' | head -n 1)
    while IFS= read -r base; do
      echo "${f} ${base} ${base}"
    done < <(grep -oE 'ROS_DOMAIN_ID=[0-9]+' "${f}" | grep -oE '[0-9]+$')
  done < <(find test -type f -name '*.bats' ! -path test/bats/unit/23_ros_domain_id.bats | sort)
}

domain_id_over_max() {
  local out
  out="$(domain_id_ranges "$1")" || return 1
  echo "${out}" | awk -v max="${DOMAIN_ID_MAX}" 'NF == 3 && $3 > max { print $1 ": ROS_DOMAIN_ID up to " $3 " (base " $2 ") > " max }'
}

@test "every test file's ROS_DOMAIN_ID (base + its test count) stays at or below ${DOMAIN_ID_MAX}" {
  run domain_id_ranges "${RS_SRC}"
  echo "file base max:"
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ -n "${output}" ]
  run domain_id_over_max "${RS_SRC}"
  echo "over ${DOMAIN_ID_MAX}:"
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ -z "${output}" ]
}

@test "the domain id check reports a base + test count over ${DOMAIN_ID_MAX} and a literal over it" {
  local root="${BATS_TEST_TMPDIR}/scan"
  mkdir -p "${root}/test"
  printf '%s\n' 'setup() {' '  node_setup 230' '}' '@test "a" {' '}' '@test "b" {' '}' '@test "c" {' '}' >"${root}/test/high.bats"
  printf '%s\n' 'setup() {' '  export ROS_DOMAIN_ID=$((229 + BATS_TEST_NUMBER))' '}' '@test "a" {' '}' '@test "b" {' '}' '@test "c" {' '}' >"${root}/test/edge.bats"
  printf '%s\n' 'export ROS_DOMAIN_ID=240' '@test "a" {' '}' >"${root}/test/literal.bats"
  run domain_id_over_max "${root}"
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ "$(grep -c . <<<"${output}")" -eq 2 ]
  grep -q '^test/high.bats: ROS_DOMAIN_ID up to 233 ' <<<"${output}"
  grep -q '^test/literal.bats: ROS_DOMAIN_ID up to 240 ' <<<"${output}"
}

@test "node_setup refuses a ROS_DOMAIN_ID over ${DOMAIN_ID_MAX}" {
  load node_helper
  BATS_TEST_NUMBER=5 run node_setup 228
  echo "exit=${status} ${output}"
  [ "${status}" -ne 0 ]
  BATS_TEST_NUMBER=4 run node_setup 228
  echo "exit=${status} ${output}"
  [ "${status}" -eq 0 ]
}
