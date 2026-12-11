ARG TEST_TOOLS_IMAGE="ghcr.io/ycpss91255-lab/test-tools:main"

FROM ghcr.io/ycpss91255-lab/ros_node-rs:main-rust-base AS devel

SHELL ["/bin/bash", "-euo", "pipefail", "-c"]

ARG VISION_INTERFACES_COMMIT="ce678b05dd4c97e0e4b044ed746294329b6420c0"
RUN mkdir -p /opt/vision_interfaces/src && \
    curl -fsSL "https://github.com/ycpss91255-lab/vision_interfaces/archive/${VISION_INTERFACES_COMMIT}.tar.gz" \
        | tar -xz -C /opt/vision_interfaces/src && \
    cd /opt/vision_interfaces && \
    set +u && source "/opt/ros/${ROS_DISTRO}/setup.bash" && set -u && \
    colcon build --merge-install --install-base /opt/vision_interfaces/install \
        --build-base /tmp/vi_build --event-handlers console_direct- && \
    rm -rf /tmp/vi_build log src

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

COPY Cargo.toml Cargo.lock /tmp/cargo-fetch/
COPY core/Cargo.toml /tmp/cargo-fetch/core/
COPY ros/Cargo.toml /tmp/cargo-fetch/ros/
RUN mkdir -p /tmp/cargo-fetch/core/src /tmp/cargo-fetch/ros/src/bin && \
    touch /tmp/cargo-fetch/core/src/lib.rs /tmp/cargo-fetch/ros/src/lib.rs \
          /tmp/cargo-fetch/ros/src/main.rs /tmp/cargo-fetch/ros/src/bin/node_ready.rs && \
    cargo fetch --locked --manifest-path /tmp/cargo-fetch/Cargo.toml && \
    rm -rf /tmp/cargo-fetch && \
    chmod -R a+rwX "${CARGO_HOME}/registry" "${CARGO_HOME}/git"

# hadolint ignore=DL3006
FROM ${TEST_TOOLS_IMAGE} AS test-tools-stage

FROM devel AS devel-test

SHELL ["/bin/bash", "-euo", "pipefail", "-c"]

# hadolint ignore=DL3008
RUN apt-get update && \
    apt-get install -y --no-install-recommends python3-jsonschema python3-tomli && \
    apt-get clean && \
    rm -rf /var/lib/apt/lists/*

COPY --from=test-tools-stage /opt/bats /opt/bats
COPY --from=test-tools-stage /usr/lib/bats /usr/lib/bats
RUN ln -sf /opt/bats/bin/bats /usr/local/bin/bats
COPY --from=test-tools-stage /usr/local/bin/just /usr/local/bin/just
ENV BATS_LIB_PATH="/usr/lib/bats"
