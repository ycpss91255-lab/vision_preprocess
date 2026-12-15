use frame_source_core::{Backstep, Config, Frame, FrameSource, Stamped};

type Source = FrameSource<&'static str, &'static str, &'static str>;

const NOW_NS: i64 = 1_000_000;

fn source(tolerance_ns: u64) -> Source {
    FrameSource::new(Config {
        tolerance_ns,
        buffer_size: 8,
        max_age_ns: 0,
        depth_enabled: true,
        camera_info_enabled: true,
    })
    .expect("valid config")
}

fn s<T>(stamp_ns: i64, data: T) -> Stamped<T> {
    Stamped { stamp_ns, data }
}

#[test]
fn continuous_push_completing_a_set_returns_frame_with_start_request_id() {
    let mut src = source(10);
    src.start_continuous("cont");

    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(100, "depth-100")).is_none());
    let frame = src
        .push_camera_info(s(100, "info-100"))
        .expect("completing push publishes");

    assert_eq!(frame.request_id, "cont");
    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.color, "color-100");
    assert_eq!(frame.depth, Some("depth-100"));
    assert_eq!(frame.camera_info, Some("info-100"));
}

#[test]
fn continuous_push_before_set_is_complete_returns_none() {
    let mut src = source(10);
    src.start_continuous("cont");

    assert!(src.push_depth(s(100, "depth-100")).is_none());
    assert!(src.push_color(s(100, "color-100")).is_none());
}

#[test]
fn continuous_completing_push_may_be_any_input() {
    let mut src = source(10);
    src.start_continuous("cont");

    assert!(src.push_depth(s(100, "depth-100")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());
    let frame = src.push_color(s(100, "color-100")).expect("publishes");

    assert_eq!(frame.request_id, "cont");
    assert_eq!(frame.color, "color-100");
}

#[test]
fn continuous_does_not_republish_same_set_when_more_depth_or_info_arrives() {
    let mut src = source(10);
    src.start_continuous("cont");
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    assert!(src.push_camera_info(s(100, "info-100")).is_some());

    assert!(src.push_depth(s(100, "depth-100b")).is_none());
    assert!(src.push_depth(s(95, "depth-95")).is_none());
    assert!(src.push_camera_info(s(100, "info-100b")).is_none());
    assert!(src.push_camera_info(s(92, "info-92")).is_none());
}

#[test]
fn continuous_does_not_republish_when_older_color_arrives() {
    let mut src = source(10);
    src.start_continuous("cont");
    src.push_color(s(200, "color-200"));
    src.push_depth(s(200, "depth-200"));
    assert!(src.push_camera_info(s(200, "info-200")).is_some());

    src.push_depth(s(190, "depth-190"));
    src.push_camera_info(s(190, "info-190"));
    assert!(src.push_color(s(190, "color-190")).is_none());
}

#[test]
fn continuous_publishes_newer_color_set_with_same_request_id() {
    let mut src = source(10);
    src.start_continuous("cont");
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    let first = src.push_camera_info(s(100, "info-100")).expect("first set");

    assert!(src.push_color(s(200, "color-200")).is_none());
    assert!(src.push_depth(s(200, "depth-200")).is_none());
    let second = src
        .push_camera_info(s(200, "info-200"))
        .expect("second set");

    assert_eq!(first.request_id, "cont");
    assert_eq!(second.request_id, "cont");
    assert_eq!(second.stamp_ns, 200);
    assert_eq!(second.color, "color-200");
    assert_eq!(second.depth, Some("depth-200"));
    assert_eq!(second.camera_info, Some("info-200"));
}

#[test]
fn continuous_does_not_publish_set_whose_spread_exceeds_tolerance() {
    let mut src = source(10);
    src.start_continuous("cont");

    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(500, "depth-500")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());
}

#[test]
fn push_after_stop_returns_none() {
    let mut src = source(10);
    src.start_continuous("cont");
    src.stop();

    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(100, "depth-100")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());
}

#[test]
fn start_continuous_after_stop_publishes_with_new_request_id() {
    let mut src = source(10);
    src.start_continuous("cont");
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    assert!(src.push_camera_info(s(100, "info-100")).is_some());
    src.stop();

    src.start_continuous("again");
    src.push_color(s(200, "color-200"));
    src.push_depth(s(200, "depth-200"));
    let frame = src
        .push_camera_info(s(200, "info-200"))
        .expect("publishes after restart");

    assert_eq!(frame.request_id, "again");
    assert_eq!(frame.stamp_ns, 200);
}

