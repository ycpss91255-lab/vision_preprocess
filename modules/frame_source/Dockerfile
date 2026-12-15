ARG RUNTIME_IMAGE="ros:humble-ros-core"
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

ARG PIPELINE_SCHEDULER_COMMIT="4158847167b48b495e1df2d3b0a1f8440e9233cd"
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

FROM devel AS builder

SHELL ["/bin/bash", "-euo", "pipefail", "-c"]

COPY Cargo.toml Cargo.lock /ws/src/frame_source/
COPY core /ws/src/frame_source/core
COPY ros /ws/src/frame_source/ros
COPY launch /ws/src/frame_source/launch
COPY config /ws/src/frame_source/config
COPY schema /ws/src/frame_source/schema
RUN cd /ws && \
    set +u && source "/opt/ros/${ROS_DISTRO}/setup.bash" && \
    source /opt/vision_interfaces/install/setup.bash && \
    source /opt/pipeline_scheduler_msgs/install/setup.bash && set -u && \
    CARGO_NET_OFFLINE=true colcon build --base-paths src --packages-up-to frame_source_ros \
        --merge-install --install-base /opt/frame_source/install --build-base /tmp/fs_build \
        --cargo-args --release --event-handlers console_direct- && \
    awk '/^pub mod / {print $3}' /tmp/fs_build/*/release/build/ros-env-*/out/interfaces.rs | sort -u > /ros-env-packages && \
    rm -rf /tmp/fs_build /ws/log && \
    find /opt/frame_source/install /opt/vision_interfaces/install /opt/pipeline_scheduler_msgs/install \
        \( -name '*.rs' -o -name Cargo.toml -o -name Cargo.lock -o -name COLCON_IGNORE \) -delete && \
    find /opt/frame_source/install /opt/vision_interfaces/install /opt/pipeline_scheduler_msgs/install \
        -depth -type d -empty -delete

FROM ${RUNTIME_IMAGE} AS runtime

SHELL ["/bin/bash", "-euo", "pipefail", "-c"]

# hadolint ignore=DL3008
RUN apt-get update && \
    apt-get install -y --no-install-recommends \
        "ros-${ROS_DISTRO}-tf2-msgs" "ros-${ROS_DISTRO}-rosbag2-interfaces" && \
    apt-get clean && \
    rm -rf /var/lib/apt/lists/* && \
    find "/opt/ros/${ROS_DISTRO}/share" -mindepth 2 -maxdepth 2 -type d -name rust -exec rm -rf {} + && \
    useradd --no-log-init --create-home --user-group --uid 1000 frame_source

COPY --from=builder /opt/vision_interfaces/install /opt/vision_interfaces/install
COPY --from=builder /opt/pipeline_scheduler_msgs/install /opt/pipeline_scheduler_msgs/install
COPY --from=builder /opt/frame_source/install /opt/frame_source/install
COPY config/frame_source.param.yaml /config/frame_source.param.yaml

USER frame_source

ENTRYPOINT ["/bin/bash", "-c", "source /opt/ros/${ROS_DISTRO}/setup.bash && source /opt/vision_interfaces/install/setup.bash && source /opt/pipeline_scheduler_msgs/install/setup.bash && source /opt/frame_source/install/setup.bash && exec \"$@\"", "--"]
CMD ["ros2", "launch", "frame_source_ros", "frame_source.launch.xml", "deploy_param_file:=/config/frame_source.param.yaml"]

FROM runtime AS runtime-test

COPY --from=test-tools-stage /opt/bats /opt/bats
COPY --from=test-tools-stage /usr/lib/bats /usr/lib/bats
ENV BATS_LIB_PATH="/usr/lib/bats"

COPY test/bats/runtime /smoke_test
COPY --from=builder /ros-env-packages /smoke_test/
RUN set +u && source "/opt/ros/${ROS_DISTRO}/setup.bash" && \
    source /opt/frame_source/install/setup.bash && set -u && \
    /opt/bats/bin/bats --print-output-on-failure /smoke_test
