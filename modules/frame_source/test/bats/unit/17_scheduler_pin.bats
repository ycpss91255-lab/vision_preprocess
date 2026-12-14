#!/usr/bin/env bats
setup() {
  load test_helper
  PIN_TAG="v0.2.0-rc2"
  PIN_COMMIT="4158847167b48b495e1df2d3b0a1f8440e9233cd"
}

@test "Dockerfile builds pipeline_scheduler_msgs from the v0.2.0-rc2 commit" {
  run grep -E '^ARG PIPELINE_SCHEDULER_COMMIT=' "${RS_SRC}/Dockerfile"
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ "${output}" = "ARG PIPELINE_SCHEDULER_COMMIT=\"${PIN_COMMIT}\"" ]
}

@test "Cargo workspace pins pipeline_scheduler_step to tag v0.2.0-rc2" {
  run grep -E '^pipeline_scheduler_step *=' "${RS_SRC}/Cargo.toml"
  echo "${output}"
  [ "${status}" -eq 0 ]
  grep -qF "tag = \"${PIN_TAG}\"" <<<"${output}"
}

@test "Cargo.lock resolves pipeline_scheduler_step to v0.2.0-rc2 at its commit" {
  run awk '/^name = "pipeline_scheduler_step"$/ { getline; getline; print }' "${RS_SRC}/Cargo.lock"
  echo "${output}"
  [ "${status}" -eq 0 ]
  [ "${output}" = "source = \"git+https://github.com/ycpss91255-lab/pipeline_scheduler?tag=${PIN_TAG}#${PIN_COMMIT}\"" ]
}

@test "installed pipeline_scheduler_msgs/StepCommand has the v0.2 field skipped_inputs" {
  local msg="/opt/pipeline_scheduler_msgs/install/share/pipeline_scheduler_msgs/msg/StepCommand.msg"
  [ -f "${msg}" ] || { echo "no ${msg}"; false; }
  run grep -E '^string\[\] skipped_inputs$' "${msg}"
  echo "${output}"
  [ "${status}" -eq 0 ]
}

@test "README lists pipeline_scheduler v0.2.0-rc2 as the dependency" {
  run grep -E '^- \[pipeline_scheduler\]\(' "${RS_SRC}/README.md"
  echo "${output}"
  [ "${status}" -eq 0 ]
  grep -qF ") ${PIN_TAG}：" <<<"${output}"
}
