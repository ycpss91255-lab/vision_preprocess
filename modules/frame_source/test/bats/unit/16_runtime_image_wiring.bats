#!/usr/bin/env bats
setup() {
  load test_helper
  JF="${RS_SRC}/justfile"
}

dry_run_closure() {
  local seen="$1" recipe="$2" out sub
  [[ " ${seen} " == *" ${recipe} "* ]] && return 0
  out="$(cd "${RS_SRC}" && just -f "${JF}" --dry-run "${recipe}" 2>&1)" || { echo "${out}"; return 1; }
  out="$(perl -0pe 's/`[^`]*`/BRANCH_TAG/g' <<<"${out}")"
  echo "${out}"
  for sub in $(grep -oE "just -f [^ ]*justfile\"? [A-Za-z_][A-Za-z0-9_-]*" <<<"${out}" | awk '{print $NF}' | sort -u); do
    dry_run_closure "${seen} ${recipe}" "${sub}" || return 1
  done
}

@test "wiring: module just test runs the image suite test/bats/image" {
  local out
  out="$(dry_run_closure "" test)"
  echo "${out}"
  grep -q 'test/bats/image' <<<"${out}"
}

@test "wiring: the image suite runs in a container with the Docker socket" {
  local out line
  out="$(dry_run_closure "" test)"
  line="$(grep 'test/bats/image' <<<"${out}")" || { echo "${out}"; false; }
  echo "${line}"
  grep -q 'docker run' <<<"${line}"
  grep -q '/var/run/docker.sock' <<<"${line}"
}

@test "wiring: the runtime image tags follow the branch like the other images" {
  local img rimg rtimg
  img="$(cd "${RS_SRC}" && just -f "${JF}" --evaluate image)"
  rimg="$(cd "${RS_SRC}" && just -f "${JF}" --evaluate runtime_image)" || { echo "no runtime_image variable"; false; }
  rtimg="$(cd "${RS_SRC}" && just -f "${JF}" --evaluate runtime_test_image)" || { echo "no runtime_test_image variable"; false; }
  echo "${img} ${rimg} ${rtimg}"
  [[ "${rimg}" == frame_source-runtime:* ]]
  [[ "${rtimg}" == frame_source-runtime-test:* ]]
  [ "${rimg#*:}" = "${img#*:}" ]
  [ "${rtimg#*:}" = "${img#*:}" ]
}

@test "wiring: the image suite gets the runtime tags" {
  local out line
  out="$(dry_run_closure "" test)"
  line="$(grep 'test/bats/image' <<<"${out}")" || { echo "${out}"; false; }
  echo "${line}"
  grep -Eq -- "RUNTIME_IMAGE=[\"']?frame_source-runtime:BRANCH_TAG" <<<"${line}"
  grep -Eq -- "RUNTIME_TEST_IMAGE=[\"']?frame_source-runtime-test:BRANCH_TAG" <<<"${line}"
}
