use std::collections::VecDeque;

use crate::matching::{find_match, Match};
use crate::{Backstep, Config, ConfigError, Failure, Frame, StampNs, Stamped};

pub struct FrameSource<C, D, I> {
    config: Config,
    color: VecDeque<Stamped<C>>,
    depth: VecDeque<Stamped<D>>,
    camera_info: VecDeque<Stamped<I>>,
    behind_color: VecDeque<Stamped<C>>,
    behind_depth: VecDeque<Stamped<D>>,
    behind_camera_info: VecDeque<Stamped<I>>,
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
            behind_color: VecDeque::new(),
            behind_depth: VecDeque::new(),
            behind_camera_info: VecDeque::new(),
            continuous_id: None,
            last_published_ns: None,
            backstep: None,
        })
    }

    pub fn push_color(&mut self, msg: Stamped<C>) -> Option<Frame<C, D, I>> {
        if self.is_color_backstep(msg.stamp_ns) {
            push_bounded(&mut self.behind_color, msg.clone(), self.config.buffer_size);
        }
        push_bounded(&mut self.color, msg, self.config.buffer_size);
        self.publish_if_new()
    }

    pub fn push_depth(&mut self, msg: Stamped<D>) -> Option<Frame<C, D, I>> {
        if !self.config.depth_enabled {
            return None;
        }
        if self.is_behind_last(msg.stamp_ns) {
            push_bounded(&mut self.behind_depth, msg.clone(), self.config.buffer_size);
        }
        push_bounded(&mut self.depth, msg, self.config.buffer_size);
        self.publish_if_new()
    }

    pub fn push_camera_info(&mut self, msg: Stamped<I>) -> Option<Frame<C, D, I>> {
        if !self.config.camera_info_enabled {
            return None;
        }
        if self.is_behind_last(msg.stamp_ns) {
            push_bounded(
                &mut self.behind_camera_info,
                msg.clone(),
                self.config.buffer_size,
            );
        }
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

    pub fn take_backstep(&mut self) -> Option<Backstep> {
        self.backstep.take()
    }

    fn is_behind_last(&self, stamp_ns: StampNs) -> bool {
        self.last_published_ns.is_some_and(|last| stamp_ns < last)
    }

    fn is_color_backstep(&self, stamp_ns: StampNs) -> bool {
        self.last_published_ns.is_some_and(|last| {
            stamp_ns < last && last.abs_diff(stamp_ns) > self.config.tolerance_ns
        })
    }

    fn latest_match(&self) -> Result<Match<'_, C, D, I>, Failure> {
        find_match(
            &self.color,
            self.config.depth_enabled.then_some(&self.depth),
            self.config.camera_info_enabled.then_some(&self.camera_info),
            self.config.tolerance_ns,
        )
    }

    fn publish_if_new(&mut self) -> Option<Frame<C, D, I>> {
        let request_id = self.continuous_id.clone()?;
        let latest = self.latest_match().ok()?;
        match self.last_published_ns {
            Some(last) if latest.stamp_ns() <= last => self.publish_backstep(request_id, last),
            _ => {
                let frame = latest.to_frame(request_id);
                self.publish(frame)
            }
        }
    }

    fn publish_backstep(&mut self, request_id: String, last: StampNs) -> Option<Frame<C, D, I>> {
        let frame = find_match(
            &self.behind_color,
            self.config.depth_enabled.then_some(&self.behind_depth),
            self.config
                .camera_info_enabled
                .then_some(&self.behind_camera_info),
            self.config.tolerance_ns,
        )
        .ok()?
        .to_frame(request_id);
        self.backstep = Some(Backstep {
            previous_ns: last,
            current_ns: frame.stamp_ns,
        });
        self.color.clear();
        self.depth.clear();
        self.camera_info.clear();
        self.publish(frame)
    }

    fn publish(&mut self, frame: Frame<C, D, I>) -> Option<Frame<C, D, I>> {
        self.last_published_ns = Some(frame.stamp_ns);
        self.behind_color.clear();
        self.behind_depth.clear();
        self.behind_camera_info.clear();
        Some(frame)
    }
}

fn push_bounded<T>(buf: &mut VecDeque<Stamped<T>>, msg: Stamped<T>, cap: usize) {
    if buf.len() == cap {
        buf.pop_front();
    }
    buf.push_back(msg);
}
