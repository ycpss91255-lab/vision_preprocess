//! The template example (frame_source_ros::example::Prefixer, kept until the
//! frame_source node replaces it) reports through the `log` crate only:
//! an empty input is logged at warn level (message contains "empty") and is
//! still processed; a non-empty input logs no warning.
//!
//! A capturing `log::Log` stands in for the ROS layer's logger. The logger
//! is process-global, so the tests take a lock and clear the capture.

use std::sync::{Mutex, MutexGuard, OnceLock};

use frame_source_ros::example::Prefixer;
use log::{Level, LevelFilter, Log, Metadata, Record};

struct Capture(Mutex<Vec<(Level, String)>>);

impl Log for Capture {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }

    fn log(&self, record: &Record) {
        lock(&self.0).push((record.level(), record.args().to_string()));
    }

    fn flush(&self) {}
}

static CAPTURE: Capture = Capture(Mutex::new(Vec::new()));
static INSTALLED: OnceLock<()> = OnceLock::new();
static SERIAL: Mutex<()> = Mutex::new(());

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs `f` with the capturing logger; returns its result and the records.
fn captured<R>(f: impl FnOnce() -> R) -> (R, Vec<(Level, String)>) {
    let _serial = lock(&SERIAL);
    INSTALLED.get_or_init(|| {
        log::set_logger(&CAPTURE).expect("no other logger in this test binary");
        log::set_max_level(LevelFilter::Trace);
    });
    lock(&CAPTURE.0).clear();
    let out = f();
    let records = std::mem::take(&mut *lock(&CAPTURE.0));
    (out, records)
}

#[test]
fn empty_input_logs_a_warning_and_is_still_prefixed() {
    let (out, records) = captured(|| Prefixer::new("p: ").process(""));
    assert_eq!(out, "p: ");
    assert!(
        records
            .iter()
            .any(|(level, msg)| *level == Level::Warn && msg.contains("empty")),
        "no warn record containing \"empty\": {records:?}"
    );
}

#[test]
fn non_empty_input_logs_no_warning() {
    let (out, records) = captured(|| Prefixer::new("p: ").process("hello"));
    assert_eq!(out, "p: hello");
    assert!(
        records.iter().all(|(level, _)| *level > Level::Warn),
        "warn/error record for a non-empty input: {records:?}"
    );
}
