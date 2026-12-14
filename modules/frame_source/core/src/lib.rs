mod matching;
mod source;

use std::fmt;

pub use source::FrameSource;

pub type StampNs = i64;

#[derive(Debug, Clone, PartialEq)]
pub struct Stamped<T> {
    pub stamp_ns: StampNs,
    pub data: T,
}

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub tolerance_ns: u64,
    pub buffer_size: usize,
    pub max_age_ns: u64,
    pub depth_enabled: bool,
    pub camera_info_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    ZeroBufferSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backstep {
    pub previous_ns: StampNs,
    pub current_ns: StampNs,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Frame<C, D, I> {
    pub request_id: String,
    pub stamp_ns: StampNs,
    pub color: C,
    pub depth: Option<D>,
    pub camera_info: Option<I>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    NoInput {
        missing: Vec<Input>,
    },
    ToleranceExceeded {
        best_spread_ns: u64,
        tolerance_ns: u64,
    },
    Stale {
        age_ns: u64,
        max_age_ns: u64,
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
            Failure::Stale { age_ns, max_age_ns } => write!(
                f,
                "matched set is stale: age {age_ns} ns exceeds max age {max_age_ns} ns"
            ),
        }
    }
}
