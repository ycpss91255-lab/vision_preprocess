use frame_source_core::{Config, ConfigError, Failure, FrameSource, Input, Stamped};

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

fn expect_failure(src: &mut Source, id: &str) -> Failure {
    match src.once(id, NOW_NS) {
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
        max_age_ns: 0,
        depth_enabled: true,
        camera_info_enabled: true,
    });
    assert!(matches!(result, Err(ConfigError::ZeroBufferSize)));
}

#[test]
fn once_with_one_matching_message_per_input_returns_frame_with_request_id_stamp_and_data() {
    let mut src = source(1_000, 4);
    src.push_color(s(5_000, "color-5000"));
    src.push_depth(s(5_000, "depth-5000"));
    src.push_camera_info(s(5_000, "info-5000"));

    let frame = src.once("req-1", NOW_NS).expect("frame");

    assert_eq!(frame.request_id, "req-1");
    assert_eq!(frame.stamp_ns, 5_000);
    assert_eq!(frame.color, "color-5000");
    assert_eq!(frame.depth, Some("depth-5000"));
    assert_eq!(frame.camera_info, Some("info-5000"));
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
    let mut src = source(100, 4);
    src.push_color(s(1_000, "color-1000"));
    src.push_depth(s(1_100, "depth-1100"));
    src.push_camera_info(s(1_050, "info-1050"));

    let frame = src
        .once("req-edge", NOW_NS)
        .expect("boundary spread must be accepted");

    assert_eq!(frame.request_id, "req-edge");
    assert_eq!(frame.stamp_ns, 1_000);
    assert_eq!(frame.depth, Some("depth-1100"));
    assert_eq!(frame.camera_info, Some("info-1050"));
}

#[test]
fn once_with_zero_tolerance_and_identical_stamps_succeeds() {
    let mut src = source(0, 4);
    src.push_color(s(7_000, "color-7000"));
    src.push_depth(s(7_000, "depth-7000"));
    src.push_camera_info(s(7_000, "info-7000"));

    let frame = src.once("req-0", NOW_NS).expect("frame");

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

    let frame = src.once("req-1", NOW_NS).expect("frame");

    assert_eq!(frame.stamp_ns, 300);
    assert_eq!(frame.color, "color-300");
    assert_eq!(frame.depth, Some("depth-300"));
    assert_eq!(frame.camera_info, Some("info-300"));
}

#[test]
fn once_falls_back_to_previous_color_when_newest_color_has_no_matching_depth() {
    let mut src = source(10, 4);
    src.push_color(s(100, "color-100"));
    src.push_color(s(200, "color-200"));
    src.push_depth(s(100, "depth-100"));
    src.push_camera_info(s(100, "info-100"));
    src.push_camera_info(s(200, "info-200"));

    let frame = src.once("req-1", NOW_NS).expect("frame");

    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.color, "color-100");
    assert_eq!(frame.depth, Some("depth-100"));
    assert_eq!(frame.camera_info, Some("info-100"));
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

    let frame = src.once("req-1", NOW_NS).expect("frame");

    assert_eq!(frame.depth, Some("depth-1005"));
    assert_eq!(frame.camera_info, Some("info-998"));
}

