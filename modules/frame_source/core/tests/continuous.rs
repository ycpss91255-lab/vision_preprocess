//! CONTINUOUS-mode behaviour of `FrameSource`, exercised through the public API only.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use frame_source_core::{Config, FrameSource, Stamped};

type Source = FrameSource<&'static str, &'static str, &'static str>;

fn source(tolerance_ns: u64) -> Source {
    FrameSource::new(Config {
        tolerance_ns,
        buffer_size: 8,
    })
    .expect("valid config")
}

fn s<T>(stamp_ns: i64, data: T) -> Stamped<T> {
    Stamped { stamp_ns, data }
}

/// Number of times an id generator has been called.
#[derive(Clone)]
struct Calls(Arc<AtomicU32>);

impl Calls {
    fn get(&self) -> u32 {
        self.0.load(Ordering::SeqCst)
    }
}

/// Send id generator producing `<prefix>-1`, `<prefix>-2`, …, plus its call count.
fn counter(prefix: &'static str) -> (Box<dyn FnMut() -> String + Send>, Calls) {
    let calls = Calls(Arc::new(AtomicU32::new(0)));
    let c = calls.clone();
    let gen = Box::new(move || {
        let n = c.0.fetch_add(1, Ordering::SeqCst) + 1;
        format!("{prefix}-{n}")
    });
    (gen, calls)
}

#[test]
fn continuous_push_completing_a_set_returns_frame_with_first_generated_id() {
    let mut src = source(10);
    let (gen, calls) = counter("cont");
    src.start_continuous(gen);

    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(100, "depth-100")).is_none());
    let frame = src
        .push_camera_info(s(100, "info-100"))
        .expect("completing push publishes");

    assert_eq!(frame.request_id, "cont-1");
    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.color, "color-100");
    assert_eq!(frame.depth, "depth-100");
    assert_eq!(frame.camera_info, "info-100");
    assert_eq!(calls.get(), 1);
}

#[test]
fn continuous_push_before_set_is_complete_returns_none_and_does_not_call_id_gen() {
    let mut src = source(10);
    let (gen, calls) = counter("cont");
    src.start_continuous(gen);

    assert!(src.push_depth(s(100, "depth-100")).is_none());
    assert!(src.push_color(s(100, "color-100")).is_none());

    assert_eq!(calls.get(), 0);
}

#[test]
fn continuous_completing_push_may_be_any_input() {
    // color arrives last here
    let mut src = source(10);
    let (gen, _calls) = counter("cont");
    src.start_continuous(gen);

    assert!(src.push_depth(s(100, "depth-100")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());
    let frame = src.push_color(s(100, "color-100")).expect("publishes");

    assert_eq!(frame.request_id, "cont-1");
    assert_eq!(frame.color, "color-100");
}

#[test]
fn continuous_does_not_republish_same_set_when_more_depth_or_info_arrives() {
    let mut src = source(10);
    let (gen, calls) = counter("cont");
    src.start_continuous(gen);
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    assert!(src.push_camera_info(s(100, "info-100")).is_some());

    // same color stamp, closer/equal or older depth & info: no new set
    assert!(src.push_depth(s(100, "depth-100b")).is_none());
    assert!(src.push_depth(s(95, "depth-95")).is_none());
    assert!(src.push_camera_info(s(100, "info-100b")).is_none());
    assert!(src.push_camera_info(s(92, "info-92")).is_none());

    assert_eq!(calls.get(), 1);
}

#[test]
fn continuous_does_not_republish_when_older_color_arrives() {
    let mut src = source(10);
    let (gen, calls) = counter("cont");
    src.start_continuous(gen);
    src.push_color(s(200, "color-200"));
    src.push_depth(s(200, "depth-200"));
    assert!(src.push_camera_info(s(200, "info-200")).is_some());

    // color older than the last published one, even though it matches
    src.push_depth(s(100, "depth-100"));
    src.push_camera_info(s(100, "info-100"));
    assert!(src.push_color(s(100, "color-100")).is_none());

    assert_eq!(calls.get(), 1);
}

#[test]
fn continuous_publishes_again_with_next_id_for_newer_color_set() {
    let mut src = source(10);
    let (gen, calls) = counter("cont");
    src.start_continuous(gen);
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    let first = src.push_camera_info(s(100, "info-100")).expect("first set");

    assert!(src.push_color(s(200, "color-200")).is_none());
    assert!(src.push_depth(s(200, "depth-200")).is_none());
    let second = src
        .push_camera_info(s(200, "info-200"))
        .expect("second set");

    assert_eq!(first.request_id, "cont-1");
    assert_eq!(second.request_id, "cont-2");
    assert_eq!(second.stamp_ns, 200);
    assert_eq!(second.color, "color-200");
    assert_eq!(second.depth, "depth-200");
    assert_eq!(second.camera_info, "info-200");
    assert_eq!(calls.get(), 2);
}

#[test]
fn continuous_does_not_publish_set_whose_spread_exceeds_tolerance() {
    // depth is 400 ns away, tolerance 10
    let mut src = source(10);
    let (gen, calls) = counter("cont");
    src.start_continuous(gen);

    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(500, "depth-500")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());

    assert_eq!(calls.get(), 0);
}

