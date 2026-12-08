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

/// Finds the latest set whose spread is within `tolerance_ns`.
///
/// Colors are tried newest first; for each, the depth and camera_info closest
/// to it are taken (ties: the one buffered first). The first set within
/// tolerance wins.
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

    // Stable sort: among equal color stamps the one buffered first is tried first.
    let mut colors: Vec<&Stamped<C>> = color.iter().collect();
    colors.sort_by_key(|c| Reverse(c.stamp_ns));

    let mut best_spread_ns = u64::MAX;
    for c in colors {
        let candidate = Match {
            color: c,
            depth: closest(depth, c.stamp_ns),
            camera_info: closest(camera_info, c.stamp_ns),
        };
        let spread_ns = spread([
            candidate.color.stamp_ns,
            candidate.depth.stamp_ns,
            candidate.camera_info.stamp_ns,
        ]);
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

/// The message in a non-empty buffer closest in time to `stamp`.
fn closest<T>(buf: &VecDeque<Stamped<T>>, stamp: StampNs) -> &Stamped<T> {
    buf.iter()
        .min_by_key(|m| m.stamp_ns.abs_diff(stamp))
        .expect("caller checked the buffer is non-empty")
}

/// `max - min` of the stamps; `abs_diff` cannot overflow for any `i64` pair.
fn spread(stamps: [StampNs; 3]) -> u64 {
    let max = stamps.iter().max().expect("three stamps");
    let min = stamps.iter().min().expect("three stamps");
    max.abs_diff(*min)
}
