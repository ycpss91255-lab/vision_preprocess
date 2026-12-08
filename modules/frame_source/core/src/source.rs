//! [`FrameSource`]: per-input buffers plus the ONCE / CONTINUOUS modes.

use std::collections::VecDeque;

use crate::matching::{find_match, Match};
use crate::{Config, ConfigError, Failure, Frame, StampNs, Stamped};

/// Buffers color, depth and camera_info messages and emits matched frames.
pub struct FrameSource<C, D, I> {
    config: Config,
    color: VecDeque<Stamped<C>>,
    depth: VecDeque<Stamped<D>>,
    camera_info: VecDeque<Stamped<I>>,
    /// Request id of the StepCommand that started CONTINUOUS mode; `Some`
    /// while in CONTINUOUS mode.
    continuous_id: Option<String>,
    /// Color stamp of the last set published in CONTINUOUS mode; kept across
    /// `stop` so a restart does not republish an already-published set.
    last_published_ns: Option<StampNs>,
}

impl<C: Clone, D: Clone, I: Clone> FrameSource<C, D, I> {
    /// Creates an idle (non-CONTINUOUS) source with empty buffers.
    pub fn new(config: Config) -> Result<Self, ConfigError> {
        if config.buffer_size == 0 {
            return Err(ConfigError::ZeroBufferSize);
        }
        let cap = config.buffer_size;
        Ok(Self {
            config,
            color: VecDeque::with_capacity(cap),
            depth: VecDeque::with_capacity(cap),
            camera_info: VecDeque::with_capacity(cap),
            continuous_id: None,
            last_published_ns: None,
        })
    }

    /// Buffers a color image. Returns a frame only in CONTINUOUS mode when it
    /// completes a new matched set.
    pub fn push_color(&mut self, msg: Stamped<C>) -> Option<Frame<C, D, I>> {
        push_bounded(&mut self.color, msg, self.config.buffer_size);
        self.publish_if_new()
    }

    /// Buffers an aligned depth image; see [`Self::push_color`].
    pub fn push_depth(&mut self, msg: Stamped<D>) -> Option<Frame<C, D, I>> {
        push_bounded(&mut self.depth, msg, self.config.buffer_size);
        self.publish_if_new()
    }

    /// Buffers camera intrinsics; see [`Self::push_color`].
    pub fn push_camera_info(&mut self, msg: Stamped<I>) -> Option<Frame<C, D, I>> {
        push_bounded(&mut self.camera_info, msg, self.config.buffer_size);
        self.publish_if_new()
    }

    /// ONCE: the latest matched set stamped with `request_id`. Returns
    /// immediately; never waits for input. Does not affect CONTINUOUS state.
    pub fn once(&mut self, request_id: &str) -> Result<Frame<C, D, I>, Failure> {
        Ok(self.latest_match()?.to_frame(request_id.to_string()))
    }

    /// Enters CONTINUOUS mode; every published frame carries `request_id`.
    /// Calling it again switches later frames to the new id.
    pub fn start_continuous(&mut self, request_id: &str) {
        self.continuous_id = Some(request_id.to_string());
    }

    /// Leaves CONTINUOUS mode; pushes return `None` again.
    pub fn stop(&mut self) {
        self.continuous_id = None;
    }

    fn latest_match(&self) -> Result<Match<'_, C, D, I>, Failure> {
        find_match(
            &self.color,
            &self.depth,
            &self.camera_info,
            self.config.tolerance_ns,
        )
    }

    /// In CONTINUOUS mode, publishes the latest match if its color is newer
    /// than the last published one, stamped with the CONTINUOUS request id.
    fn publish_if_new(&mut self) -> Option<Frame<C, D, I>> {
        let request_id = self.continuous_id.as_ref()?;
        let latest = find_match(
            &self.color,
            &self.depth,
            &self.camera_info,
            self.config.tolerance_ns,
        )
        .ok()?;
        if self
            .last_published_ns
            .is_some_and(|last| latest.stamp_ns() <= last)
        {
            return None;
        }
        self.last_published_ns = Some(latest.stamp_ns());
        Some(latest.to_frame(request_id.clone()))
    }
}

/// Appends `msg`, dropping the oldest message once `cap` is reached.
fn push_bounded<T>(buf: &mut VecDeque<Stamped<T>>, msg: Stamped<T>, cap: usize) {
    if buf.len() == cap {
        buf.pop_front();
    }
    buf.push_back(msg);
}
