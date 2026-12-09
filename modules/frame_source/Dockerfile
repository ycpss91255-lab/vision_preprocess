# frame_source build/test image, on the shared ros_node-rs image (ROS 2
# Humble + Rust 1.85 + rosidl_generator_rs + colcon cargo plugins; root, no
# entrypoint, ROS env not sourced).
#
# Stages:
#   devel       rust-base + vision_interfaces v0.1.0 (with its Rust bindings)
#               at /opt/vision_interfaces + pipeline_scheduler_msgs v0.1.1
#               at /opt/pipeline_scheduler_msgs + the workspace's crates
#               pre-fetched, so cargo runs offline in `just test` / `just lint`
#   devel-test  devel + test-only tools (bats, python3-jsonschema, python3-tomli)
#
# Build context: this directory (modules/frame_source).

# Bats and its helper libraries come from the shared test-tools image.
ARG TEST_TOOLS_IMAGE="ghcr.io/ycpss91255-lab/test-tools:main"

############################## devel ##############################
FROM ghcr.io/ycpss91255-lab/ros_node-rs:main-rust-base AS devel

SHELL ["/bin/bash", "-euo", "pipefail", "-c"]

# vision_interfaces v0.1.0 (Frame, RequestHeader), colcon-built in this
# image: rust-base generates the Rust bindings (rosidl_generator_rs), which
# ros_env picks up from AMENT_PREFIX_PATH. Source
# /opt/vision_interfaces/install/setup.bash after /opt/ros/humble. Fetched
# by the tag's commit so a moved tag cannot change the image.
ARG VISION_INTERFACES_COMMIT="ce678b05dd4c97e0e4b044ed746294329b6420c0"
RUN mkdir -p /opt/vision_interfaces/src && \
    curl -fsSL "https://github.com/ycpss91255-lab/vision_interfaces/archive/${VISION_INTERFACES_COMMIT}.tar.gz" \
        | tar -xz -C /opt/vision_interfaces/src && \
    cd /opt/vision_interfaces && \
    set +u && source "/opt/ros/${ROS_DISTRO}/setup.bash" && set -u && \
    colcon build --merge-install --install-base /opt/vision_interfaces/install \
        --build-base /tmp/vi_build --event-handlers console_direct- && \
    rm -rf /tmp/vi_build log src

# pipeline_scheduler_msgs v0.1.1 (StepCommand, StepStatus, Wiring; used by
# the integration package pipeline_scheduler_step), colcon-built the same
# way: only that package directory of the repo tarball, fetched by the
# tag's commit. Source /opt/pipeline_scheduler_msgs/install/setup.bash
# after /opt/ros/humble.
ARG PIPELINE_SCHEDULER_COMMIT="bf204e5fc8f4dee7812587b9a2069679ab2cc7f4"
RUN mkdir -p /opt/pipeline_scheduler_msgs/src && \
    curl -fsSL "https://github.com/ycpss91255-lab/pipeline_scheduler/archive/${PIPELINE_SCHEDULER_COMMIT}.tar.gz" \
        | tar -xz -C /opt/pipeline_scheduler_msgs/src --strip-components=1 \
            "pipeline_scheduler-${PIPELINE_SCHEDULER_COMMIT}/pipeline_scheduler_msgs" && \
    cd /opt/pipeline_scheduler_msgs && \
    set +u && source "/opt/ros/${ROS_DISTRO}/setup.bash" && set -u && \
    colcon build --merge-install --install-base /opt/pipeline_scheduler_msgs/install \
        --build-base /tmp/psm_build --event-handlers console_direct- && \
    rm -rf /tmp/psm_build log src

# Pre-fetch the Cargo workspace's crates into CARGO_HOME (/opt/rust/cargo).
# Manifests and lock only, with stub sources, so editing code does not
# re-fetch; git dependencies (pipeline_scheduler_step) land in
# ${CARGO_HOME}/git. Every target needs a stub: when you add a bin /
# example / bench target to a crate, add its stub file to the touch list
# below.
COPY Cargo.toml Cargo.lock /tmp/cargo-fetch/
COPY core/Cargo.toml /tmp/cargo-fetch/core/
COPY ros/Cargo.toml /tmp/cargo-fetch/ros/
RUN mkdir -p /tmp/cargo-fetch/core/src /tmp/cargo-fetch/ros/src/bin && \
    touch /tmp/cargo-fetch/core/src/lib.rs /tmp/cargo-fetch/ros/src/lib.rs \
          /tmp/cargo-fetch/ros/src/main.rs /tmp/cargo-fetch/ros/src/bin/node_ready.rs && \
    cargo fetch --locked --manifest-path /tmp/cargo-fetch/Cargo.toml && \
    rm -rf /tmp/cargo-fetch && \
    chmod -R a+rwX "${CARGO_HOME}/registry" "${CARGO_HOME}/git"

############################## devel-test ##############################
# hadolint ignore=DL3006
FROM ${TEST_TOOLS_IMAGE} AS test-tools-stage

FROM devel AS devel-test

SHELL ["/bin/bash", "-euo", "pipefail", "-c"]

# script/lint/param_schema.sh validates config/*.param.yaml against
# schema/*.schema.json (draft-07); test/lib/module_toml_check.py reads
# module.toml with tomli (Python 3.10, no tomllib). PyYAML comes with the
# ROS base image.
# hadolint ignore=DL3008
RUN apt-get update && \
    apt-get install -y --no-install-recommends python3-jsonschema python3-tomli && \
    apt-get clean && \
    rm -rf /var/lib/apt/lists/*

COPY --from=test-tools-stage /opt/bats /opt/bats
COPY --from=test-tools-stage /usr/lib/bats /usr/lib/bats
RUN ln -sf /opt/bats/bin/bats /usr/local/bin/bats
ENV BATS_LIB_PATH="/usr/lib/bats"
