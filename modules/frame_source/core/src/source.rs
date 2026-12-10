use std::collections::VecDeque;

use crate::matching::{find_match, Match};
use crate::{Config, ConfigError, Failure, Frame, StampNs, Stamped};

pub struct FrameSource<C, D, I> {
    config: Config,
    color: VecDeque<Stamped<C>>,
    depth: VecDeque<Stamped<D>>,
    camera_info: VecDeque<Stamped<I>>,
    continuous_id: Option<String>,
    last_published_ns: Option<StampNs>,
}

impl<C: Clone, D: Clone, I: Clone> FrameSource<C, D, I> {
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

    pub fn push_color(&mut self, msg: Stamped<C>) -> Option<Frame<C, D, I>> {
        push_bounded(&mut self.color, msg, self.config.buffer_size);
        self.publish_if_new()
    }

    pub fn push_depth(&mut self, msg: Stamped<D>) -> Option<Frame<C, D, I>> {
        push_bounded(&mut self.depth, msg, self.config.buffer_size);
        self.publish_if_new()
    }

    pub fn push_camera_info(&mut self, msg: Stamped<I>) -> Option<Frame<C, D, I>> {
        push_bounded(&mut self.camera_info, msg, self.config.buffer_size);
        self.publish_if_new()
    }

    pub fn once(&mut self, request_id: &str, now_ns: StampNs) -> Result<Frame<C, D, I>, Failure> {
        let latest = self.latest_match()?;
        let stamp_ns = latest.stamp_ns();
        let max_age_ns = self.config.max_age_ns;
        if max_age_ns > 0 && now_ns > stamp_ns {
            let age_ns = now_ns.abs_diff(stamp_ns);
            if age_ns > max_age_ns {
                return Err(Failure::Stale { age_ns, max_age_ns });
            }
        }
        Ok(latest.to_frame(request_id.to_string()))
    }

    pub fn start_continuous(&mut self, request_id: &str) {
        self.continuous_id = Some(request_id.to_string());
    }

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

    fn publish_if_new(&mut self) -> Option<Frame<C, D, I>> {
        let request_id = self.continuous_id.as_ref()?;
        let latest = self.latest_match().ok()?;
        let stamp_ns = latest.stamp_ns();
        if self.last_published_ns.is_some_and(|last| stamp_ns <= last) {
            return None;
        }
        let frame = latest.to_frame(request_id.clone());
        self.last_published_ns = Some(stamp_ns);
        Some(frame)
    }
}

fn push_bounded<T>(buf: &mut VecDeque<Stamped<T>>, msg: Stamped<T>, cap: usize) {
    if buf.len() == cap {
        buf.pop_front();
    }
    buf.push_back(msg);
}
