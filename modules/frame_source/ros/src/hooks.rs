//! The node's side of the scheduler integration package
//! (pipeline_scheduler doc/contract.md section 5.1); `main.rs` wires
//! StepNode's callbacks to it:
//!
//! - `on_command(req)`: [`Hooks::on_once`] with `req.request_id()`; on
//!   `Ok(frame)` publish it and `req.done()`, on `Err(text)` `req.failed(text)`.
//! - `on_continuous` start / stop: [`Hooks::on_continuous_start`] /
//!   [`Hooks::on_continuous_stop`].
//!
//! The three unpaired input ports (`StepNode::input`) feed
//! [`Hooks::on_color`], [`Hooks::on_depth`] and [`Hooks::on_camera_info`];
//! while continuous, a call that completes a new set returns the Frame to
//! publish.
//!
//! Frame: `header.request_id` = the request id, `header.stamp` and
//! `header.frame_id` = the color image's; color / depth / camera_info are the
//! input messages as received. Stamps compare in nanoseconds
//! (`sec * 1e9 + nanosec`).

use frame_source_core::{Config, ConfigError, FrameSource, StampNs, Stamped};
use ros_env::builtin_interfaces::msg::Time;
use ros_env::sensor_msgs::msg::{CameraInfo, Image};
use ros_env::vision_interfaces::msg::{Frame, RequestHeader};

/// frame_source_core's FrameSource over the ROS input messages.
pub struct Hooks {
    source: FrameSource<Image, Image, CameraInfo>,
}

impl Hooks {
    pub fn new(config: Config) -> Result<Self, ConfigError> {
        Ok(Self {
            source: FrameSource::new(config)?,
        })
    }

    /// A color image arrived; `Some` while continuous and a new set is complete.
    pub fn on_color(&mut self, msg: Image) -> Option<Frame> {
        let stamp = stamp_ns(&msg.header.stamp);
        self.source
            .push_color(Stamped {
                stamp_ns: stamp,
                data: msg,
            })
            .map(to_msg)
    }

    /// A depth image arrived; `Some` while continuous and a new set is complete.
    pub fn on_depth(&mut self, msg: Image) -> Option<Frame> {
        let stamp = stamp_ns(&msg.header.stamp);
        self.source
            .push_depth(Stamped {
                stamp_ns: stamp,
                data: msg,
            })
            .map(to_msg)
    }

    /// A camera_info arrived; `Some` while continuous and a new set is complete.
    pub fn on_camera_info(&mut self, msg: CameraInfo) -> Option<Frame> {
        let stamp = stamp_ns(&msg.header.stamp);
        self.source
            .push_camera_info(Stamped {
                stamp_ns: stamp,
                data: msg,
            })
            .map(to_msg)
    }

    /// ONCE: the latest matched set stamped with `request_id`, or the
    /// failure text for `StepStatus.detail`.
    pub fn on_once(&mut self, request_id: &str) -> Result<Frame, String> {
        self.source
            .once(request_id)
            .map(to_msg)
            .map_err(|f| f.to_string())
    }

    /// CONTINUOUS start: every new set from now on carries `request_id`.
    pub fn on_continuous_start(&mut self, request_id: &str) {
        self.source.start_continuous(request_id);
    }

    /// CONTINUOUS stop: inputs give no frame any more.
    pub fn on_continuous_stop(&mut self) {
        self.source.stop();
    }
}

fn stamp_ns(t: &Time) -> StampNs {
    i64::from(t.sec) * 1_000_000_000 + i64::from(t.nanosec)
}

fn to_msg(f: frame_source_core::Frame<Image, Image, CameraInfo>) -> Frame {
    Frame {
        header: RequestHeader {
            request_id: f.request_id,
            stamp: f.color.header.stamp.clone(),
            frame_id: f.color.header.frame_id.clone(),
        },
        color: f.color,
        depth: f.depth,
        camera_info: f.camera_info,
    }
}