#[test]
fn start_continuous_again_without_stop_switches_to_new_request_id() {
    let mut src = source(10);
    src.start_continuous("cont");
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    let first = src.push_camera_info(s(100, "info-100")).expect("first set");
    assert_eq!(first.request_id, "cont");

    src.start_continuous("switched");
    src.push_color(s(200, "color-200"));
    src.push_depth(s(200, "depth-200"));
    let second = src
        .push_camera_info(s(200, "info-200"))
        .expect("publishes after id switch");

    assert_eq!(second.request_id, "switched");
    assert_eq!(second.stamp_ns, 200);
}

#[test]
fn once_during_continuous_uses_its_own_id_and_continuous_keeps_its_id() {
    let mut src = source(10);
    src.start_continuous("cont");
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    let first = src.push_camera_info(s(100, "info-100")).expect("first set");
    assert_eq!(first.request_id, "cont");

    let once = src.once("req-x", NOW_NS).expect("once still works");
    assert_eq!(once.request_id, "req-x");
    assert_eq!(once.stamp_ns, 100);

    src.push_color(s(200, "color-200"));
    src.push_depth(s(200, "depth-200"));
    let second = src
        .push_camera_info(s(200, "info-200"))
        .expect("continuous unaffected by once");
    assert_eq!(second.request_id, "cont");
}

#[test]
fn continuous_publishes_when_a_depth_within_tolerance_arrives_after_an_out_of_tolerance_one() {
    let mut src = source(10);
    src.start_continuous("cont");
    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(500, "depth-500")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());

    let frame = src
        .push_depth(s(105, "depth-105"))
        .expect("set {100, 105, 100} now within tolerance");

    assert_eq!(frame.request_id, "cont");
    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.depth, Some("depth-105"));
}

#[test]
fn continuous_push_completing_two_sets_at_once_publishes_only_the_newest() {
    let mut src = source(50);
    src.start_continuous("cont");
    src.push_color(s(100, "color-100"));
    src.push_color(s(200, "color-200"));
    src.push_depth(s(100, "depth-100"));
    assert!(src.push_depth(s(200, "depth-200")).is_none());

    let frame = src
        .push_camera_info(s(150, "info-150"))
        .expect("newest set");

    assert_eq!(frame.request_id, "cont");
    assert_eq!(frame.stamp_ns, 200);
    assert_eq!(frame.color, "color-200");
    assert_eq!(frame.depth, Some("depth-200"));
    assert!(src.push_depth(s(99, "depth-99")).is_none());
}

#[test]
fn set_buffered_before_start_is_published_on_first_push_after_start() {
    let mut src = source(10);
    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(100, "depth-100")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());

    src.start_continuous("cont");
    let frame = src
        .push_camera_info(s(100, "info-100b"))
        .expect("already-buffered set published on first push");

    assert_eq!(frame.request_id, "cont");
    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.camera_info, Some("info-100b"));
}

#[test]
fn restart_after_stop_does_not_publish_set_with_older_color_stamp() {
    let mut src = source(10);
    src.start_continuous("cont");
    src.push_color(s(200, "color-200"));
    src.push_depth(s(200, "depth-200"));
    assert!(src.push_camera_info(s(200, "info-200")).is_some());
    src.stop();

    src.start_continuous("again");
    assert!(src.push_color(s(195, "color-195")).is_none());
    assert!(src.push_depth(s(195, "depth-195")).is_none());
    assert!(src.push_camera_info(s(195, "info-195")).is_none());
}

fn publish_set(src: &mut Source, stamp_ns: i64) {
    src.push_color(s(stamp_ns, "color"));
    src.push_depth(s(stamp_ns, "depth"));
    assert!(
        src.push_camera_info(s(stamp_ns, "info")).is_some(),
        "set at {stamp_ns} published"
    );
}

#[test]
fn backstep_beyond_tolerance_publishes_the_older_set() {
    let mut src = source(10);
    src.start_continuous("cont");
    publish_set(&mut src, 200);

    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(100, "depth-100")).is_none());
    let frame = src
        .push_camera_info(s(100, "info-100"))
        .expect("set after a backstep is published");

    assert_eq!(frame.request_id, "cont");
    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.color, "color-100");
    assert_eq!(frame.depth, Some("depth-100"));
    assert_eq!(frame.camera_info, Some("info-100"));
}

