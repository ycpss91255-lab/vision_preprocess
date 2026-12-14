use frame_source_core::{Config, Failure, FrameSource, Input, Stamped};

type Source = FrameSource<&'static str, &'static str, &'static str>;

const NOW_NS: i64 = 1_000_000;

fn source(tolerance_ns: u64, buffer_size: usize) -> Source {
    FrameSource::new(Config {
        tolerance_ns,
        buffer_size,
        max_age_ns: 0,
        depth_enabled: true,
        camera_info_enabled: true,
    })
    .expect("valid config")
}

fn s<T>(stamp_ns: i64, data: T) -> Stamped<T> {
    Stamped { stamp_ns, data }
}

fn expect_failure(src: &mut Source) -> Failure {
    match src.once("req", NOW_NS) {
        Ok(frame) => panic!(
            "expected failure, got frame stamp {} color {:?} depth {:?} info {:?}",
            frame.stamp_ns, frame.color, frame.depth, frame.camera_info
        ),
        Err(f) => f,
    }
}

#[test]
fn match_minimises_whole_set_spread_not_each_input_closest_to_color() {
    let mut src = source(10, 4);
    src.push_color(s(0, "color-0"));
    src.push_depth(s(-5, "depth-m5"));
    src.push_depth(s(6, "depth-6"));
    src.push_camera_info(s(7, "info-7"));

    let frame = src
        .once("req", NOW_NS)
        .expect("set {0, 6, 7} is within tolerance");

    assert_eq!(frame.stamp_ns, 0);
    assert_eq!(frame.depth, Some("depth-6"));
    assert_eq!(frame.camera_info, Some("info-7"));
}

#[test]
fn two_depths_with_same_stamp_pick_the_later_buffered() {
    let mut src = source(10, 4);
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-first"));
    src.push_depth(s(100, "depth-second"));
    src.push_camera_info(s(100, "info-100"));

    assert_eq!(
        src.once("req", NOW_NS).expect("frame").depth,
        Some("depth-second")
    );
}

#[test]
fn two_camera_infos_with_same_stamp_pick_the_later_buffered() {
    let mut src = source(10, 4);
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    src.push_camera_info(s(100, "info-first"));
    src.push_camera_info(s(100, "info-second"));

    assert_eq!(
        src.once("req", NOW_NS).expect("frame").camera_info,
        Some("info-second")
    );
}

#[test]
fn two_colors_with_same_stamp_pick_the_later_buffered() {
    let mut src = source(10, 4);
    src.push_color(s(100, "color-first"));
    src.push_color(s(100, "color-second"));
    src.push_depth(s(100, "depth-100"));
    src.push_camera_info(s(100, "info-100"));

    assert_eq!(
        src.once("req", NOW_NS).expect("frame").color,
        "color-second"
    );
}

#[test]
fn equally_distant_depths_with_equal_spread_pick_the_later_buffered_990_then_1010() {
    let mut src = source(10, 4);
    src.push_color(s(1_000, "color-1000"));
    src.push_depth(s(990, "depth-990"));
    src.push_depth(s(1_010, "depth-1010"));
    src.push_camera_info(s(1_000, "info-1000"));

    assert_eq!(
        src.once("req", NOW_NS).expect("frame").depth,
        Some("depth-1010")
    );
}

#[test]
fn equally_distant_depths_with_equal_spread_pick_the_later_buffered_1010_then_990() {
    let mut src = source(10, 4);
    src.push_color(s(1_000, "color-1000"));
    src.push_depth(s(1_010, "depth-1010"));
    src.push_depth(s(990, "depth-990"));
    src.push_camera_info(s(1_000, "info-1000"));

    assert_eq!(
        src.once("req", NOW_NS).expect("frame").depth,
        Some("depth-990")
    );
}

#[test]
fn best_spread_is_minimum_over_all_colors_when_every_color_exceeds_tolerance() {
    let mut src = source(10, 4);
    src.push_color(s(100, "color-100"));
    src.push_color(s(200, "color-200"));
    src.push_color(s(300, "color-300"));
    src.push_depth(s(120, "depth-120"));
    src.push_camera_info(s(120, "info-120"));

    assert_eq!(
        expect_failure(&mut src),
        Failure::ToleranceExceeded {
            best_spread_ns: 20,
            tolerance_ns: 10
        }
    );
}

#[test]
fn no_input_with_color_and_camera_info_missing_lists_both_and_names_them() {
    let mut src = source(10, 4);
    src.push_depth(s(100, "depth-100"));

    let failure = expect_failure(&mut src);

    assert_eq!(
        failure,
        Failure::NoInput {
            missing: vec![Input::Color, Input::CameraInfo]
        }
    );
    let message = failure.to_string();
    assert!(message.contains("color"), "message lacks color: {message}");
    assert!(
        message.contains("camera_info"),
        "message lacks camera_info: {message}"
    );
}

#[test]
fn negative_stamps_match_within_tolerance() {
    let mut src = source(10, 4);
    src.push_color(s(-1_000, "color-m1000"));
    src.push_depth(s(-1_005, "depth-m1005"));
    src.push_camera_info(s(-995, "info-m995"));

    let frame = src.once("req", NOW_NS).expect("frame");

    assert_eq!(frame.stamp_ns, -1_000);
    assert_eq!(frame.depth, Some("depth-m1005"));
    assert_eq!(frame.camera_info, Some("info-m995"));
}

#[test]
fn spread_between_i64_min_and_i64_max_is_u64_max_without_overflow() {
    let mut src = source(0, 4);
    src.push_color(s(i64::MIN, "color-min"));
    src.push_depth(s(i64::MAX, "depth-max"));
    src.push_camera_info(s(i64::MIN, "info-min"));

    assert_eq!(
        expect_failure(&mut src),
        Failure::ToleranceExceeded {
            best_spread_ns: u64::MAX,
            tolerance_ns: 0
        }
    );
}

