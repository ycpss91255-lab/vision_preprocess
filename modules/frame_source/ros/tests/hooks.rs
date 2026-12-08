//! frame_source_ros::hooks: what the node hands to the scheduler integration
//! package (pipeline_scheduler doc/contract.md section 5.1) once it lands:
//!   on_command(req)      -> hooks.on_once(req.request_id())
//!                           Ok(frame): publish it, req.done()
//!                           Err(text): req.failed(text)
//!   on_continuous start  -> hooks.on_continuous_start(run.request_id)
//!   on_continuous stop   -> hooks.on_continuous_stop()
//! and the three input callbacks feed hooks.on_color / on_depth /
//! on_camera_info, which return a Frame to publish while continuous.
//!
//! Frame (vision_interfaces v0.1.0): header.request_id = the request id,
//! header.stamp = color's header.stamp, header.frame_id = color's
//! header.frame_id; color / depth / camera_info are the input messages as
//! received. Failure text = frame_source_core::Failure's Display.
//! Stamps compare in nanoseconds: sec * 1e9 + nanosec.

use frame_source_core::{Config, ConfigError, Failure, Input};
use frame_source_ros::hooks::Hooks;
use ros_env::builtin_interfaces::msg::Time;
use ros_env::sensor_msgs::msg::{CameraInfo, Image};
use ros_env::std_msgs::msg::Header;
use ros_env::vision_interfaces::msg::Frame;

fn hooks(tolerance_ns: u64) -> Hooks {
    Hooks::new(Config {
        tolerance_ns,
        buffer_size: 4,
    })
    .expect("valid config")
}

fn header(sec: i32, nanosec: u32, frame_id: &str) -> Header {
    Header {
        stamp: Time { sec, nanosec },
        frame_id: frame_id.to_string(),
    }
}

fn image(sec: i32, nanosec: u32, frame_id: &str, encoding: &str, byte: u8) -> Image {
    Image {
        header: header(sec, nanosec, frame_id),
        height: 1,
        width: 2,
        encoding: encoding.to_string(),
        is_bigendian: 0,
        step: 2,
        data: vec![byte, byte],
    }
}

fn color(sec: i32, nanosec: u32) -> Image {
    image(sec, nanosec, "color_optical", "rgb8", 7)
}

fn depth(sec: i32, nanosec: u32) -> Image {
    image(sec, nanosec, "depth_optical", "16UC1", 9)
}

fn info(sec: i32, nanosec: u32) -> CameraInfo {
    CameraInfo {
        header: header(sec, nanosec, "info_frame"),
        height: 1,
        width: 2,
        distortion_model: "plumb_bob".to_string(),
        ..Default::default()
    }
}

/// Feeds one message per input; returns what the last call gave.
fn feed(h: &mut Hooks, c: Image, d: Image, i: CameraInfo) -> Option<Frame> {
    let _ = h.on_color(c);
    let _ = h.on_depth(d);
    h.on_camera_info(i)
}

// --- construction ------------------------------------------------------------

#[test]
fn buffer_size_zero_is_rejected() {
    let result = Hooks::new(Config {
        tolerance_ns: 0,
        buffer_size: 0,
    });
    assert!(matches!(result, Err(ConfigError::ZeroBufferSize)));
}

// --- ONCE --------------------------------------------------------------------

#[test]
fn on_once_returns_a_frame_with_request_id_color_stamp_and_frame_id() {
    let mut h = hooks(1_000);
    feed(&mut h, color(5, 100), depth(5, 100), info(5, 100));
    let frame = h.on_once("r1").expect("a matched set");
    assert_eq!(frame.header.request_id, "r1");
    assert_eq!(
        frame.header.stamp,
        Time {
            sec: 5,
            nanosec: 100
        }
    );
    assert_eq!(frame.header.frame_id, "color_optical");
}

#[test]
fn on_once_passes_color_depth_and_camera_info_through_unchanged() {
    let mut h = hooks(1_000);
    feed(&mut h, color(5, 100), depth(5, 100), info(5, 100));
    let frame = h.on_once("r1").expect("a matched set");
    assert_eq!(frame.color, color(5, 100));
    assert_eq!(frame.depth, depth(5, 100));
    assert_eq!(frame.camera_info, info(5, 100));
}

#[test]
fn on_once_stamp_is_the_color_stamp_when_the_others_differ_within_tolerance() {
    let mut h = hooks(1_000);
    feed(&mut h, color(5, 500), depth(5, 100), info(5, 900));
    let frame = h.on_once("r1").expect("spread 800 ns <= 1000 ns");
    assert_eq!(
        frame.header.stamp,
        Time {
            sec: 5,
            nanosec: 500
        }
    );
    assert_eq!(frame.depth, depth(5, 100));
    assert_eq!(frame.camera_info, info(5, 900));
}

