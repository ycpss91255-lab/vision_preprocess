//! frame_source core: pure-Rust logic for picking the latest color / depth /
//! camera_info triple whose timestamps fall within a tolerance and stamping it
//! with a request id. No ROS imports (D9).

use std::collections::VecDeque;
use std::fmt;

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

/// Configuration. No `Default`: defaults live only in the param file (D46/D50).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub tolerance_ns: u64,
    pub buffer_size: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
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

#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    NoInput { missing: Vec<Input> },
    ToleranceExceeded { best_spread_ns: u64, tolerance_ns: u64 },
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::NoInput { missing } => {
                let names: Vec<&str> = missing
                    .iter()
                    .map(|i| match i {
                        Input::Color => "color",
                        Input::Depth => "depth",
                        Input::CameraInfo => "camera_info",
                    })
                    .collect();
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

pub struct FrameSource<C, D, I> {
    config: Config,
    color: VecDeque<Stamped<C>>,
    depth: VecDeque<Stamped<D>>,
    camera_info: VecDeque<Stamped<I>>,
    id_gen: Option<Box<dyn FnMut() -> String>>,
    last_published_ns: Option<StampNs>,
}

fn push_bounded<T>(buf: &mut VecDeque<Stamped<T>>, msg: Stamped<T>, cap: usize) {
    if buf.len() == cap {
        buf.pop_front();
    }
    buf.push_back(msg);
}

fn closest<T>(buf: &VecDeque<Stamped<T>>, stamp: StampNs) -> &Stamped<T> {
    buf.iter()
        .min_by_key(|m| m.stamp_ns.abs_diff(stamp))
        .expect("non-empty buffer")
}

impl<C: Clone, D: Clone, I: Clone> FrameSource<C, D, I> {
    pub fn new(config: Config) -> Result<Self, ConfigError> {
        if config.buffer_size == 0 {
            return Err(ConfigError::ZeroBufferSize);
        }
        Ok(Self {
            config,
            color: VecDeque::new(),
            depth: VecDeque::new(),
            camera_info: VecDeque::new(),
            id_gen: None,
            last_published_ns: None,
        })
    }

    pub fn push_color(&mut self, msg: Stamped<C>) -> Option<Frame<C, D, I>> {
        push_bounded(&mut self.color, msg, self.config.buffer_size);
        self.try_publish()
    }

    pub fn push_depth(&mut self, msg: Stamped<D>) -> Option<Frame<C, D, I>> {
        push_bounded(&mut self.depth, msg, self.config.buffer_size);
        self.try_publish()
    }

    pub fn push_camera_info(&mut self, msg: Stamped<I>) -> Option<Frame<C, D, I>> {
        push_bounded(&mut self.camera_info, msg, self.config.buffer_size);
        self.try_publish()
    }

    pub fn once(&mut self, request_id: &str) -> Result<Frame<C, D, I>, Failure> {
        let mut missing = Vec::new();
        if self.color.is_empty() {
            missing.push(Input::Color);
        }
        if self.depth.is_empty() {
            missing.push(Input::Depth);
        }
        if self.camera_info.is_empty() {
            missing.push(Input::CameraInfo);
        }
        if !missing.is_empty() {
            return Err(Failure::NoInput { missing });
        }

        let mut colors: Vec<&Stamped<C>> = self.color.iter().collect();
        colors.sort_by_key(|c| std::cmp::Reverse(c.stamp_ns));

        let mut best_spread = u64::MAX;
        for c in colors {
            let d = closest(&self.depth, c.stamp_ns);
            let i = closest(&self.camera_info, c.stamp_ns);
            let max = c.stamp_ns.max(d.stamp_ns).max(i.stamp_ns);
            let min = c.stamp_ns.min(d.stamp_ns).min(i.stamp_ns);
            let spread = max.abs_diff(min);
            if spread <= self.config.tolerance_ns {
                return Ok(Frame {
                    request_id: request_id.to_string(),
                    stamp_ns: c.stamp_ns,
                    color: c.data.clone(),
                    depth: d.data.clone(),
                    camera_info: i.data.clone(),
                });
            }
            best_spread = best_spread.min(spread);
        }
        Err(Failure::ToleranceExceeded {
            best_spread_ns: best_spread,
            tolerance_ns: self.config.tolerance_ns,
        })
    }

    /// In CONTINUOUS mode, publish the current match if its color is newer
    /// than the last published one.
    fn try_publish(&mut self) -> Option<Frame<C, D, I>> {
        self.id_gen.as_ref()?;
        let mut frame = self.once("").ok()?;
        if self.last_published_ns.is_some_and(|last| frame.stamp_ns <= last) {
            return None;
        }
        self.last_published_ns = Some(frame.stamp_ns);
        frame.request_id = (self.id_gen.as_mut()?)();
        Some(frame)
    }

    pub fn start_continuous(&mut self, id_gen: Box<dyn FnMut() -> String>) {
        self.id_gen = Some(id_gen);
    }

    pub fn stop(&mut self) {
        self.id_gen = None;
    }
}
