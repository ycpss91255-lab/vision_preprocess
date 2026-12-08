//! Matching rules (round-3 contract addendum): whole-set spread, tie-breaks,
//! best_spread_ns, extreme stamps, per-input eviction, failure messages.

use frame_source_core::{Config, Failure, FrameSource, Input, Stamped};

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

fn expect_failure(src: &mut Source) -> Failure {
    match src.once("req") {
        Ok(frame) => panic!(
            "expected failure, got frame stamp {} color {:?} depth {:?} info {:?}",
            frame.stamp_ns, frame.color, frame.depth, frame.camera_info
        ),
        Err(f) => f,
    }
}

// --- whole-set spread, not per-input closest ---

#[test]
fn match_minimises_whole_set_spread_not_each_input_closest_to_color() {
    // depth -5 is closest to color 0, but {0, -5, 7} spreads 12 > 10;
    // {0, 6, 7} spreads 7 <= 10.
    let mut src = source(10, 4);
    src.push_color(s(0, "color-0"));
    src.push_depth(s(-5, "depth-m5"));
    src.push_depth(s(6, "depth-6"));
    src.push_camera_info(s(7, "info-7"));

    let frame = src.once("req").expect("set {0, 6, 7} is within tolerance");

    assert_eq!(frame.stamp_ns, 0);
    assert_eq!(frame.depth, "depth-6");
    assert_eq!(frame.camera_info, "info-7");
}

// --- tie-breaks: the later-buffered message wins ---

#[test]
fn two_depths_with_same_stamp_pick_the_later_buffered() {
    let mut src = source(10, 4);
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-first"));
    src.push_depth(s(100, "depth-second"));
    src.push_camera_info(s(100, "info-100"));

    assert_eq!(src.once("req").expect("frame").depth, "depth-second");
}

#[test]
fn two_camera_infos_with_same_stamp_pick_the_later_buffered() {
    let mut src = source(10, 4);
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    src.push_camera_info(s(100, "info-first"));
    src.push_camera_info(s(100, "info-second"));

    assert_eq!(src.once("req").expect("frame").camera_info, "info-second");
}

#[test]
fn two_colors_with_same_stamp_pick_the_later_buffered() {
    let mut src = source(10, 4);
    src.push_color(s(100, "color-first"));
    src.push_color(s(100, "color-second"));
    src.push_depth(s(100, "depth-100"));
    src.push_camera_info(s(100, "info-100"));

    assert_eq!(src.once("req").expect("frame").color, "color-second");
}

#[test]
fn equally_distant_depths_with_equal_spread_pick_the_later_buffered_990_then_1010() {
    // {1000, 990, 1000} and {1000, 1010, 1000} both spread 10
    let mut src = source(10, 4);
    src.push_color(s(1_000, "color-1000"));
    src.push_depth(s(990, "depth-990"));
    src.push_depth(s(1_010, "depth-1010"));
    src.push_camera_info(s(1_000, "info-1000"));

    assert_eq!(src.once("req").expect("frame").depth, "depth-1010");
}

#[test]
fn equally_distant_depths_with_equal_spread_pick_the_later_buffered_1010_then_990() {
    let mut src = source(10, 4);
    src.push_color(s(1_000, "color-1000"));
    src.push_depth(s(1_010, "depth-1010"));
    src.push_depth(s(990, "depth-990"));
    src.push_camera_info(s(1_000, "info-1000"));

    assert_eq!(src.once("req").expect("frame").depth, "depth-990");
}

// --- best_spread_ns ---

#[test]
fn best_spread_is_minimum_over_all_colors_when_every_color_exceeds_tolerance() {
    // depth/info at 120: color 300 -> 180, color 200 -> 80, color 100 -> 20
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

// --- NoInput with two missing ---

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

// --- extreme stamps ---

#[test]
fn negative_stamps_match_within_tolerance() {
    // {-1000, -1005, -995} spreads 10
    let mut src = source(10, 4);
    src.push_color(s(-1_000, "color-m1000"));
    src.push_depth(s(-1_005, "depth-m1005"));
    src.push_camera_info(s(-995, "info-m995"));

    let frame = src.once("req").expect("frame");

    assert_eq!(frame.stamp_ns, -1_000);
    assert_eq!(frame.depth, "depth-m1005");
    assert_eq!(frame.camera_info, "info-m995");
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

// --- per-input eviction ---

#[test]
fn depth_buffer_drops_oldest_beyond_buffer_size() {
    // Only depth-100 matches (tolerance 0). Kept with size 3, evicted with size 2
    // -> closest remaining depth-200, spread 100.
    let mut kept = source(0, 3);
    let mut evicted = source(0, 2);
    for src in [&mut kept, &mut evicted] {
        src.push_color(s(100, "color-100"));
        src.push_depth(s(100, "depth-100"));
        src.push_depth(s(200, "depth-200"));
        src.push_depth(s(300, "depth-300"));
        src.push_camera_info(s(100, "info-100"));
    }

    assert_eq!(kept.once("req").expect("depth-100 kept").depth, "depth-100");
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
        kept.once("req").expect("info-100 kept").camera_info,
        "info-100"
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
    assert_eq!(src.once("req").expect("frame").color, "color-100");

    // color-100 replaced by color-200; depth/info still at 100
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
    let frame = src.once("req").expect("frame");
    assert_eq!(frame.stamp_ns, 200);
    assert_eq!(frame.depth, "depth-200");
    assert_eq!(frame.camera_info, "info-200");
}

// --- Display text ---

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
