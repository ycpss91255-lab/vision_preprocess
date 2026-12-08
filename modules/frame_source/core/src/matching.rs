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
/// Colors are tried newest first (equal stamps: the later-buffered first);
/// for each, the depth / camera_info pair minimising the whole-set spread is
/// taken (ties: the later-buffered). The first set within tolerance wins.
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

    let mut best_spread_ns = u64::MAX;
    for c in colors {
        let (candidate, spread_ns) = best_set_for(c, depth, camera_info);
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
/// spread; on equal spread the later-buffered pair wins. Buffers are non-empty.
fn best_set_for<'a, C, D, I>(
    color: &'a Stamped<C>,
    depth: &'a VecDeque<Stamped<D>>,
    camera_info: &'a VecDeque<Stamped<I>>,
) -> (Match<'a, C, D, I>, u64) {
    let mut best: Option<(Match<'a, C, D, I>, u64)> = None;
    for d in depth {
        for i in camera_info {
            let spread_ns = spread([color.stamp_ns, d.stamp_ns, i.stamp_ns]);
            if best.as_ref().map_or(true, |(_, b)| spread_ns <= *b) {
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
    }
    best.expect("caller checked the buffers are non-empty")
}

/// `max - min` of the stamps; `abs_diff` cannot overflow for any `i64` pair.
fn spread(stamps: [StampNs; 3]) -> u64 {
    let max = stamps.iter().max().expect("three stamps");
    let min = stamps.iter().min().expect("three stamps");
    max.abs_diff(*min)
}