#[test]
fn backstep_beyond_tolerance_is_reported_once_with_both_stamps() {
    let mut src = source(10);
    src.start_continuous("cont");
    publish_set(&mut src, 200);
    assert_eq!(src.take_backstep(), None);

    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    assert!(src.push_camera_info(s(100, "info-100")).is_some());

    assert_eq!(
        src.take_backstep(),
        Some(Backstep {
            previous_ns: 200,
            current_ns: 100,
        })
    );
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn backstep_of_one_past_tolerance_is_published_and_reported() {
    let mut src = source(10);
    src.start_continuous("cont");
    publish_set(&mut src, 200);

    src.push_color(s(189, "color-189"));
    src.push_depth(s(189, "depth-189"));
    let frame = src
        .push_camera_info(s(189, "info-189"))
        .expect("11 ns back exceeds tolerance 10 ns");

    assert_eq!(frame.stamp_ns, 189);
    assert_eq!(
        src.take_backstep(),
        Some(Backstep {
            previous_ns: 200,
            current_ns: 189,
        })
    );
}

fn continuous_at_200() -> Source {
    let mut src = source(10);
    src.start_continuous("cont");
    publish_set(&mut src, 200);
    src
}

fn assert_color_backstep(src: &mut Source, stamp_ns: i64) {
    assert_eq!(stamp_ns, 189);
    assert_eq!(
        src.take_backstep(),
        Some(Backstep {
            previous_ns: 200,
            current_ns: 189,
        })
    );
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn backstep_threshold_applies_only_to_color() {
    let mut src = continuous_at_200();
    assert!(src.push_color(s(190, "color-190")).is_none());
    assert!(src.push_depth(s(189, "depth-189")).is_none());
    assert!(src.push_camera_info(s(189, "info-189")).is_none());
    assert_eq!(src.take_backstep(), None);

    let mut src = continuous_at_200();
    assert!(src.push_color(s(189, "color-189")).is_none());
    assert!(src.push_depth(s(190, "depth-190")).is_none());
    let frame = src
        .push_camera_info(s(190, "info-190"))
        .expect("publish 189/190/190");

    assert_eq!(frame.depth, Some("depth-190"));
    assert_eq!(frame.camera_info, Some("info-190"));
    assert_color_backstep(&mut src, frame.stamp_ns);
}

#[test]
fn color_backstep_with_both_other_inputs_within_tolerance_resets_base() {
    let mut src = continuous_at_200();
    assert!(src.push_color(s(189, "color-189")).is_none());
    assert!(src.push_depth(s(191, "depth-191")).is_none());
    let frame = src
        .push_camera_info(s(191, "info-191"))
        .expect("publish 189/191/191");

    assert_color_backstep(&mut src, frame.stamp_ns);
    publish_set(&mut src, 190);
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn color_backstep_with_depth_first() {
    let mut src = continuous_at_200();
    assert!(src.push_depth(s(190, "depth-190")).is_none());
    assert!(src.push_color(s(189, "color-189")).is_none());
    let frame = src
        .push_camera_info(s(190, "info-190"))
        .expect("publish 189/190/190 with depth first");

    assert_color_backstep(&mut src, frame.stamp_ns);
}

#[test]
fn color_backstep_with_camera_info_first() {
    let mut src = continuous_at_200();
    assert!(src.push_camera_info(s(191, "info-191")).is_none());
    assert!(src.push_depth(s(191, "depth-191")).is_none());
    let frame = src
        .push_color(s(189, "color-189"))
        .expect("publish 189/191/191 with camera info first");

    assert_color_backstep(&mut src, frame.stamp_ns);
}

#[test]
fn color_backstep_with_depth_disabled_and_camera_info_within_tolerance() {
    let mut src = optional_source(false, true);
    src.start_continuous("cont");
    src.push_color(s(200, "color-200"));
    assert!(src.push_camera_info(s(200, "info-200")).is_some());

    assert!(src.push_color(s(189, "color-189")).is_none());
    let frame = src
        .push_camera_info(s(191, "info-191"))
        .expect("publish 189/191 without depth");

    assert_eq!(frame.depth, None);
    assert_eq!(frame.camera_info, Some("info-191"));
    assert_color_backstep(&mut src, frame.stamp_ns);
}

#[test]
fn color_backstep_with_camera_info_disabled_and_depth_within_tolerance() {
    let mut src = optional_source(true, false);
    src.start_continuous("cont");
    src.push_color(s(200, "color-200"));
    assert!(src.push_depth(s(200, "depth-200")).is_some());

    assert!(src.push_depth(s(191, "depth-191")).is_none());
    let frame = src
        .push_color(s(189, "color-189"))
        .expect("publish 189/191 without camera info");

    assert_eq!(frame.depth, Some("depth-191"));
    assert_eq!(frame.camera_info, None);
    assert_color_backstep(&mut src, frame.stamp_ns);
}

#[test]
fn backstep_equal_to_tolerance_is_dropped_and_not_reported() {
    let mut src = source(10);
    src.start_continuous("cont");
    publish_set(&mut src, 200);

    assert!(src.push_color(s(190, "color-190")).is_none());
    assert!(src.push_depth(s(190, "depth-190")).is_none());
    assert!(src.push_camera_info(s(190, "info-190")).is_none());
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn backstep_within_tolerance_is_dropped_and_not_reported() {
    let mut src = source(10);
    src.start_continuous("cont");
    publish_set(&mut src, 200);

    assert!(src.push_color(s(195, "color-195")).is_none());
    assert!(src.push_depth(s(195, "depth-195")).is_none());
    assert!(src.push_camera_info(s(195, "info-195")).is_none());
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn after_backstep_newer_sets_publish_from_the_new_base() {
    let mut src = source(10);
    src.start_continuous("cont");
    publish_set(&mut src, 200);
    publish_set(&mut src, 100);
    assert!(src.take_backstep().is_some());

    assert!(src.push_color(s(110, "color-110")).is_none());
    assert!(src.push_depth(s(110, "depth-110")).is_none());
    let frame = src
        .push_camera_info(s(110, "info-110"))
        .expect("newer than the new base");

    assert_eq!(frame.request_id, "cont");
    assert_eq!(frame.stamp_ns, 110);
    assert_eq!(frame.color, "color-110");
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn after_backstep_sets_within_tolerance_of_the_new_base_are_dropped() {
    let mut src = source(10);
    src.start_continuous("cont");
    publish_set(&mut src, 200);
    publish_set(&mut src, 100);
    assert!(src.take_backstep().is_some());

    assert!(src.push_color(s(95, "color-95")).is_none());
    assert!(src.push_depth(s(95, "depth-95")).is_none());
    assert!(src.push_camera_info(s(95, "info-95")).is_none());
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn normal_publishes_report_no_backstep() {
    let mut src = source(10);
    src.start_continuous("cont");
    publish_set(&mut src, 100);
    assert_eq!(src.take_backstep(), None);
    publish_set(&mut src, 200);
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn restart_after_stop_publishes_set_beyond_tolerance_behind_with_new_id() {
    let mut src = source(10);
    src.start_continuous("cont");
    publish_set(&mut src, 200);
    src.stop();

    src.start_continuous("again");
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    let frame = src
        .push_camera_info(s(100, "info-100"))
        .expect("backstep after restart is published");

    assert_eq!(frame.request_id, "again");
    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(
        src.take_backstep(),
        Some(Backstep {
            previous_ns: 200,
            current_ns: 100,
        })
    );
}

#[test]
fn older_sets_without_continuous_report_no_backstep() {
    let mut src = source(10);
    src.push_color(s(200, "color-200"));
    src.push_depth(s(200, "depth-200"));
    src.push_camera_info(s(200, "info-200"));
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    src.push_camera_info(s(100, "info-100"));

    assert_eq!(src.take_backstep(), None);
    assert_eq!(src.once("r1", NOW_NS).expect("matched").stamp_ns, 200);
}

fn with_buffer(tolerance_ns: u64, buffer_size: usize) -> Source {
    FrameSource::new(Config {
        tolerance_ns,
        buffer_size,
        max_age_ns: 0,
        depth_enabled: true,
        camera_info_enabled: true,
    })
    .expect("valid config")
}

fn feed_late_depth_then_newer_depths(src: &mut Source) {
    src.push_color(s(100, "color-100"));
    src.push_camera_info(s(100, "info-100"));
    src.push_color(s(200, "color-200"));
    src.push_depth(s(200, "depth-200"));
    src.push_camera_info(s(200, "info-200"));
    src.push_depth(s(100, "depth-100"));
    src.push_depth(s(300, "depth-300"));
    src.push_depth(s(301, "depth-301"));
}

#[test]
fn continuous_publishes_do_not_change_once_falling_back_to_an_older_color() {
    let mut idle = with_buffer(10, 3);
    feed_late_depth_then_newer_depths(&mut idle);

    let mut running = with_buffer(10, 3);
    running.start_continuous("cont");
    feed_late_depth_then_newer_depths(&mut running);

    let expected = idle
        .once("r1", NOW_NS)
        .expect("older color 100 still matches");
    assert_eq!(expected.stamp_ns, 100);
    assert_eq!(running.once("r1", NOW_NS), Ok(expected));
    assert_eq!(running.take_backstep(), None);
}

#[test]
fn sets_buffered_before_a_publish_do_not_count_as_a_backstep() {
    let mut src = source(10);
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    src.push_camera_info(s(100, "info-100"));
    src.push_color(s(200, "color-200"));
    src.push_depth(s(200, "depth-200"));
    src.push_camera_info(s(200, "info-200"));
    src.start_continuous("cont");

    let frame = src.push_depth(s(200, "depth-200b")).expect("newest set");
    assert_eq!(frame.stamp_ns, 200);
    assert!(src.push_depth(s(201, "depth-201")).is_none());
    assert!(src.push_camera_info(s(201, "info-201")).is_none());
    assert_eq!(src.take_backstep(), None);
    assert_eq!(src.once("r1", NOW_NS).expect("matched").stamp_ns, 200);
}

#[test]
fn continuous_publishes_regardless_of_max_age() {
    let mut src = FrameSource::new(Config {
        tolerance_ns: 10,
        buffer_size: 8,
        max_age_ns: 1,
        depth_enabled: true,
        camera_info_enabled: true,
    })
    .expect("valid config");
    src.start_continuous("cont");
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));

    let frame = src
        .push_camera_info(s(100, "info-100"))
        .expect("continuous has no age check");

    assert_eq!(frame.request_id, "cont");
    assert_eq!(frame.stamp_ns, 100);
}

fn optional_source(depth_enabled: bool, camera_info_enabled: bool) -> Source {
    FrameSource::new(Config {
        tolerance_ns: 10,
        buffer_size: 8,
        max_age_ns: 0,
        depth_enabled,
        camera_info_enabled,
    })
    .expect("valid config")
}

#[test]
fn color_only_continuous_publishes_on_each_color_push() {
    let mut src = optional_source(false, false);
    src.start_continuous("cont");

    let frame = src
        .push_color(s(100, "color-100"))
        .expect("color alone publishes");

    assert_eq!(frame.request_id, "cont");
    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.color, "color-100");
    assert_eq!(frame.depth, None);
    assert_eq!(frame.camera_info, None);

    let second = src
        .push_color(s(200, "color-200"))
        .expect("newer color publishes");

    assert_eq!(second.stamp_ns, 200);
    assert_eq!(second.color, "color-200");
}

#[test]
fn color_only_continuous_pushes_of_disabled_inputs_publish_nothing() {
    let mut src = optional_source(false, false);
    src.start_continuous("cont");

    assert!(src.push_depth(s(100, "depth-100")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());
    assert!(src.push_color(s(100, "color-100")).is_some());
    assert!(src.push_depth(s(200, "depth-200")).is_none());
    assert!(src.push_camera_info(s(300, "info-300")).is_none());
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn color_only_continuous_does_not_republish_older_color_within_tolerance() {
    let mut src = optional_source(false, false);
    src.start_continuous("cont");
    assert!(src.push_color(s(200, "color-200")).is_some());

    assert!(src.push_color(s(195, "color-195")).is_none());
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn color_only_backstep_beyond_tolerance_publishes_and_reports_it() {
    let mut src = optional_source(false, false);
    src.start_continuous("cont");
    assert!(src.push_color(s(200, "color-200")).is_some());

    let frame = src
        .push_color(s(100, "color-100"))
        .expect("color after a backstep is published");

    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.color, "color-100");
    assert_eq!(frame.depth, None);
    assert_eq!(frame.camera_info, None);
    assert_eq!(
        src.take_backstep(),
        Some(Backstep {
            previous_ns: 200,
            current_ns: 100
        })
    );
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn color_only_after_backstep_newer_colors_publish_from_the_new_base() {
    let mut src = optional_source(false, false);
    src.start_continuous("cont");
    assert!(src.push_color(s(200, "color-200")).is_some());
    assert!(src.push_color(s(100, "color-100")).is_some());
    src.take_backstep();

    let frame = src
        .push_color(s(150, "color-150"))
        .expect("newer than new base");

    assert_eq!(frame.stamp_ns, 150);
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn color_only_continuous_publishes_regardless_of_max_age() {
    let mut src: Source = FrameSource::new(Config {
        tolerance_ns: 10,
        buffer_size: 8,
        max_age_ns: 1,
        depth_enabled: false,
        camera_info_enabled: false,
    })
    .expect("valid config");
    src.start_continuous("cont");

    let frame = src
        .push_color(s(100, "color-100"))
        .expect("continuous has no age check");

    assert_eq!(frame.stamp_ns, 100);
}

#[test]
fn depth_disabled_continuous_publishes_when_color_and_camera_info_complete_a_set() {
    let mut src = optional_source(false, true);
    src.start_continuous("cont");

    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(100, "depth-100")).is_none());
    let frame = src
        .push_camera_info(s(100, "info-100"))
        .expect("completing push publishes");

    assert_eq!(frame.request_id, "cont");
    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.depth, None);
    assert_eq!(frame.camera_info, Some("info-100"));
}

#[test]
fn depth_disabled_continuous_depth_push_publishes_nothing() {
    let mut src = optional_source(false, true);
    src.start_continuous("cont");
    src.push_color(s(100, "color-100"));
    assert!(src.push_camera_info(s(100, "info-100")).is_some());

    assert!(src.push_depth(s(200, "depth-200")).is_none());
    assert!(src.push_depth(s(-500, "depth-m500")).is_none());
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn depth_disabled_backstep_beyond_tolerance_publishes_and_reports_it() {
    let mut src = optional_source(false, true);
    src.start_continuous("cont");
    src.push_color(s(200, "color-200"));
    assert!(src.push_camera_info(s(200, "info-200")).is_some());

    assert!(src.push_color(s(100, "color-100")).is_none());
    let frame = src
        .push_camera_info(s(100, "info-100"))
        .expect("set after a backstep is published");

    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.depth, None);
    assert_eq!(frame.camera_info, Some("info-100"));
    assert_eq!(
        src.take_backstep(),
        Some(Backstep {
            previous_ns: 200,
            current_ns: 100
        })
    );
}

#[test]
fn camera_info_disabled_continuous_publishes_when_color_and_depth_complete_a_set() {
    let mut src = optional_source(true, false);
    src.start_continuous("cont");

    assert!(src.push_camera_info(s(100, "info-100")).is_none());
    assert!(src.push_color(s(100, "color-100")).is_none());
    let frame = src
        .push_depth(s(100, "depth-100"))
        .expect("completing push publishes");

    assert_eq!(frame.request_id, "cont");
    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.depth, Some("depth-100"));
    assert_eq!(frame.camera_info, None);
}

#[test]
fn camera_info_disabled_continuous_camera_info_push_publishes_nothing() {
    let mut src = optional_source(true, false);
    src.start_continuous("cont");
    src.push_color(s(100, "color-100"));
    assert!(src.push_depth(s(100, "depth-100")).is_some());

    assert!(src.push_camera_info(s(200, "info-200")).is_none());
    assert!(src.push_camera_info(s(-500, "info-m500")).is_none());
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn camera_info_disabled_backstep_beyond_tolerance_publishes_and_reports_it() {
    let mut src = optional_source(true, false);
    src.start_continuous("cont");
    src.push_color(s(200, "color-200"));
    assert!(src.push_depth(s(200, "depth-200")).is_some());

    assert!(src.push_color(s(100, "color-100")).is_none());
    let frame = src
        .push_depth(s(100, "depth-100"))
        .expect("set after a backstep is published");

    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.depth, Some("depth-100"));
    assert_eq!(frame.camera_info, None);
    assert_eq!(
        src.take_backstep(),
        Some(Backstep {
            previous_ns: 200,
            current_ns: 100
        })
    );
}

#[test]
fn color_only_disabled_pushes_after_start_do_not_publish_a_set_buffered_before_start() {
    let mut src = optional_source(false, false);
    assert!(src.push_color(s(100, "color-100")).is_none());
    src.start_continuous("cont");

    assert!(src.push_depth(s(100, "depth-100")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());
    let frame = src
        .push_color(s(100, "color-100b"))
        .expect("color push publishes");
    assert_eq!(frame.color, "color-100b");
}

#[test]
fn depth_disabled_push_after_start_does_not_publish_a_set_buffered_before_start() {
    let mut src = optional_source(false, true);
    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());
    src.start_continuous("cont");

    assert!(src.push_depth(s(100, "depth-100")).is_none());
}

#[test]
fn camera_info_disabled_push_after_start_does_not_publish_a_set_buffered_before_start() {
    let mut src = optional_source(true, false);
    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(100, "depth-100")).is_none());
    src.start_continuous("cont");

    assert!(src.push_camera_info(s(100, "info-100")).is_none());
}

type TestFrame = Frame<&'static str, &'static str, &'static str>;
type Push = fn(&mut Source, Stamped<&'static str>) -> Option<TestFrame>;

fn check_backstep_window(push_first: Push, push_last: Push, newer: i64) {
    let mut src = with_buffer(10, 10);
    src.start_continuous("stream");
    publish_set(&mut src, 2000);

    assert_eq!(push_first(&mut src, s(1000, "old")), None);
    for stamp in 2001..=2000 + newer {
        assert_eq!(push_first(&mut src, s(stamp, "queued")), None);
    }
    assert_eq!(src.push_color(s(1000, "old")), None);
    let frame = push_last(&mut src, s(1000, "old"));
    if newer < 10 {
        let frame = frame.expect("oldest retained input completes the backstep");
        assert_eq!(frame.stamp_ns, 1000);
        assert_eq!(frame.depth, Some("old"));
        assert_eq!(frame.camera_info, Some("old"));
        assert_eq!(
            src.take_backstep(),
            Some(Backstep {
                previous_ns: 2000,
                current_ns: 1000,
            })
        );
        return;
    }

    assert_eq!((frame, src.take_backstep()), (None, None));
    assert_eq!(src.push_color(s(2011, "new")), None);
    let frame = push_last(&mut src, s(2011, "new")).expect("queued input completes the new set");
    assert_eq!(frame.stamp_ns, 2011);
    assert_eq!(frame.request_id, "stream");
    assert_eq!(src.take_backstep(), None);
}

#[test]
fn backstep_retains_depth_after_nine_newer_messages() {
    check_backstep_window(Source::push_depth, Source::push_camera_info, 9);
}

#[test]
fn backstep_evicts_depth_after_ten_newer_messages() {
    check_backstep_window(Source::push_depth, Source::push_camera_info, 10);
}

#[test]
fn backstep_rejects_depth_after_eleven_newer_messages() {
    check_backstep_window(Source::push_depth, Source::push_camera_info, 11);
}

#[test]
fn backstep_retains_camera_info_after_nine_newer_messages() {
    check_backstep_window(Source::push_camera_info, Source::push_depth, 9);
}

#[test]
fn backstep_evicts_camera_info_after_ten_newer_messages() {
    check_backstep_window(Source::push_camera_info, Source::push_depth, 10);
}

#[test]
fn backstep_rejects_camera_info_after_eleven_newer_messages() {
    check_backstep_window(Source::push_camera_info, Source::push_depth, 11);
}

#[test]
fn backstep_evicts_color_after_ten_repeated_base_stamps() {
    let mut src = with_buffer(10, 10);
    src.start_continuous("stream");
    publish_set(&mut src, 2000);
    assert_eq!(src.push_color(s(1000, "old")), None);
    for _ in 0..10 {
        assert_eq!(src.push_color(s(2000, "repeat")), None);
    }
    assert_eq!(src.push_depth(s(1000, "old")), None);
    let frame = src.push_camera_info(s(1000, "old"));
    assert_eq!((frame, src.take_backstep()), (None, None));
}
