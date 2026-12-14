#!/usr/bin/env bats

setup_file() {
  load image_helper
  build_once runtime "${RUNTIME_IMAGE}"
}

setup() {
  load image_helper
}

teardown() {
  remove_tracked
}

@test "runtime image: the runtime target builds" {
  require_built "${RUNTIME_IMAGE}"
}

@test "runtime image: no Rust toolchain" {
  require_built "${RUNTIME_IMAGE}"
  run rt_sh 'command -v cargo rustc rustup; find / -xdev \( -name cargo -o -name rustc -o -name rustup -o -name "*.rlib" -o -name "librustc_driver*" -o -name .cargo -o -name .rustup \) -print 2>/dev/null; true'
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ -z "${output}" ]
}

@test "runtime image: no Rust sources" {
  require_built "${RUNTIME_IMAGE}"
  run rt_sh 'find / -xdev \( -name "*.rs" -o -name Cargo.toml -o -name Cargo.lock \) -print 2>/dev/null; true'
  echo "${output}" | head -n 40
  [ "${status}" -eq 0 ]
  [ -z "${output}" ]
}

@test "runtime image: no build caches" {
  require_built "${RUNTIME_IMAGE}"
  run rt_sh 'find / -xdev \( -name .fingerprint -o -name CACHEDIR.TAG -o -name .rustc_info.json -o -name "*.rmeta" -o -name colcon_build.rc -o -name CMakeCache.txt -o -name COLCON_IGNORE \) -print 2>/dev/null; true'
  echo "${output}" | head -n 40
  [ "${status}" -eq 0 ]
  [ -z "${output}" ]
}

@test "runtime image: runs as a non-root user with a writable home" {
  require_built "${RUNTIME_IMAGE}"
  local user
  user="$(docker inspect -f '{{.Config.User}}' "${RUNTIME_IMAGE}")"
  echo "User=${user}"
  [ -n "${user}" ]
  [[ "${user%%:*}" != root && "${user%%:*}" != 0 ]]
  run rt_sh 'id -u; test -w "${HOME}" && echo writable'
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ "${lines[0]}" != 0 ]
  [ "${lines[1]}" = writable ]
}

@test "runtime image: frame_source and node_ready are installed and resolve their libraries" {
  require_built "${RUNTIME_IMAGE}"
  run rt_sh 'timeout --kill-after=5 60 ros2 pkg executables frame_source_ros'
  echo "${output}"
  [ "${status}" -eq 0 ]
  grep -qx 'frame_source_ros frame_source' <<<"${output}"
  grep -qx 'frame_source_ros node_ready' <<<"${output}"
  run rt_sh 'p="$(timeout --kill-after=5 60 ros2 pkg prefix frame_source_ros)/lib/frame_source_ros"; ldd "${p}/frame_source" "${p}/node_ready"'
  echo "${output}"
  [ "${status}" -eq 0 ]
  ! grep -q 'not found' <<<"${output}"
}

@test "runtime image: launch file and default param file are installed" {
  require_built "${RUNTIME_IMAGE}"
  run rt_sh 's="$(timeout --kill-after=5 60 ros2 pkg prefix --share frame_source_ros)"; ls "${s}/launch/frame_source.launch.xml" "${s}/config/frame_source.param.yaml"'
  echo "${output}"
  [ "${status}" -eq 0 ]
}

@test "runtime image: vision_interfaces and pipeline_scheduler_msgs overlays are available" {
  require_built "${RUNTIME_IMAGE}"
  run rt_sh 'timeout --kill-after=5 60 ros2 interface show vision_interfaces/msg/Frame >/dev/null && timeout --kill-after=5 60 ros2 interface package pipeline_scheduler_msgs'
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ -n "${output}" ]
}

@test "runtime image: the default command launches the node" {
  require_built "${RUNTIME_IMAGE}"
  local cmd
  cmd="$(docker inspect -f '{{json .Config.Cmd}}' "${RUNTIME_IMAGE}")"
  echo "Cmd=${cmd}"
  [[ "${cmd}" == *launch* ]]
}

@test "runtime image: started with the default params the node is ready and lists its params" {
  require_built "${RUNTIME_IMAGE}"
  local c p out
  c="$(container_name default)"
  track "${c}"
  docker run -d --network none --name "${c}" "${RUNTIME_IMAGE}" >/dev/null
  assert_isolated_network "${c}"
  wait_ready "${c}"
  out="$(rt_exec "${c}" "timeout --kill-after=5 20 ros2 param list ${NODE_FQN}" 2>&1)" || { echo "${out}"; false; }
  echo "${out}"
  for p in "${PARAMS[@]}"; do
    grep -Eq "^[[:space:]]*${p}\$" <<<"${out}" || { echo "missing param ${p}"; false; }
  done
  out="$(param_value "${c}" buffer_size)"
  echo "${out}"
  grep -Eq '(^|[^0-9])10$' <<<"${out}"
}

@test "runtime image: a param file placed at /config/frame_source.param.yaml overrides the default" {
  require_built "${RUNTIME_IMAGE}"
  local c f out
  c="$(container_name override)"
  f="${BATS_TEST_TMPDIR}/frame_source.param.yaml"
  sed -E 's/^([[:space:]]*buffer_size:).*/\1 7/' "${MOD_SRC}/config/frame_source.param.yaml" >"${f}"
  grep -q 'buffer_size: 7' "${f}"
  track "${c}"
  docker create --network none --name "${c}" "${RUNTIME_IMAGE}" >/dev/null
  docker cp "${f}" "${c}:${OVERRIDE_PATH}"
  docker start "${c}" >/dev/null
  assert_isolated_network "${c}"
  wait_ready "${c}"
  out="$(param_value "${c}" buffer_size)"
  echo "${out}"
  grep -Eq '(^|[^0-9])7$' <<<"${out}"
}