#[test]
fn buffer_keeps_only_newest_buffer_size_messages_and_drops_oldest() {
    let mut kept = source(0, 3);
    let mut evicted = source(0, 2);
    for src in [&mut kept, &mut evicted] {
        src.push_color(s(100, "color-100"));
        src.push_color(s(200, "color-200"));
        src.push_color(s(300, "color-300"));
        src.push_depth(s(100, "depth-100"));
        src.push_camera_info(s(100, "info-100"));
    }

    let frame = kept
        .once("req-kept", NOW_NS)
        .expect("color-100 still buffered");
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

fn aged_source(max_age_ns: u64) -> Source {
    FrameSource::new(Config {
        tolerance_ns: 100,
        buffer_size: 4,
        max_age_ns,
        depth_enabled: true,
        camera_info_enabled: true,
    })
    .expect("valid config")
}

fn push_set(src: &mut Source, color_ns: i64, depth_ns: i64, info_ns: i64) {
    src.push_color(s(color_ns, "color"));
    src.push_depth(s(depth_ns, "depth"));
    src.push_camera_info(s(info_ns, "info"));
}

#[test]
fn once_with_zero_max_age_ignores_age_of_an_old_set() {
    let mut src = aged_source(0);
    push_set(&mut src, 1_000, 1_000, 1_000);

    let frame = src
        .once("req-old", i64::MAX)
        .expect("max_age_ns 0 disables the age check");

    assert_eq!(frame.request_id, "req-old");
    assert_eq!(frame.stamp_ns, 1_000);
}

#[test]
fn once_with_set_older_than_max_age_fails_with_stale_age_and_max_age() {
    let mut src = aged_source(500);
    push_set(&mut src, 1_000, 1_000, 1_000);

    let failure = match src.once("req-stale", 1_501) {
        Ok(frame) => panic!("expected stale failure, got frame {}", frame.stamp_ns),
        Err(f) => f,
    };

    assert_eq!(
        failure,
        Failure::Stale {
            age_ns: 501,
            max_age_ns: 500
        }
    );
}

#[test]
fn once_stale_message_states_age_and_max_age() {
    let mut src = aged_source(500);
    push_set(&mut src, 1_000, 1_000, 1_000);

    let message = src
        .once("req-stale", 2_234)
        .expect_err("age 1234 ns > 500 ns")
        .to_string();

    assert!(message.contains("1234"), "message lacks age: {message}");
    assert!(message.contains("500"), "message lacks max age: {message}");
}

#[test]
fn once_with_age_exactly_equal_to_max_age_succeeds() {
    let mut src = aged_source(500);
    push_set(&mut src, 1_000, 1_000, 1_000);

    let frame = src
        .once("req-edge", 1_500)
        .expect("age equal to max_age_ns must be accepted");

    assert_eq!(frame.request_id, "req-edge");
    assert_eq!(frame.stamp_ns, 1_000);
}

#[test]
fn once_with_age_below_max_age_succeeds() {
    let mut src = aged_source(500);
    push_set(&mut src, 1_000, 1_000, 1_000);

    let frame = src.once("req-fresh", 1_200).expect("age 200 ns <= 500 ns");

    assert_eq!(frame.stamp_ns, 1_000);
}

#[test]
fn once_age_is_measured_from_the_color_stamp_of_the_matched_set() {
    let mut src = aged_source(500);
    push_set(&mut src, 1_000, 1_080, 1_060);

    let failure = src
        .once("req-color", 1_520)
        .expect_err("color age 520 ns > 500 ns");

    assert_eq!(
        failure,
        Failure::Stale {
            age_ns: 520,
            max_age_ns: 500
        }
    );
}

#[test]
fn once_with_color_stamp_after_now_is_not_stale() {
    let mut src = aged_source(500);
    push_set(&mut src, 5_000, 5_000, 5_000);

    let frame = src
        .once("req-future", 1_000)
        .expect("a negative age does not exceed max_age_ns");

    assert_eq!(frame.stamp_ns, 5_000);
}

#[test]
fn once_matching_failure_is_reported_before_the_age_check() {
    let mut src = aged_source(500);
    src.push_color(s(1_000, "color"));
    src.push_camera_info(s(1_000, "info"));

    assert_eq!(
        src.once("req-missing", 1_000_000)
            .expect_err("depth missing"),
        Failure::NoInput {
            missing: vec![Input::Depth]
        }
    );
}

#[test]
fn once_age_across_the_full_stamp_range_does_not_overflow() {
    let mut src = aged_source(1);
    push_set(&mut src, i64::MIN, i64::MIN, i64::MIN);

    assert_eq!(
        src.once("req-range", i64::MAX)
            .expect_err("age u64::MAX ns > 1 ns"),
        Failure::Stale {
            age_ns: u64::MAX,
            max_age_ns: 1
        }
    );
}

fn optional_source(depth_enabled: bool, camera_info_enabled: bool, max_age_ns: u64) -> Source {
    FrameSource::new(Config {
        tolerance_ns: 10,
        buffer_size: 4,
        max_age_ns,
        depth_enabled,
        camera_info_enabled,
    })
    .expect("valid config")
}

#[test]
fn once_color_only_returns_frame_from_color_without_depth_and_camera_info() {
    let mut src = optional_source(false, false, 0);
    src.push_color(s(5_000, "color-5000"));

    let frame = src.once("req-1", NOW_NS).expect("color alone forms a set");

    assert_eq!(frame.request_id, "req-1");
    assert_eq!(frame.stamp_ns, 5_000);
    assert_eq!(frame.color, "color-5000");
    assert_eq!(frame.depth, None);
    assert_eq!(frame.camera_info, None);
}

#[test]
fn once_color_only_without_color_fails_with_no_input_listing_only_color() {
    let mut src = optional_source(false, false, 0);

    let failure = expect_failure(&mut src, "req-1");

    assert_eq!(
        failure,
        Failure::NoInput {
            missing: vec![Input::Color]
        }
    );
}

#[test]
fn once_color_only_picks_newest_color() {
    let mut src = optional_source(false, false, 0);
    src.push_color(s(100, "color-100"));
    src.push_color(s(300, "color-300"));
    src.push_color(s(200, "color-200"));

    let frame = src.once("req-1", NOW_NS).expect("frame");

    assert_eq!(frame.stamp_ns, 300);
    assert_eq!(frame.color, "color-300");
}

#[test]
fn once_color_only_ignores_pushed_depth_and_camera_info() {
    let mut src = optional_source(false, false, 0);
    src.push_depth(s(90_000, "depth-90000"));
    src.push_camera_info(s(-90_000, "info-m90000"));
    src.push_color(s(5_000, "color-5000"));

    let frame = src
        .once("req-1", NOW_NS)
        .expect("disabled inputs do not take part");

    assert_eq!(frame.stamp_ns, 5_000);
    assert_eq!(frame.depth, None);
    assert_eq!(frame.camera_info, None);
}

#[test]
fn once_color_only_with_only_disabled_inputs_pushed_fails_with_no_input_listing_only_color() {
    let mut src = optional_source(false, false, 0);
    src.push_depth(s(5_000, "depth-5000"));
    src.push_camera_info(s(5_000, "info-5000"));

    let failure = expect_failure(&mut src, "req-1");

    assert_eq!(
        failure,
        Failure::NoInput {
            missing: vec![Input::Color]
        }
    );
}

#[test]
fn once_color_only_with_color_older_than_max_age_fails_with_stale() {
    let mut src = optional_source(false, false, 500);
    src.push_color(s(1_000, "color-1000"));

    let failure = match src.once("req-stale", 1_501) {
        Ok(frame) => panic!("expected stale failure, got frame {}", frame.stamp_ns),
        Err(f) => f,
    };

    assert_eq!(
        failure,
        Failure::Stale {
            age_ns: 501,
            max_age_ns: 500
        }
    );
}

#[test]
fn once_color_only_with_age_equal_to_max_age_succeeds() {
    let mut src = optional_source(false, false, 500);
    src.push_color(s(1_000, "color-1000"));

    let frame = src
        .once("req-1", 1_500)
        .expect("age equal to max age is fresh");

    assert_eq!(frame.stamp_ns, 1_000);
    assert_eq!(frame.depth, None);
    assert_eq!(frame.camera_info, None);
}

#[test]
fn once_with_depth_disabled_and_nothing_pushed_lists_color_and_camera_info() {
    let mut src = optional_source(false, true, 0);

    let failure = expect_failure(&mut src, "req-1");

    assert_eq!(
        failure,
        Failure::NoInput {
            missing: vec![Input::Color, Input::CameraInfo]
        }
    );
}

#[test]
fn once_with_depth_disabled_and_only_color_and_depth_pushed_lists_only_camera_info() {
    let mut src = optional_source(false, true, 0);
    src.push_color(s(5_000, "color-5000"));
    src.push_depth(s(5_000, "depth-5000"));

    let failure = expect_failure(&mut src, "req-1");

    assert_eq!(
        failure,
        Failure::NoInput {
            missing: vec![Input::CameraInfo]
        }
    );
}

#[test]
fn once_with_depth_disabled_matches_color_and_camera_info_without_depth() {
    let mut src = optional_source(false, true, 0);
    src.push_color(s(5_000, "color-5000"));
    src.push_camera_info(s(5_005, "info-5005"));

    let frame = src.once("req-1", NOW_NS).expect("frame");

    assert_eq!(frame.stamp_ns, 5_000);
    assert_eq!(frame.color, "color-5000");
    assert_eq!(frame.depth, None);
    assert_eq!(frame.camera_info, Some("info-5005"));
}

#[test]
fn once_with_depth_disabled_ignores_pushed_depth_out_of_tolerance() {
    let mut src = optional_source(false, true, 0);
    src.push_color(s(5_000, "color-5000"));
    src.push_depth(s(90_000, "depth-90000"));
    src.push_camera_info(s(5_000, "info-5000"));

    let frame = src
        .once("req-1", NOW_NS)
        .expect("disabled depth does not take part");

    assert_eq!(frame.depth, None);
    assert_eq!(frame.camera_info, Some("info-5000"));
}

#[test]
fn once_with_depth_disabled_spread_counts_only_color_and_camera_info() {
    let mut src = optional_source(false, true, 0);
    src.push_color(s(1_000, "color-1000"));
    src.push_depth(s(0, "depth-0"));
    src.push_camera_info(s(1_050, "info-1050"));

    let failure = expect_failure(&mut src, "req-1");

    assert_eq!(
        failure,
        Failure::ToleranceExceeded {
            best_spread_ns: 50,
            tolerance_ns: 10
        }
    );
}

#[test]
fn once_with_camera_info_disabled_and_nothing_pushed_lists_color_and_depth() {
    let mut src = optional_source(true, false, 0);

    let failure = expect_failure(&mut src, "req-1");

    assert_eq!(
        failure,
        Failure::NoInput {
            missing: vec![Input::Color, Input::Depth]
        }
    );
}

#[test]
fn once_with_camera_info_disabled_and_only_color_and_camera_info_pushed_lists_only_depth() {
    let mut src = optional_source(true, false, 0);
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
fn once_with_camera_info_disabled_matches_color_and_depth_without_camera_info() {
    let mut src = optional_source(true, false, 0);
    src.push_color(s(5_000, "color-5000"));
    src.push_depth(s(4_995, "depth-4995"));

    let frame = src.once("req-1", NOW_NS).expect("frame");

    assert_eq!(frame.stamp_ns, 5_000);
    assert_eq!(frame.color, "color-5000");
    assert_eq!(frame.depth, Some("depth-4995"));
    assert_eq!(frame.camera_info, None);
}

#[test]
fn once_with_camera_info_disabled_ignores_pushed_camera_info_out_of_tolerance() {
    let mut src = optional_source(true, false, 0);
    src.push_color(s(5_000, "color-5000"));
    src.push_depth(s(5_000, "depth-5000"));
    src.push_camera_info(s(90_000, "info-90000"));

    let frame = src
        .once("req-1", NOW_NS)
        .expect("disabled camera_info does not take part");

    assert_eq!(frame.depth, Some("depth-5000"));
    assert_eq!(frame.camera_info, None);
}

#[test]
fn once_with_camera_info_disabled_spread_counts_only_color_and_depth() {
    let mut src = optional_source(true, false, 0);
    src.push_color(s(1_000, "color-1000"));
    src.push_depth(s(1_030, "depth-1030"));
    src.push_camera_info(s(-5_000, "info-m5000"));

    let failure = expect_failure(&mut src, "req-1");

    assert_eq!(
        failure,
        Failure::ToleranceExceeded {
            best_spread_ns: 30,
            tolerance_ns: 10
        }
    );
}

#[test]
fn once_with_depth_disabled_and_set_older_than_max_age_fails_with_stale() {
    let mut src = optional_source(false, true, 500);
    src.push_color(s(1_000, "color-1000"));
    src.push_camera_info(s(1_000, "info-1000"));

    let failure = match src.once("req-stale", 1_501) {
        Ok(frame) => panic!("expected stale failure, got frame {}", frame.stamp_ns),
        Err(f) => f,
    };

    assert_eq!(
        failure,
        Failure::Stale {
            age_ns: 501,
            max_age_ns: 500
        }
    );
}

#[test]
fn once_with_camera_info_disabled_and_set_older_than_max_age_fails_with_stale() {
    let mut src = optional_source(true, false, 500);
    src.push_color(s(1_000, "color-1000"));
    src.push_depth(s(1_000, "depth-1000"));

    let failure = match src.once("req-stale", 1_501) {
        Ok(frame) => panic!("expected stale failure, got frame {}", frame.stamp_ns),
        Err(f) => f,
    };

    assert_eq!(
        failure,
        Failure::Stale {
            age_ns: 501,
            max_age_ns: 500
        }
    );
}