#[test]
fn depth_buffer_drops_oldest_beyond_buffer_size() {
    let mut kept = source(0, 3);
    let mut evicted = source(0, 2);
    for src in [&mut kept, &mut evicted] {
        src.push_color(s(100, "color-100"));
        src.push_depth(s(100, "depth-100"));
        src.push_depth(s(200, "depth-200"));
        src.push_depth(s(300, "depth-300"));
        src.push_camera_info(s(100, "info-100"));
    }

    assert_eq!(
        kept.once("req", NOW_NS).expect("depth-100 kept").depth,
        Some("depth-100")
    );
    assert_eq!(
        expect_failure(&mut evicted),
        Failure::ToleranceExceeded {
            best_spread_ns: 100,
            tolerance_ns: 0
        }
    );
}

#[test]
fn camera_info_buffer_drops_oldest_beyond_buffer_size() {
    let mut kept = source(0, 3);
    let mut evicted = source(0, 2);
    for src in [&mut kept, &mut evicted] {
        src.push_color(s(100, "color-100"));
        src.push_depth(s(100, "depth-100"));
        src.push_camera_info(s(100, "info-100"));
        src.push_camera_info(s(200, "info-200"));
        src.push_camera_info(s(300, "info-300"));
    }

    assert_eq!(
        kept.once("req", NOW_NS).expect("info-100 kept").camera_info,
        Some("info-100")
    );
    assert_eq!(
        expect_failure(&mut evicted),
        Failure::ToleranceExceeded {
            best_spread_ns: 100,
            tolerance_ns: 0
        }
    );
}

#[test]
fn buffer_size_one_keeps_only_the_latest_message_per_input() {
    let mut src = source(0, 1);
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    src.push_camera_info(s(100, "info-100"));
    assert_eq!(src.once("req", NOW_NS).expect("frame").color, "color-100");

    src.push_color(s(200, "color-200"));
    assert_eq!(
        expect_failure(&mut src),
        Failure::ToleranceExceeded {
            best_spread_ns: 100,
            tolerance_ns: 0
        }
    );

    src.push_depth(s(200, "depth-200"));
    src.push_camera_info(s(200, "info-200"));
    let frame = src.once("req", NOW_NS).expect("frame");
    assert_eq!(frame.stamp_ns, 200);
    assert_eq!(frame.depth, Some("depth-200"));
    assert_eq!(frame.camera_info, Some("info-200"));
}

#[test]
fn tolerance_exceeded_display_text_is_exact() {
    let failure = Failure::ToleranceExceeded {
        best_spread_ns: 450,
        tolerance_ns: 120,
    };

    assert_eq!(
        failure.to_string(),
        "no timestamp-matched set: best spread 450 ns exceeds tolerance 120 ns"
    );
}

fn optional_source(depth_enabled: bool, camera_info_enabled: bool, buffer_size: usize) -> Source {
    FrameSource::new(Config {
        tolerance_ns: 10,
        buffer_size,
        max_age_ns: 0,
        depth_enabled,
        camera_info_enabled,
    })
    .expect("valid config")
}

#[test]
fn depth_disabled_match_picks_camera_info_closest_to_color() {
    let mut src = optional_source(false, true, 4);
    src.push_color(s(1_000, "color-1000"));
    src.push_depth(s(1_000, "depth-1000"));
    src.push_camera_info(s(1_009, "info-1009"));
    src.push_camera_info(s(997, "info-997"));
    src.push_camera_info(s(1_005, "info-1005"));

    let frame = src.once("req", NOW_NS).expect("frame");

    assert_eq!(frame.depth, None);
    assert_eq!(frame.camera_info, Some("info-997"));
}

#[test]
fn camera_info_disabled_match_picks_depth_closest_to_color() {
    let mut src = optional_source(true, false, 4);
    src.push_color(s(1_000, "color-1000"));
    src.push_camera_info(s(1_000, "info-1000"));
    src.push_depth(s(992, "depth-992"));
    src.push_depth(s(1_004, "depth-1004"));
    src.push_depth(s(1_008, "depth-1008"));

    let frame = src.once("req", NOW_NS).expect("frame");

    assert_eq!(frame.depth, Some("depth-1004"));
    assert_eq!(frame.camera_info, None);
}

#[test]
fn depth_disabled_falls_back_to_older_color_that_has_a_matching_camera_info() {
    let mut src = optional_source(false, true, 4);
    src.push_color(s(100, "color-100"));
    src.push_color(s(500, "color-500"));
    src.push_camera_info(s(105, "info-105"));
    src.push_depth(s(500, "depth-500"));

    let frame = src.once("req", NOW_NS).expect("frame");

    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.color, "color-100");
    assert_eq!(frame.camera_info, Some("info-105"));
}

#[test]
fn camera_info_disabled_falls_back_to_older_color_that_has_a_matching_depth() {
    let mut src = optional_source(true, false, 4);
    src.push_color(s(100, "color-100"));
    src.push_color(s(500, "color-500"));
    src.push_depth(s(95, "depth-95"));
    src.push_camera_info(s(500, "info-500"));

    let frame = src.once("req", NOW_NS).expect("frame");

    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.depth, Some("depth-95"));
}

#[test]
fn color_only_buffer_drops_oldest_color_beyond_buffer_size() {
    let mut src = optional_source(false, false, 1);
    src.push_color(s(300, "color-300"));
    src.push_color(s(100, "color-100"));

    let frame = src.once("req", NOW_NS).expect("frame");

    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.color, "color-100");
}
