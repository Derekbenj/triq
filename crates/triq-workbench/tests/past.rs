//! The past of one number, as a chart draws it: every point where there are few across the
//! chart, and where there are many, the lowest and highest of each stretch of them.
use triq_workbench::charts::extent;
use triq_workbench::history::between;
use triq_workbench::past::Past;

/// A slow wave, a point every hundredth of a second from `began` on, and one point of them far
/// above the rest: as a number is that a vehicle sends, with one bad reading in it.
fn wave(began: usize, points: usize, far_above: usize) -> Vec<(f64, f64)> {
    let value = |point: usize| if point == far_above { 50.0 } else { (point as f64 / 700.0).sin() };
    (began..began + points).map(|point| (point as f64 / 100.0, value(point))).collect()
}

fn past_of(points: &[(f64, f64)]) -> Past {
    let mut past = Past::default();
    points.iter().for_each(|(at, value)| past.push(*at, *value));
    past
}

/// The lowest and the highest of some points.
fn reach<'a>(points: impl Iterator<Item = &'a (f64, f64)>) -> Option<(f64, f64)> {
    extent(points.map(|point| point.1))
}

#[test]
fn where_few_points_are_across_the_chart_every_one_is_given() {
    let points = wave(0, 5_000, 2_500);
    let past = past_of(&points);
    // A hundred points in view, where a thousand are asked for: each of them, and the line
    // cut where it crosses the edges, as `between` gives it.
    let (since, until) = (20.005, 21.005);
    let every = between(past.points(), |point| *point, since, until);
    assert_eq!((every.len(), past.between(since, until, 1_000)), (102, every.clone()));
    // Asked for as finely as can be, every point is given however many there are.
    assert_eq!(past.between(0.0, 100.0, usize::MAX), points);
    assert!(Past::default().between(0.0, 100.0, 1_000).is_empty());
}

#[test]
fn where_many_points_are_across_the_chart_the_lowest_and_highest_of_each_stretch_are_given() {
    let (points, far_above) = (wave(0, 200_000, 123_456), 123_456);
    let past = past_of(&points);
    // A chart a thousand pixels wide asks for two thousand points at the least.
    let (since, until, fine) = (points[1_003].0, points[190_005].0, 2_000);
    let within = &points[1_003..=190_005];
    let drawn = past.between(since, until, fine);
    // No fewer than were asked for, and a small part of all there are, oldest first.
    assert!(drawn.len() >= fine && drawn.len() <= 20 * fine, "{} points", drawn.len());
    assert!(drawn.windows(2).all(|pair| pair[0].0 <= pair[1].0), "oldest first");
    // It begins and ends where the points in view do: the newest is the newest there is.
    assert_eq!((drawn.first(), drawn.last()), (within.first(), within.last()));
    // It reaches as low and as high as the points in view do, and the one point far above
    // the rest is in it.
    assert_eq!(reach(drawn.iter()), reach(within.iter()));
    assert_eq!(reach(drawn.iter()).map(|reach| reach.1), Some(points[far_above].1));

    // Pixel by pixel it shows what all the points would: a stretch is no wider than half a
    // pixel, so what is lowest and highest in a pixel's width is drawn there or just before it.
    let column = |at: f64| ((at - since) / (until - since) * 1_000.0).floor() as usize;
    let by_column = |points: &[(f64, f64)]| {
        let mut columns = vec![(f64::INFINITY, f64::NEG_INFINITY); 1_001];
        for (at, value) in points {
            let (low, high) = &mut columns[column(*at)];
            (*low, *high) = (low.min(*value), high.max(*value));
        }
        columns
    };
    let (all, shown) = (by_column(within), by_column(&drawn));
    for pixel in 1..1_000 {
        let highest = shown[pixel - 1].1.max(shown[pixel].1);
        let lowest = shown[pixel - 1].0.min(shown[pixel].0);
        assert!(highest >= all[pixel].1 && lowest <= all[pixel].0, "pixel {pixel}");
        assert!(shown[pixel].1 <= all[pixel].1.max(all[pixel + 1].1), "pixel {pixel}: nothing higher than is there");
        assert!(shown[pixel].0 >= all[pixel].0.min(all[pixel + 1].0), "pixel {pixel}: nothing lower than is there");
    }
}

#[test]
fn the_oldest_points_are_let_go_of_and_what_is_given_is_of_those_that_are_kept() {
    // Twice as many points as are kept, the first of them with one far above the rest.
    let points = wave(0, 200_000, 4_321);
    let mut past = Past::default();
    for (at, value) in &points {
        past.push(*at, *value);
        past.keep(100_003, f64::NEG_INFINITY);
    }
    let kept = &points[points.len() - 100_003..];
    assert_eq!(past.points().iter().copied().collect::<Vec<_>>(), kept);
    let drawn = past.between(f64::NEG_INFINITY, f64::INFINITY, 2_000);
    assert!(drawn.len() >= 2_000 && drawn.len() <= 40_000, "{} points", drawn.len());
    assert_eq!((drawn.first(), drawn.last()), (kept.first(), kept.last()));
    assert_eq!(reach(drawn.iter()), reach(kept.iter()), "the point far above the rest was let go of");

    // Points older than a time are let go of as well: here all but the last second of them.
    let newest = kept[kept.len() - 1].0;
    past.keep(usize::MAX, newest - 1.0);
    assert_eq!(past.points().len(), 101);
    assert!(past.between(0.0, f64::INFINITY, 1_000) == kept[kept.len() - 101..], "each of the few that are kept");
    // And a line that begins again after all of it was let go of is drawn from there.
    let again = wave(300_000, 50_000, 300_007);
    again.iter().for_each(|(at, value)| past.push(*at, *value));
    past.keep(usize::MAX, again[0].0);
    let drawn = past.between(0.0, f64::INFINITY, 2_000);
    assert_eq!((drawn.first(), drawn.last()), (again.first(), again.last()));
    assert_eq!(reach(drawn.iter()), reach(again.iter()));
}

#[test]
fn the_point_nearest_a_time_is_found_without_looking_through_them_all() {
    let points = wave(0, 100_000, 50_000);
    let past = past_of(&points);
    assert_eq!(past.nearest(123.456), Some(points[12_346]));
    assert_eq!(past.nearest(123.454), Some(points[12_345]));
    assert_eq!(past.nearest(500.0), Some(points[50_000]), "the one far above the rest, where it is");
    // Before the oldest it is the oldest, and after the newest the newest.
    assert_eq!((past.nearest(-7.0), past.nearest(1e9)), (Some(points[0]), Some(points[99_999])));
    assert_eq!(Past::default().nearest(1.0), None);
}