#[test]
fn stamps_compare_across_the_second_boundary_in_nanoseconds() {
    // 4.999999990 s and 5.000000005 s are 15 ns apart.
    let mut h = hooks(20);
    feed(&mut h, color(5, 5), depth(4, 999_999_990), info(5, 0));
    let frame = h.on_once("r1").expect("spread 15 ns <= 20 ns");
    assert_eq!(frame.header.stamp, Time { sec: 5, nanosec: 5 });
}

#[test]
fn on_once_without_input_fails_with_the_core_failure_text() {
    let mut h = hooks(1_000);
    let err = h.on_once("r1").expect_err("no input");
    let want = Failure::NoInput {
        missing: vec![Input::Color, Input::Depth, Input::CameraInfo],
    }
    .to_string();
    assert_eq!(err, want);
}

#[test]
fn on_once_with_a_missing_input_names_it() {
    let mut h = hooks(1_000);
    let _ = h.on_color(color(5, 0));
    let _ = h.on_camera_info(info(5, 0));
    let err = h.on_once("r1").expect_err("no depth");
    let want = Failure::NoInput {
        missing: vec![Input::Depth],
    }
    .to_string();
    assert_eq!(err, want);
}

#[test]
fn on_once_beyond_tolerance_fails_with_spread_and_tolerance() {
    let mut h = hooks(1_000);
    feed(&mut h, color(5, 0), depth(6, 0), info(5, 0));
    let err = h.on_once("r1").expect_err("spread 1 s > 1000 ns");
    let want = Failure::ToleranceExceeded {
        best_spread_ns: 1_000_000_000,
        tolerance_ns: 1_000,
    }
    .to_string();
    assert_eq!(err, want);
}

// --- inputs outside continuous mode ------------------------------------------

#[test]
fn inputs_give_no_frame_before_continuous_starts() {
    let mut h = hooks(1_000);
    assert!(h.on_color(color(5, 0)).is_none());
    assert!(h.on_depth(depth(5, 0)).is_none());
    assert!(h.on_camera_info(info(5, 0)).is_none());
}

// --- CONTINUOUS --------------------------------------------------------------

#[test]
fn after_continuous_start_a_completed_set_gives_a_frame_with_that_request_id() {
    let mut h = hooks(1_000);
    h.on_continuous_start("c1");
    let frame = feed(&mut h, color(5, 0), depth(5, 0), info(5, 0)).expect("new set");
    assert_eq!(frame.header.request_id, "c1");
    assert_eq!(frame.header.stamp, Time { sec: 5, nanosec: 0 });
    assert_eq!(frame.header.frame_id, "color_optical");
    assert_eq!(frame.color, color(5, 0));
    assert_eq!(frame.depth, depth(5, 0));
    assert_eq!(frame.camera_info, info(5, 0));
}

#[test]
fn continuous_publishes_each_new_set_once() {
    let mut h = hooks(1_000);
    h.on_continuous_start("c1");
    assert!(feed(&mut h, color(5, 0), depth(5, 0), info(5, 0)).is_some());
    let frame = feed(&mut h, color(6, 0), depth(6, 0), info(6, 0)).expect("newer set");
    assert_eq!(frame.header.stamp, Time { sec: 6, nanosec: 0 });
    // Only an older camera_info arrives: no new color, nothing to publish.
    assert!(h.on_camera_info(info(6, 0)).is_none());
}

#[test]
fn a_new_continuous_start_uses_the_new_request_id() {
    let mut h = hooks(1_000);
    h.on_continuous_start("c1");
    let _ = feed(&mut h, color(5, 0), depth(5, 0), info(5, 0));
    h.on_continuous_start("c2");
    let frame = feed(&mut h, color(6, 0), depth(6, 0), info(6, 0)).expect("newer set");
    assert_eq!(frame.header.request_id, "c2");
}

#[test]
fn after_continuous_stop_inputs_give_no_frame() {
    let mut h = hooks(1_000);
    h.on_continuous_start("c1");
    h.on_continuous_stop();
    assert!(feed(&mut h, color(5, 0), depth(5, 0), info(5, 0)).is_none());
}

#[test]
fn on_once_while_continuous_still_returns_a_frame_with_its_own_id() {
    // The integration package rejects ONCE during CONTINUOUS before calling
    // on_command (contract 5.2); the hook itself stays a plain ONCE.
    let mut h = hooks(1_000);
    h.on_continuous_start("c1");
    let _ = feed(&mut h, color(5, 0), depth(5, 0), info(5, 0));
    let frame = h.on_once("r1").expect("a matched set");
    assert_eq!(frame.header.request_id, "r1");
    let next = feed(&mut h, color(6, 0), depth(6, 0), info(6, 0)).expect("still continuous");
    assert_eq!(next.header.request_id, "c1");
}
