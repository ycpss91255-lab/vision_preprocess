use std::collections::VecDeque;

use crate::matching::{find_match, Match};
use crate::{Backstep, Config, ConfigError, Failure, Frame, StampNs, Stamped};

pub struct FrameSource<C, D, I> {
    config: Config,
    color: VecDeque<Stamped<C>>,
    depth: VecDeque<Stamped<D>>,
    camera_info: VecDeque<Stamped<I>>,
    continuous_id: Option<String>,
    last_published_ns: Option<StampNs>,
    backstep: Option<Backstep>,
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
            backstep: None,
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

    pub fn once(&mut self, request_id: &str) -> Result<Frame<C, D, I>, Failure> {
        Ok(self.latest_match()?.to_frame(request_id.to_string()))
    }

    pub fn start_continuous(&mut self, request_id: &str) {
        self.continuous_id = Some(request_id.to_string());
    }

    pub fn stop(&mut self) {
        self.continuous_id = None;
    }

    pub fn take_backstep(&mut self) -> Option<Backstep> {
        self.backstep.take()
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
        let request_id = self.continuous_id.clone()?;
        let latest = self.latest_match().ok()?;
        let stamp_ns = latest.stamp_ns();
        match self.last_published_ns {
            Some(last) if stamp_ns <= last => self.publish_backstep(request_id, last),
            _ => {
                let frame = latest.to_frame(request_id);
                self.last_published_ns = Some(stamp_ns);
                self.drop_behind(stamp_ns);
                Some(frame)
            }
        }
    }

    fn publish_backstep(&mut self, request_id: String, last: StampNs) -> Option<Frame<C, D, I>> {
        let tol = self.config.tolerance_ns;
        let color = behind(&self.color, last, tol);
        let depth = behind(&self.depth, last, tol);
        let camera_info = behind(&self.camera_info, last, tol);
        let frame = find_match(&color, &depth, &camera_info, tol)
            .ok()?
            .to_frame(request_id);
        self.backstep = Some(Backstep {
            previous_ns: last,
            current_ns: frame.stamp_ns,
        });
        self.last_published_ns = Some(frame.stamp_ns);
        self.color.clear();
        self.depth.clear();
        self.camera_info.clear();
        Some(frame)
    }

    fn drop_behind(&mut self, base: StampNs) {
        let tol = self.config.tolerance_ns;
        self.color.retain(|m| !is_behind(m.stamp_ns, base, tol));
        self.depth.retain(|m| !is_behind(m.stamp_ns, base, tol));
        self.camera_info
            .retain(|m| !is_behind(m.stamp_ns, base, tol));
    }
}

fn is_behind(stamp_ns: StampNs, base: StampNs, tolerance_ns: u64) -> bool {
    stamp_ns < base && base.abs_diff(stamp_ns) > tolerance_ns
}

fn behind<T: Clone>(
    buf: &VecDeque<Stamped<T>>,
    base: StampNs,
    tolerance_ns: u64,
) -> VecDeque<Stamped<T>> {
    buf.iter()
        .filter(|m| is_behind(m.stamp_ns, base, tolerance_ns))
        .cloned()
        .collect()
}

fn push_bounded<T>(buf: &mut VecDeque<Stamped<T>>, msg: Stamped<T>, cap: usize) {
    if buf.len() == cap {
        buf.pop_front();
    }
    buf.push_back(msg);
}
