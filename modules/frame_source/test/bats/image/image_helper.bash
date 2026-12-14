MOD_SRC="${MOD_SRC:-$(cd "${BATS_TEST_DIRNAME}/../../.." && pwd)}"
RUNTIME_IMAGE="${RUNTIME_IMAGE:-frame_source-runtime:spec}"
RUNTIME_TEST_IMAGE="${RUNTIME_TEST_IMAGE:-frame_source-runtime-test:spec}"
NODE_FQN=/frame_source
OVERRIDE_PATH=/config/frame_source.param.yaml
PARAMS=(tolerance_ns buffer_size max_age_ns)
export MOD_SRC RUNTIME_IMAGE RUNTIME_TEST_IMAGE

build_key() {
  echo "${BATS_FILE_TMPDIR}/build_${1//[^A-Za-z0-9_.-]/_}"
}

build_once() {
  local target="$1" tag="$2" ctx="${3:-${MOD_SRC}}" key rc=0
  key="$(build_key "${tag}")"
  if [[ ! -f "${key}.status" ]]; then
    docker build --pull --progress plain --target "${target}" -t "${tag}" "${ctx}" >"${key}.log" 2>&1 || rc=$?
    echo "${rc}" >"${key}.status"
  fi
}

build_status() {
  cat "$(build_key "$1").status"
}

require_built() {
  local key
  key="$(build_key "$1")"
  if [[ "$(cat "${key}.status")" != "0" ]]; then
    echo "docker build of $1 failed:"
    tail -n 60 "${key}.log"
    return 1
  fi
}

entrypoint_of() {
  docker inspect -f '{{range .Config.Entrypoint}}{{println .}}{{end}}' "$1" | sed '/^$/d'
}

rt_sh() {
  docker run --rm --network none "${RUNTIME_IMAGE}" bash -c "$1"
}

rt_exec() {
  local c="$1" ep=()
  mapfile -t ep < <(entrypoint_of "${RUNTIME_IMAGE}")
  docker exec "${c}" "${ep[@]}" bash -c "$2"
}

container_name() {
  echo "frame_source_spec_$$_${BATS_TEST_NUMBER}_$1"
}

track() {
  echo "$1" >>"${BATS_TEST_TMPDIR}/containers"
}

remove_tracked() {
  local c
  [[ -f "${BATS_TEST_TMPDIR}/containers" ]] || return 0
  while read -r c; do
    docker rm -f "${c}" >/dev/null 2>&1 || true
  done <"${BATS_TEST_TMPDIR}/containers"
}

still_running() {
  [[ "$(docker inspect -f '{{.State.Running}}' "$1" 2>/dev/null)" == "true" ]] && return 0
  echo "container $1 is not running; logs:"
  docker logs "$1" 2>&1 | tail -n 60
  return 1
}

wait_ready() {
  local c="$1"
  for _ in $(seq 1 60); do
    still_running "${c}" || return 1
    rt_exec "${c}" "timeout --kill-after=2 10 ros2 run frame_source_ros node_ready ${NODE_FQN}" >/dev/null 2>&1 && return 0
    sleep 1
  done
  echo "node_ready ${NODE_FQN} did not succeed within 60 s; logs:"
  docker logs "${c}" 2>&1 | tail -n 60
  return 1
}

param_value() {
  local c="$1" name="$2" out=""
  for _ in $(seq 1 15); do
    out="$(rt_exec "${c}" "timeout --kill-after=5 20 ros2 param get ${NODE_FQN} ${name}" 2>&1)" && {
      echo "${out}"
      return 0
    }
    sleep 1
  done
  echo "ros2 param get ${NODE_FQN} ${name} failed: ${out}" >&2
  return 1
}

assert_isolated_network() {
  local mode
  mode="$(docker inspect -f '{{.HostConfig.NetworkMode}}' "$1")"
  echo "NetworkMode=${mode}"
  case "${mode}" in
    "" | default | bridge | host | container:*) return 1 ;;
  esac
}
