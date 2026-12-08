//! Stateless timestamp matching over the three input buffers, shared by ONCE
//! and CONTINUOUS.

use std::cmp::Reverse;
use std::collections::VecDeque;

use crate::{Failure, Frame, Input, StampNs, Stamped};

/// A matched set, borrowed from the buffers so nothing is cloned until the
/// set is actually turned into a [`Frame`].
pub(crate) struct Match<'a, C, D, I> {
    pub(crate) color: &'a Stamped<C>,
    pub(crate) depth: &'a Stamped<D>,
    pub(crate) camera_info: &'a Stamped<I>,
}

impl<C: Clone, D: Clone, I: Clone> Match<'_, C, D, I> {
    /// The frame's timestamp is the color image's.
    pub(crate) fn stamp_ns(&self) -> StampNs {
        self.color.stamp_ns
    }

    pub(crate) fn to_frame(&self, request_id: String) -> Frame<C, D, I> {
        Frame {
            request_id,
            stamp_ns: self.stamp_ns(),
            color: self.color.data.clone(),
            depth: self.depth.data.clone(),
            camera_info: self.camera_info.data.clone(),
        }
    }
}


/// Finds the latest set whose spread (`max(stamp) - min(stamp)`) is within
/// `tolerance_ns`.
///
/// Selection, in priority order:
/// 1. Colors are tried newest stamp first; among equal color stamps the
///    later-buffered color first. The first color whose best set is within
///    tolerance wins.
/// 2. For that color, the depth / camera_info pair with the smallest
///    whole-set spread is taken.
/// 3. Equal spread: the later-buffered depth wins; for the same depth, the
///    later-buffered camera_info wins (depth's buffer order is compared
///    before camera_info's).
///
/// Cost: O(n log n) to index camera_info, then O(log n) per color / depth
/// pair, i.e. O(n² log n) for `n = buffer_size`.
pub(crate) fn find_match<'a, C, D, I>(
    color: &'a VecDeque<Stamped<C>>,
    depth: &'a VecDeque<Stamped<D>>,
    camera_info: &'a VecDeque<Stamped<I>>,
    tolerance_ns: u64,
) -> Result<Match<'a, C, D, I>, Failure> {
    let missing: Vec<Input> = [
        (color.is_empty(), Input::Color),
        (depth.is_empty(), Input::Depth),
        (camera_info.is_empty(), Input::CameraInfo),
    ]
    .into_iter()
    .filter_map(|(empty, input)| empty.then_some(input))
    .collect();
    if !missing.is_empty() {
        return Err(Failure::NoInput { missing });
    }

    // Reverse buffer order + stable sort: among equal color stamps the one
    // buffered last is tried first.
    let mut colors: Vec<&Stamped<C>> = color.iter().rev().collect();
    colors.sort_by_key(|c| Reverse(c.stamp_ns));

    let infos = StampIndex::new(camera_info);
    let mut best_spread_ns = u64::MAX;
    for c in colors {
        let (candidate, spread_ns) = best_set_for(c, depth, camera_info, &infos);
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

/// For one color, the depth / camera_info pair with the smallest whole-set
/// spread, tie-broken as documented on [`find_match`]. Buffers are non-empty.
///
/// With the color and depth fixed, the set spans at least `[lo, hi]` (their
/// min / max), and a camera_info at `t` adds its distance from that interval.
/// So the best camera_info is the one closest to `[lo, hi]`, which
/// [`StampIndex::closest_to`] finds without scanning camera_info.
fn best_set_for<'a, C, D, I>(
    color: &'a Stamped<C>,
    depth: &'a VecDeque<Stamped<D>>,
    camera_info: &'a VecDeque<Stamped<I>>,
    infos: &StampIndex,
) -> (Match<'a, C, D, I>, u64) {
    let mut best: Option<(Match<'a, C, D, I>, u64)> = None;
    // Buffer order + `<=`: on equal spread the later-buffered depth replaces.
    for d in depth {
        let lo = color.stamp_ns.min(d.stamp_ns);
        let hi = color.stamp_ns.max(d.stamp_ns);
        let i = &camera_info[infos.closest_to(lo, hi)];
        let spread_ns = spread([color.stamp_ns, d.stamp_ns, i.stamp_ns]);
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

/// Stamps of one buffer, deduplicated and sorted, each with the buffer
/// position of its last-buffered message, plus a sparse table for O(1)
/// "latest position in a stamp range" queries.
struct StampIndex {
    /// Distinct stamps, ascending.
    stamps: Vec<StampNs>,
    /// `latest[k][j]`: largest buffer position among `stamps[j..j + 2^k]`.
    latest: Vec<Vec<usize>>,
}

impl StampIndex {
    /// `buf` must be non-empty.
    fn new<T>(buf: &VecDeque<Stamped<T>>) -> Self {
        let mut by_stamp: Vec<(StampNs, usize)> = buf
            .iter()
            .enumerate()
            .map(|(pos, m)| (m.stamp_ns, pos))
            .collect();
        by_stamp.sort_unstable();
        // Sorted by (stamp, pos): the last entry of each stamp run has the
        // largest position.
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

    /// Largest buffer position among `stamps[from..to]` (non-empty range).
    fn latest_in(&self, from: usize, to: usize) -> usize {
        let k = (to - from).ilog2() as usize;
        self.latest[k][from].max(self.latest[k][to - (1 << k)])
    }

    /// Buffer position of the message closest to the interval `[lo, hi]`
    /// (distance 0 inside it); on equal distance the later-buffered one.
    fn closest_to(&self, lo: StampNs, hi: StampNs) -> usize {
        let from = self.stamps.partition_point(|&t| t < lo);
        let to = self.stamps.partition_point(|&t| t <= hi);
        if from < to {
            return self.latest_in(from, to);
        }
        // Nothing inside: candidates are the nearest stamp below `lo`
        // (index `from - 1`) and the nearest above `hi` (index `from`).
        let below = from
            .checked_sub(1)
            .map(|j| (lo.abs_diff(self.stamps[j]), self.latest_in(j, j + 1)));
        let above = self
            .stamps
            .get(from)
            .map(|&t| (t.abs_diff(hi), self.latest_in(from, from + 1)));
        match (below, above) {
            (Some(b), Some(a)) => {
                // Smaller distance, then later position.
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

/// `max - min` of the stamps; `abs_diff` cannot overflow for any `i64` pair.
fn spread(stamps: [StampNs; 3]) -> u64 {
    let max = stamps.iter().max().expect("three stamps");
    let min = stamps.iter().min().expect("three stamps");
    max.abs_diff(*min)
}
