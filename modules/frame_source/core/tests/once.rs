//! ONCE-mode behaviour of `FrameSource`, exercised through the public API only.

use frame_source_core::{Config, ConfigError, Failure, FrameSource, Input, Stamped};

type Source = FrameSource<&'static str, &'static str, &'static str>;

fn source(tolerance_ns: u64, buffer_size: usize) -> Source {
    FrameSource::new(Config {
        tolerance_ns,
        buffer_size,
    })
    .expect("valid config")
}

fn s<T>(stamp_ns: i64, data: T) -> Stamped<T> {
    Stamped { stamp_ns, data }
}

fn expect_failure(src: &mut Source, id: &str) -> Failure {
    match src.once(id) {
        Ok(frame) => panic!(
            "expected failure, got frame with stamp {} (color {:?})",
            frame.stamp_ns, frame.color
        ),
        Err(f) => f,
    }
}

#[test]
fn zero_buffer_size_is_rejected_with_config_error() {
    let result = Source::new(Config {
        tolerance_ns: 10,
        buffer_size: 0,
    });
    assert!(matches!(result, Err(ConfigError::ZeroBufferSize)));
}

#[test]
fn once_with_one_matching_message_per_input_returns_frame_with_request_id_stamp_and_data() {
    let mut src = source(1_000, 4);
    src.push_color(s(5_000, "color-5000"));
    src.push_depth(s(5_000, "depth-5000"));
    src.push_camera_info(s(5_000, "info-5000"));

    let frame = src.once("req-1").expect("frame");

    assert_eq!(frame.request_id, "req-1");
    assert_eq!(frame.stamp_ns, 5_000);
    assert_eq!(frame.color, "color-5000");
    assert_eq!(frame.depth, "depth-5000");
    assert_eq!(frame.camera_info, "info-5000");
}

#[test]
fn once_with_no_data_at_all_fails_with_no_input_listing_all_three_in_order() {
    let mut src = source(1_000, 4);

    let failure = expect_failure(&mut src, "req-1");

    assert_eq!(
        failure,
        Failure::NoInput {
            missing: vec![Input::Color, Input::Depth, Input::CameraInfo]
        }
    );
}

#[test]
fn once_with_only_depth_missing_fails_with_no_input_listing_only_depth() {
    let mut src = source(1_000, 4);
    src.push_color(s(5_000, "color-5000"));
    src.push_camera_info(s(5_000, "info-5000"));

    let failure = expect_failure(&mut src, "req-1");

    assert_eq!(
        failure,
        Failure::NoInput {
            missing: vec![Input::Depth]
        }
    );
}

#[test]
fn once_with_spread_over_tolerance_fails_with_best_spread_and_tolerance_in_failure_and_message() {
    // color 1000, depth 1450, info 1000 -> spread 450 > tolerance 120
    let mut src = source(120, 4);
    src.push_color(s(1_000, "color-1000"));
    src.push_depth(s(1_450, "depth-1450"));
    src.push_camera_info(s(1_000, "info-1000"));

    let failure = expect_failure(&mut src, "req-1");

    assert_eq!(
        failure,
        Failure::ToleranceExceeded {
            best_spread_ns: 450,
            tolerance_ns: 120
        }
    );
    let message = failure.to_string();
    assert!(message.contains("450"), "message lacks spread: {message}");
    assert!(
        message.contains("120"),
        "message lacks tolerance: {message}"
    );
}

#[test]
fn once_with_no_input_message_names_the_missing_input() {
    let mut src = source(1_000, 4);
    src.push_color(s(5_000, "color-5000"));
    src.push_camera_info(s(5_000, "info-5000"));

    let message = expect_failure(&mut src, "req-1").to_string().to_lowercase();

    assert!(
        message.contains("depth"),
        "message lacks missing input: {message}"
    );
}

