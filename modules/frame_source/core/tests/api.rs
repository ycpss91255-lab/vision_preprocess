//! Compile-time API guarantees (round-3 contract addendum). Kept in its own
//! test target so a missing bound fails only this file's compilation.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use frame_source_core::{Config, ConfigError, Failure, FrameSource, Stamped};

fn assert_send<T: Send>() {}
fn assert_error<E: std::error::Error>() {}

type Source = FrameSource<String, String, String>;

fn source() -> Source {
    FrameSource::new(Config {
        tolerance_ns: 10,
        buffer_size: 4,
    })
    .expect("valid config")
}

#[test]
fn frame_source_of_send_types_is_send() {
    assert_send::<Source>();
}

#[test]
fn start_continuous_accepts_send_closure_and_source_can_move_to_another_thread() {
    let calls = Arc::new(AtomicU32::new(0));
    let c = Arc::clone(&calls);
    let mut src = source();
    src.start_continuous(Box::new(move || {
        format!("cont-{}", c.fetch_add(1, Ordering::SeqCst) + 1)
    }));

    let id = std::thread::spawn(move || {
        src.push_color(Stamped {
            stamp_ns: 100,
            data: "color".to_string(),
        });
        src.push_depth(Stamped {
            stamp_ns: 100,
            data: "depth".to_string(),
        });
        src.push_camera_info(Stamped {
            stamp_ns: 100,
            data: "info".to_string(),
        })
        .map(|f| f.request_id)
    })
    .join()
    .expect("thread");

    assert_eq!(id.as_deref(), Some("cont-1"));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn config_error_and_failure_implement_std_error() {
    assert_error::<ConfigError>();
    assert_error::<Failure>();
}

#[test]
fn config_error_display_mentions_buffer_size() {
    let message = ConfigError::ZeroBufferSize.to_string();
    assert!(
        message.contains("buffer_size"),
        "message lacks buffer_size: {message}"
    );
}
