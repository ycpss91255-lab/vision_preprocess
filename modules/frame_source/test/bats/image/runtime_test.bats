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

run_smoke_check_after() {
  require_built "${RUNTIME_TEST_IMAGE}"
  run docker run --rm --network none --user 0 "${RUNTIME_TEST_IMAGE}" bash -ec "
    $2
    exec /opt/bats/bin/bats --tap --filter '$1' /smoke_test/"
  echo "Smoke exit=${status}"
  echo "${output}"
}

@test "runtime-test: ros-env names missing C typesupport libraries from ROS and both overlays" {
  run_smoke_check_after ros-env '
    rm "/opt/ros/${ROS_DISTRO}/lib/libstd_msgs__rosidl_typesupport_c.so"
    for pkg in vision_interfaces pipeline_scheduler_msgs; do
      rm "/opt/${pkg}/install/lib/lib${pkg}__rosidl_typesupport_c.so"
    done'
  [ "${status}" -eq 1 ]
  grep -E '^not ok [0-9]+ .*ros-env' <<<"${output}"
  for pkg in std_msgs vision_interfaces pipeline_scheduler_msgs; do
    grep -F "lib${pkg}__rosidl_typesupport_c.so" <<<"${output}"
  done
}

run_node_ldd_with_fixture() {
  run_smoke_check_after node-ldd "
    cd /opt/frame_source/install/lib/frame_source_ros
    $1"
}

@test "runtime-test: node-ldd names a missing dependency of an additional ELF executable" {
  run_node_ldd_with_fixture '
    mkdir extra
    sed "s/libc[.]so[.]6/libx.so.6/g" /bin/true > extra/broken
    chmod +x extra/broken
    LC_ALL=C ldd extra/broken | grep "libx.so.6 => not found" >/dev/null'
  [ "${status}" -eq 1 ]
  grep -E '^not ok [0-9]+ .*node-ldd' <<<"${output}"
  grep -F 'extra/broken' <<<"${output}"
  grep -F 'libx.so.6' <<<"${output}"
}

@test "runtime-test: node-ldd names the executable and missing symbol version even when ldd succeeds" {
  run_node_ldd_with_fixture '
    sed "s/GLIBC_2[.]34/GLIBC_2.99/g" frame_source > newer_glibc
    chmod +x newer_glibc
    report="$(LC_ALL=C ldd ./newer_glibc 2>&1)"
    grep -q "GLIBC_2[.]99.*not found" <<<"${report}"'
  [ "${status}" -eq 1 ]
  grep -E '^not ok [0-9]+ .*node-ldd' <<<"${output}"
  grep -F 'newer_glibc' <<<"${output}"
  grep -F 'GLIBC_2.99' <<<"${output}"
}

run_node_ldd_with_script() {
  run_node_ldd_with_fixture "
    ${1:-}
    printf '%s\\n' '#!/bin/sh' 'exit 0' > helper.sh
    chmod +x helper.sh"
}

@test "runtime-test: node-ldd skips an executable shell script alongside ELF executables" {
  run_node_ldd_with_script
  [ "${status}" -eq 0 ]
  grep -E '^ok [0-9]+ .*node-ldd' <<<"${output}"
}

@test "runtime-test: node-ldd rejects a package with only an executable shell script" {
  run_node_ldd_with_script 'mv ./* /tmp/'
  [ "${status}" -eq 1 ]
  grep -E '^not ok [0-9]+ .*node-ldd' <<<"${output}"
  grep -F "no ELF executables under lib/frame_source_ros" <<<"${output}"
}