#[test]
fn push_after_stop_returns_none() {
    let mut src = source(10);
    let (gen, calls) = counter("cont");
    src.start_continuous(gen);
    src.stop();

    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(100, "depth-100")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());

    assert_eq!(calls.get(), 0);
}

#[test]
fn start_continuous_after_stop_publishes_again_with_new_id_gen() {
    let mut src = source(10);
    let (gen, _calls) = counter("cont");
    src.start_continuous(gen);
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    assert!(src.push_camera_info(s(100, "info-100")).is_some());
    src.stop();

    let (gen2, calls2) = counter("again");
    src.start_continuous(gen2);
    src.push_color(s(200, "color-200"));
    src.push_depth(s(200, "depth-200"));
    let frame = src
        .push_camera_info(s(200, "info-200"))
        .expect("publishes after restart");

    assert_eq!(frame.request_id, "again-1");
    assert_eq!(frame.stamp_ns, 200);
    assert_eq!(calls2.get(), 1);
}

#[test]
fn once_during_continuous_uses_given_id_and_does_not_consume_id_gen() {
    let mut src = source(10);
    let (gen, calls) = counter("cont");
    src.start_continuous(gen);
    src.push_color(s(100, "color-100"));
    src.push_depth(s(100, "depth-100"));
    let first = src.push_camera_info(s(100, "info-100")).expect("first set");
    assert_eq!(first.request_id, "cont-1");

    let once = src.once("req-x").expect("once still works");
    assert_eq!(once.request_id, "req-x");
    assert_eq!(once.stamp_ns, 100);
    assert_eq!(calls.get(), 1, "once must not call id_gen");

    // still in CONTINUOUS, numbering continues uninterrupted
    src.push_color(s(200, "color-200"));
    src.push_depth(s(200, "depth-200"));
    let second = src
        .push_camera_info(s(200, "info-200"))
        .expect("continuous unaffected by once");
    assert_eq!(second.request_id, "cont-2");
    assert_eq!(calls.get(), 2);
}

// --- round-3 addendum ---

#[test]
fn continuous_publishes_when_a_depth_within_tolerance_arrives_after_an_out_of_tolerance_one() {
    let mut src = source(10);
    let (gen, calls) = counter("cont");
    src.start_continuous(gen);
    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(500, "depth-500")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());

    let frame = src
        .push_depth(s(105, "depth-105"))
        .expect("set {100, 105, 100} now within tolerance");

    assert_eq!(frame.request_id, "cont-1");
    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.depth, "depth-105");
    assert_eq!(calls.get(), 1);
}

#[test]
fn continuous_push_completing_two_sets_at_once_publishes_only_the_newest() {
    // tolerance 50: info-150 completes both {100,100,150} and {200,200,150}
    let mut src = source(50);
    let (gen, calls) = counter("cont");
    src.start_continuous(gen);
    src.push_color(s(100, "color-100"));
    src.push_color(s(200, "color-200"));
    src.push_depth(s(100, "depth-100"));
    assert!(src.push_depth(s(200, "depth-200")).is_none());

    let frame = src
        .push_camera_info(s(150, "info-150"))
        .expect("newest set");

    assert_eq!(frame.request_id, "cont-1");
    assert_eq!(frame.stamp_ns, 200);
    assert_eq!(frame.color, "color-200");
    assert_eq!(frame.depth, "depth-200");
    assert_eq!(calls.get(), 1);
    // the older set is never published afterwards
    assert!(src.push_depth(s(99, "depth-99")).is_none());
    assert_eq!(calls.get(), 1);
}

#[test]
fn set_buffered_before_start_is_published_on_first_push_after_start() {
    let mut src = source(10);
    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(100, "depth-100")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());

    let (gen, calls) = counter("cont");
    src.start_continuous(gen);
    let frame = src
        .push_camera_info(s(100, "info-100b"))
        .expect("already-buffered set published on first push");

    assert_eq!(frame.request_id, "cont-1");
    assert_eq!(frame.stamp_ns, 100);
    assert_eq!(frame.camera_info, "info-100b");
    assert_eq!(calls.get(), 1);
}

#[test]
fn restart_after_stop_does_not_publish_set_with_older_color_stamp() {
    let mut src = source(10);
    let (gen, _calls) = counter("cont");
    src.start_continuous(gen);
    src.push_color(s(200, "color-200"));
    src.push_depth(s(200, "depth-200"));
    assert!(src.push_camera_info(s(200, "info-200")).is_some());
    src.stop();

    let (gen2, calls2) = counter("again");
    src.start_continuous(gen2);
    assert!(src.push_color(s(100, "color-100")).is_none());
    assert!(src.push_depth(s(100, "depth-100")).is_none());
    assert!(src.push_camera_info(s(100, "info-100")).is_none());

    assert_eq!(calls2.get(), 0);
}
