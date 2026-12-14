#!/usr/bin/env bats
setup() {
  load test_helper
}

ipc_of() {
  grep -oE -- "--ipc[= ]+[\"']?[^ \"']+" <<<"$1" | head -n 1 | sed -E "s/^--ipc[= ]+[\"']?//"
}

assert_recipe_private_ipc() {
  local recipe="$1" out line ipc n=0 bad=0
  out="$(dry_run_closure "" "${recipe}")" || { echo "${out}"; return 1; }
  while IFS= read -r line; do
    n=$((n + 1))
    ipc="$(ipc_of "${line}")"
    case "${ipc}" in
      private | shareable) ;;
      *)
        echo "docker run without --ipc private|shareable (got '${ipc}'): ${line}"
        bad=1
        ;;
    esac
  done < <(grep -E 'docker (container )?(run|create)( |$)' <<<"${out}")
  echo "recipe ${recipe}: ${n} docker run line(s)"
  [ "${n}" -ge 1 ]
  [ "${bad}" -eq 0 ]
}

@test "ipc: every docker run reached by module just test pins --ipc private or shareable, not the host /dev/shm" {
  assert_recipe_private_ipc test
}

@test "ipc: every docker run in module just test-readme pins --ipc private or shareable" {
  assert_recipe_private_ipc test-readme
}

@test "ipc: every docker run in module just test-image pins --ipc private or shareable" {
  assert_recipe_private_ipc test-image
}

@test "ipc: the --ipc check rejects host and a missing --ipc, accepts private" {
  run ipc_of 'docker run --rm --ipc host img'
  [ "${output}" = host ]
  run ipc_of 'docker run --rm --ipc=private img'
  [ "${output}" = private ]
  run ipc_of 'docker run --rm img'
  [ -z "${output}" ]
}
