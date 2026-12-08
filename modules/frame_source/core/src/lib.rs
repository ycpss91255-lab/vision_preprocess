//! frame_source core: pure-Rust logic for picking the latest color / depth /
//! camera_info triple whose timestamps fall within a tolerance and stamping it
//! with a request id. No ROS imports (D9).
//!
//! - ONCE: [`FrameSource::once`] returns the latest matched set stamped with
//!   the caller's request id, or a [`Failure`] explaining why there is none.
//! - CONTINUOUS: after [`FrameSource::start_continuous`], each `push_*` that
//!   yields a new matched set returns it stamped with the request id given to
//!   `start_continuous`, until [`FrameSource::stop`].

mod matching;
mod source;

use std::fmt;

pub use source::FrameSource;

/// Timestamp in nanoseconds.
pub type StampNs = i64;

/// A message with its timestamp.
#[derive(Debug, Clone, PartialEq)]
pub struct Stamped<T> {
    pub stamp_ns: StampNs,
    pub data: T,
}

/// The three inputs of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Color,
    Depth,
    CameraInfo,
}

impl Input {
    fn name(self) -> &'static str {
        match self {
            Input::Color => "color",
            Input::Depth => "depth",
            Input::CameraInfo => "camera_info",
        }
    }
}

/// Configuration. No `Default`: defaults live only in the param file (D46/D50).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Largest accepted `max(stamp) - min(stamp)` within a set; 0 is allowed.
    pub tolerance_ns: u64,
    /// Messages kept per input; the oldest is dropped beyond this. Must be > 0.
    pub buffer_size: usize,
}

/// Why a [`Config`] was rejected by [`FrameSource::new`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// `buffer_size` is 0, so no message could ever be kept.
    ZeroBufferSize,
}

/// A matched color / depth / camera_info set stamped with a request id.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame<C, D, I> {
    pub request_id: String,
    /// Timestamp of the color image.
    pub stamp_ns: StampNs,
    pub color: C,
    pub depth: D,
    pub camera_info: I,
}

/// Why no frame could be produced. The `Display` text is meant for
/// `StepStatus.detail` and states the cause with its numbers.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// At least one input has no buffered message; `missing` lists them in
    /// `Color`, `Depth`, `CameraInfo` order.
    NoInput { missing: Vec<Input> },
    /// Every candidate set spreads wider than the tolerance; `best_spread_ns`
    /// is the smallest spread found.
    ToleranceExceeded {
        best_spread_ns: u64,
        tolerance_ns: u64,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::ZeroBufferSize => write!(f, "buffer_size must be greater than 0"),
        }
    }
}

impl std::error::Error for ConfigError {}

impl std::error::Error for Failure {}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::NoInput { missing } => {
                let names: Vec<&str> = missing.iter().map(|i| i.name()).collect();
                write!(f, "no input received for: {}", names.join(", "))
            }
            Failure::ToleranceExceeded {
                best_spread_ns,
                tolerance_ns,
            } => write!(
                f,
                "no timestamp-matched set: best spread {best_spread_ns} ns exceeds tolerance {tolerance_ns} ns"
            ),
        }
    }
}
