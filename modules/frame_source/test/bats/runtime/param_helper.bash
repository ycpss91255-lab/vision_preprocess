wait_for_params() {
  local check="$1" deadline=$((SECONDS + 30)) out=""
  shift
  while ((SECONDS < deadline)); do
    if out="$("$@" 2>&1)" && "${check}" "${out}"; then
      echo "${out}"
      return 0
    fi
    sleep 1
  done
  echo "timed out waiting for ${check}; last output: ${out}" >&2
  return 1
}

has_runtime_params() {
  local p
  for p in tolerance_ns buffer_size max_age_ns; do
    grep -Eq "^[[:space:]]*${p}\$" <<<"$1" || return 1
  done
}
