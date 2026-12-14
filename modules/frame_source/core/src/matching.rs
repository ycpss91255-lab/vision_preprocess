use std::cmp::Reverse;
use std::collections::VecDeque;

use crate::{Failure, Frame, Input, StampNs, Stamped};

pub(crate) struct Match<'a, C, D, I> {
    pub(crate) color: &'a Stamped<C>,
    pub(crate) depth: Option<&'a Stamped<D>>,
    pub(crate) camera_info: Option<&'a Stamped<I>>,
}

impl<C: Clone, D: Clone, I: Clone> Match<'_, C, D, I> {
    pub(crate) fn stamp_ns(&self) -> StampNs {
        self.color.stamp_ns
    }

    pub(crate) fn to_frame(&self, request_id: String) -> Frame<C, D, I> {
        Frame {
            request_id,
            stamp_ns: self.stamp_ns(),
            color: self.color.data.clone(),
            depth: self.depth.map(|d| d.data.clone()),
            camera_info: self.camera_info.map(|i| i.data.clone()),
        }
    }
}

pub(crate) fn find_match<'a, C, D, I>(
    color: &'a VecDeque<Stamped<C>>,
    depth: Option<&'a VecDeque<Stamped<D>>>,
    camera_info: Option<&'a VecDeque<Stamped<I>>>,
    tolerance_ns: u64,
) -> Result<Match<'a, C, D, I>, Failure> {
    let missing: Vec<Input> = [
        (color.is_empty(), Input::Color),
        (depth.is_some_and(VecDeque::is_empty), Input::Depth),
        (
            camera_info.is_some_and(VecDeque::is_empty),
            Input::CameraInfo,
        ),
    ]
    .into_iter()
    .filter_map(|(empty, input)| empty.then_some(input))
    .collect();
    if !missing.is_empty() {
        return Err(Failure::NoInput { missing });
    }

    let mut colors: Vec<&Stamped<C>> = color.iter().rev().collect();
    colors.sort_by_key(|c| Reverse(c.stamp_ns));

    let infos = camera_info.map(|buf| (buf, StampIndex::new(buf)));
    let mut best_spread_ns = u64::MAX;
    for c in colors {
        let (candidate, spread_ns) = best_set_for(c, depth, infos.as_ref());
        if spread_ns <= tolerance_ns {
            return Ok(candidate);
        }
        best_spread_ns = best_spread_ns.min(spread_ns);
    }
    Err(Failure::ToleranceExceeded {
        best_spread_ns,
        tolerance_ns,
    })
}

fn best_set_for<'a, C, D, I>(
    color: &'a Stamped<C>,
    depth: Option<&'a VecDeque<Stamped<D>>>,
    infos: Option<&(&'a VecDeque<Stamped<I>>, StampIndex)>,
) -> (Match<'a, C, D, I>, u64) {
    let mut best: Option<(Match<'a, C, D, I>, u64)> = None;
    let depths = depth
        .into_iter()
        .flatten()
        .map(Some)
        .chain(depth.is_none().then_some(None));
    for d in depths {
        let lo = d.map_or(color.stamp_ns, |d| color.stamp_ns.min(d.stamp_ns));
        let hi = d.map_or(color.stamp_ns, |d| color.stamp_ns.max(d.stamp_ns));
        let i = infos.map(|(buf, index)| &buf[index.closest_to(lo, hi)]);
        let spread_ns = spread(
            [
                Some(color.stamp_ns),
                d.map(|d| d.stamp_ns),
                i.map(|i| i.stamp_ns),
            ]
            .into_iter()
            .flatten(),
        );
        if best.as_ref().is_none_or(|(_, b)| spread_ns <= *b) {
            best = Some((
                Match {
                    color,
                    depth: d,
                    camera_info: i,
                },
                spread_ns,
            ));
        }
    }
    best.expect("caller checked the buffers are non-empty")
}

struct StampIndex {
    stamps: Vec<StampNs>,
    latest: Vec<Vec<usize>>,
}

impl StampIndex {
    fn new<T>(buf: &VecDeque<Stamped<T>>) -> Self {
        let mut by_stamp: Vec<(StampNs, usize)> = buf
            .iter()
            .enumerate()
            .map(|(pos, m)| (m.stamp_ns, pos))
            .collect();
        by_stamp.sort_unstable();
        let mut stamps = Vec::with_capacity(by_stamp.len());
        let mut level0 = Vec::with_capacity(by_stamp.len());
        for (stamp, pos) in by_stamp {
            if stamps.last() == Some(&stamp) {
                *level0.last_mut().expect("parallel to stamps") = pos;
            } else {
                stamps.push(stamp);
                level0.push(pos);
            }
        }

        let mut latest = vec![level0];
        let mut width = 1;
        while 2 * width <= stamps.len() {
            let prev = latest.last().expect("level 0 exists");
            let next = (0..=stamps.len() - 2 * width)
                .map(|j| prev[j].max(prev[j + width]))
                .collect();
            latest.push(next);
            width *= 2;
        }
        Self { stamps, latest }
    }

    fn latest_in(&self, from: usize, to: usize) -> usize {
        let k = (to - from).ilog2() as usize;
        self.latest[k][from].max(self.latest[k][to - (1 << k)])
    }

    fn closest_to(&self, lo: StampNs, hi: StampNs) -> usize {
        let from = self.stamps.partition_point(|&t| t < lo);
        let to = self.stamps.partition_point(|&t| t <= hi);
        if from < to {
            return self.latest_in(from, to);
        }
        let below = from
            .checked_sub(1)
            .map(|j| (lo.abs_diff(self.stamps[j]), self.latest_in(j, j + 1)));
        let above = self
            .stamps
            .get(from)
            .map(|&t| (t.abs_diff(hi), self.latest_in(from, from + 1)));
        match (below, above) {
            (Some(b), Some(a)) => {
                if (a.0, Reverse(a.1)) < (b.0, Reverse(b.1)) {
                    a.1
                } else {
                    b.1
                }
            }
            (Some((_, pos)), None) | (None, Some((_, pos))) => pos,
            (None, None) => unreachable!("index is built from a non-empty buffer"),
        }
    }
}

fn spread(stamps: impl Iterator<Item = StampNs> + Clone) -> u64 {
    let max = stamps.clone().max().expect("color stamp");
    let min = stamps.min().expect("color stamp");
    max.abs_diff(min)
}
