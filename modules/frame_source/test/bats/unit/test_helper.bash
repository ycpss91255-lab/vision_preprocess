RS_SRC="${RS_SRC:-$(cd "${BATS_TEST_DIRNAME}/../../.." && pwd)}"
RS_WS="${RS_WS:-/tmp/rs_ws}"
RS_FIXTURES="${RS_SRC}/test/fixtures"
export RS_SRC RS_WS
export CARGO_TARGET_DIR="${RS_WS}/target"

if [[ -f "/opt/ros/${ROS_DISTRO:-humble}/setup.bash" ]]; then
  # shellcheck disable=SC1090
  source "/opt/ros/${ROS_DISTRO:-humble}/setup.bash"
fi
if [[ -f /opt/vision_interfaces/install/setup.bash ]]; then
  # shellcheck disable=SC1091
  source /opt/vision_interfaces/install/setup.bash
fi
if [[ -f /opt/pipeline_scheduler_msgs/install/setup.bash ]]; then
  # shellcheck disable=SC1091
  source /opt/pipeline_scheduler_msgs/install/setup.bash
fi

dry_run_closure() {
  local seen="$1" recipe="$2" out sub
  [[ " ${seen} " == *" ${recipe} "* ]] && return 0
  out="$(cd "${RS_SRC}" && just -f "${RS_SRC}/justfile" --dry-run "${recipe}" 2>&1)" || { echo "${out}"; return 1; }
  out="$(perl -0pe 's/`[^`]*`/BRANCH_TAG/g' <<<"${out}")"
  echo "${out}"
  for sub in $(grep -oE "just -f [^ ]*justfile\"? [A-Za-z_][A-Za-z0-9_-]*" <<<"${out}" | awk '{print $NF}' | sort -u); do
    dry_run_closure "${seen} ${recipe}" "${sub}" || return 1
  done
}

rs_stage_src() {
  if [[ ! -d "${RS_WS}/src" ]]; then
    mkdir -p "${RS_WS}/src"
    cp -a "${RS_SRC}/." "${RS_WS}/src/"
    rm -rf "${RS_WS}/src/target"
  fi
  echo "${RS_WS}/src"
}

rs_cargo_metadata() {
  local src
  src="$(rs_stage_src)"
  cargo metadata --format-version 1 --manifest-path "${src}/Cargo.toml"
}

rs_member_name() {
  local dir="$1" src meta
  src="$(rs_stage_src)"
  meta="$(rs_cargo_metadata)" || { echo "cargo metadata failed" >&2; return 1; }
  python3 -c '
import json, os, sys
meta = json.load(sys.stdin)
want = os.path.realpath(os.path.join(sys.argv[1], sys.argv[2], "Cargo.toml"))
members = set(meta["workspace_members"])
for p in meta["packages"]:
    if p["id"] in members and os.path.realpath(p["manifest_path"]) == want:
        print(p["name"]); sys.exit(0)
sys.exit("no workspace member at " + want)
' "${src}" "${dir}" <<<"${meta}"
}

rs_dep_tree_names() {
  local pkg="$1" src
  src="$(rs_stage_src)"
  cargo tree --manifest-path "${src}/Cargo.toml" -p "${pkg}" \
    --edges normal,build,dev --target all --prefix none --format '{p}' |
    awk '{print $1}' | sort -u
}

export RS_ROS_CRATE_RE='^(rclrs|rcl|rcl_[a-z0-9_]+|rmw|rmw_[a-z0-9_]+|rcutils|rosidl_[a-z0-9_]+|ros-env|ros_env|ament_rs|ament-rs|r2r|ros2[a-z0-9_-]*|rclrust|builtin_interfaces|[a-z0-9_]+_msgs|[a-z0-9_]+_interfaces|[a-z0-9_]+_srvs)$'

rs_fixture_build_once() {
  local ws="${RS_WS}/fixtures_ws"
  if [[ ! -f "${ws}/build.status" ]]; then
    mkdir -p "${ws}/src"
    cp -a "${RS_FIXTURES}/." "${ws}/src/"
    local rc=0
    (
      cd "${ws}" &&
        COLCON_LOG_PATH="${ws}/log" colcon build \
          --base-paths "${ws}/src" \
          --build-base "${ws}/build" \
          --install-base "${ws}/install" \
          --event-handlers console_direct+
    ) >"${ws}/build.log" 2>&1 || rc=$?
    echo "${rc}" >"${ws}/build.status"
  fi
  if [[ -f "${ws}/install/setup.bash" ]]; then
    # shellcheck disable=SC1091
    source "${ws}/install/setup.bash"
  fi
}
