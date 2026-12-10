use frame_source_core::{Config, FrameSource, Stamped};

type Source = FrameSource<&'static str, &'static str, &'static str>;

const NOW_NS: i64 = 1_000_000;

fn source(tolerance_ns: u64) -> Source {
    FrameSource::new(Config {
        tolerance_ns,
        buffer_size: 8,
        max_age_ns: 0,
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
    assert_eq!(frame.depth, "depth-100");
    assert_eq!(frame.camera_info, "info-100");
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

    src.push_depth(s(100, "depth-100"));
    src.push_camera_info(s(100, "info-100"));
    assert!(src.push_color(s(100, "color-100")).is_none());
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
    assert_eq!(second.depth, "depth-200");
    assert_eq!(second.camera_info, "info-200");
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
    assert_eq!(frame.depth, "depth-105");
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
    assert_eq!(frame.depth, "depth-200");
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
    assert_eq!(frame.camera_info, "info-100b");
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
    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(100, "depth-100")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());
}

#[test]
fn continuous_publishes_regardless_of_max_age() {
    let mut src = FrameSource::new(Config {
        tolerance_ns: 10,
        buffer_size: 8,
        max_age_ns: 1,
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