#[test]
fn once_with_spread_exactly_equal_to_tolerance_succeeds() {
    // spread = 1100 - 1000 = 100 == tolerance
    let mut src = source(100, 4);
    src.push_color(s(1_000, "color-1000"));
    src.push_depth(s(1_100, "depth-1100"));
    src.push_camera_info(s(1_050, "info-1050"));

    let frame = src
        .once("req-edge")
        .expect("boundary spread must be accepted");

    assert_eq!(frame.request_id, "req-edge");
    assert_eq!(frame.stamp_ns, 1_000);
    assert_eq!(frame.depth, "depth-1100");
    assert_eq!(frame.camera_info, "info-1050");
}

#[test]
fn once_with_zero_tolerance_and_identical_stamps_succeeds() {
    let mut src = source(0, 4);
    src.push_color(s(7_000, "color-7000"));
    src.push_depth(s(7_000, "depth-7000"));
    src.push_camera_info(s(7_000, "info-7000"));

    let frame = src.once("req-0").expect("frame");

    assert_eq!(frame.stamp_ns, 7_000);
    assert_eq!(frame.color, "color-7000");
}

#[test]
fn once_picks_newest_color_that_has_a_matching_set() {
    let mut src = source(10, 4);
    src.push_color(s(100, "color-100"));
    src.push_color(s(200, "color-200"));
    src.push_color(s(300, "color-300"));
    src.push_depth(s(200, "depth-200"));
    src.push_depth(s(300, "depth-300"));
    src.push_camera_info(s(200, "info-200"));
    src.push_camera_info(s(300, "info-300"));

    let frame = src.once("req-1").expect("frame");

    assert_eq!(frame.stamp_ns, 300);
    assert_eq!(frame.color, "color-300");
    assert_eq!(frame.depth, "depth-300");
    assert_eq!(frame.camera_info, "info-300");
}

#[test]
fn once_falls_back_to_previous_color_when_newest_color_has_no_matching_depth() {
    let mut src = source(10, 4);
    src.push_color(s(100, "color-100"));
    src.push_color(s(200, "color-200"));
    src.push_depth(s(100, "depth-100")); // no depth near 200
    src.push_camera_info(s(100, "info-100"));
    src.push_camera_info(s(200, "info-200"));

    let frame = src.once("req-1").expect("frame");

    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.color, "color-100");
    assert_eq!(frame.depth, "depth-100");
    assert_eq!(frame.camera_info, "info-100");
}

#[test]
fn once_for_a_given_color_picks_closest_depth_and_camera_info() {
    let mut src = source(50, 4);
    src.push_color(s(1_000, "color-1000"));
    src.push_depth(s(970, "depth-970"));
    src.push_depth(s(1_005, "depth-1005"));
    src.push_depth(s(1_040, "depth-1040"));
    src.push_camera_info(s(960, "info-960"));
    src.push_camera_info(s(998, "info-998"));

    let frame = src.once("req-1").expect("frame");

    assert_eq!(frame.depth, "depth-1005");
    assert_eq!(frame.camera_info, "info-998");
}

#[test]
fn buffer_keeps_only_newest_buffer_size_messages_and_drops_oldest() {
    // Only color-100 can match depth/info at 100 (tolerance 0).
    // With buffer_size 3 it is still buffered -> success.
    let mut kept = source(0, 3);
    // With buffer_size 2 it is evicted -> closest remaining is color-200, spread 100.
    let mut evicted = source(0, 2);
    for src in [&mut kept, &mut evicted] {
        src.push_color(s(100, "color-100"));
        src.push_color(s(200, "color-200"));
        src.push_color(s(300, "color-300"));
        src.push_depth(s(100, "depth-100"));
        src.push_camera_info(s(100, "info-100"));
    }

    let frame = kept.once("req-kept").expect("color-100 still buffered");
    assert_eq!(frame.color, "color-100");

    assert_eq!(
        expect_failure(&mut evicted, "req-evicted"),
        Failure::ToleranceExceeded {
            best_spread_ns: 100,
            tolerance_ns: 0
        }
    );
}

#[test]
fn push_returns_none_when_not_in_continuous_mode() {
    let mut src = source(1_000, 4);

    assert!(src.push_color(s(5_000, "color-5000")).is_none());
    assert!(src.push_depth(s(5_000, "depth-5000")).is_none());
    assert!(src.push_camera_info(s(5_000, "info-5000")).is_none());
}
