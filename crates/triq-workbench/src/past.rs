//! The past of one number: every value it had, with when, and how a chart draws them.
//!
//! A chart that shows half an hour of a number that comes four hundred times a second has
//! seven hundred thousand points across it, and a thousand pixels. Going through every point
//! for every frame is what made such a chart slow. So beside the points are kept the lowest
//! and the highest value of each stretch of them, for stretches of three lengths, worked out
//! once as the points come in. A chart is given the points themselves where they are few
//! across it, and otherwise the stretches that are just short enough: no wider than half a
//! pixel, so that what is drawn of them is what would be drawn of all the points.
use crate::history::between;
use std::collections::VecDeque;

/// How many points a stretch is of, at each of the three lengths.
const LENGTHS: [u64; 3] = [8, 64, 512];

/// A stretch of points: when its first was, and the lowest and the highest value among them.
type Stretch = (f64, f64, f64);

/// The stretches of one length.
#[derive(Debug, Default)]
struct Stretches {
    /// Those that are whole, and none of whose points was let go of: the oldest first.
    whole: VecDeque<Stretch>,
    /// Which of all the stretches there ever were the first of them is.
    first: u64,
    /// The one that the newest points are in, until it is whole.
    filling: Option<Stretch>,
}

/// One number over time: pairs of when and value, the oldest first.
#[derive(Debug, Default)]
pub struct Past {
    points: VecDeque<(f64, f64)>,
    /// How many points were let go of, ever. A point's place among all there ever were is that
    /// much more than its place among those that are kept, and a stretch is of the points
    /// whose places begin at a multiple of its length.
    gone: u64,
    stretches: [Stretches; 3],
}

impl Past {
    /// One more point, newer than those there are.
    pub fn push(&mut self, at: f64, value: f64) {
        self.points.push_back((at, value));
        let pushed = self.gone + self.points.len() as u64;
        for (stretches, length) in self.stretches.iter_mut().zip(LENGTHS) {
            let (_, low, high) = stretches.filling.get_or_insert((at, value, value));
            (*low, *high) = (low.min(value), high.max(value));
            if !pushed.is_multiple_of(length) {
                continue;
            }
            // It is whole. One whose first points were let go of meanwhile is not kept.
            let (number, whole) = (pushed / length - 1, stretches.filling.take());
            if number * length >= self.gone {
                if stretches.whole.is_empty() {
                    stretches.first = number;
                }
                stretches.whole.extend(whole);
            }
        }
    }

    /// Let go of the oldest points, until no more than `most` are kept and none is from
    /// before `since`.
    pub fn keep(&mut self, most: usize, since: f64) {
        while self.points.len() > most || self.points.front().is_some_and(|oldest| oldest.0 < since) {
            self.points.pop_front();
            self.gone += 1;
        }
        for (stretches, length) in self.stretches.iter_mut().zip(LENGTHS) {
            while !stretches.whole.is_empty() && stretches.first * length < self.gone {
                stretches.whole.pop_front();
                stretches.first += 1;
            }
        }
    }

    /// Every point that is kept.
    pub fn points(&self) -> &VecDeque<(f64, f64)> {
        &self.points
    }

    /// The number between two times, as a chart draws it: pairs of time and value, oldest
    /// first. `fine` is how many points the chart wants across that time at the least: two
    /// for each of its pixels shows all there is to see.
    ///
    /// With fewer points than eight times that many, it is every point, the line cut where it
    /// crosses either time: see [`between`]. With more, it is the longest stretches of which
    /// there are still `fine` across: for each, its lowest and its highest value, at the time
    /// its first point was. The stretch that the oldest point in view is in is given as its
    /// points, and so is the one the newest is in: the line begins and ends where they do.
    pub fn between(&self, since: f64, until: f64, fine: usize) -> Vec<(f64, f64)> {
        let first = self.points.partition_point(|point| point.0 < since);
        let end = self.points.partition_point(|point| point.0 <= until);
        let (in_view, fine) = (end.saturating_sub(first) as u64, fine.max(2) as u64);
        let coarsest = self.stretches.iter().zip(LENGTHS).rev().find(|(_, length)| in_view / length >= fine);
        let Some((stretches, length)) = coarsest else { return between(&self.points, |point| *point, since, until) };
        // Among all the points there ever were, where those in view begin and end; and the
        // stretches between the one the first of them is in and the one the last is in.
        let (from, to) = (self.gone + first as u64, self.gone + end as u64);
        let (head, tail) = (from / length + 1, (to - 1) / length);
        let kept = |place: u64| (place - self.gone) as usize;
        let whole = stretches.whole.range((head - stretches.first) as usize..(tail - stretches.first) as usize);
        let mut line: Vec<(f64, f64)> = self.points.range(first..kept(head * length)).copied().collect();
        line.extend(whole.flat_map(|(at, low, high)| [(*at, *low), (*at, *high)]));
        line.extend(self.points.range(kept(tail * length)..end));
        line
    }

    /// The point nearest a time, found without looking through them all.
    pub fn nearest(&self, at: f64) -> Option<(f64, f64)> {
        let after = self.points.partition_point(|point| point.0 < at);
        let around =
            [after.checked_sub(1), Some(after)].into_iter().flatten().filter_map(|place| self.points.get(place));
        around.min_by(|one, other| (one.0 - at).abs().total_cmp(&(other.0 - at).abs())).copied()
    }
}
