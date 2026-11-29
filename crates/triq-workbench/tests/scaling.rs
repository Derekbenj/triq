//! How a chart of numbers over time is scaled, and looked around in. Its values keep to round
//! numbers that only widen, until it is scaled by hand or told to snap to what is in view. The
//! wheel zooms the values, and with Shift held the time; with Ctrl held whatever scrolls zooms
//! the values; a pinch zooms both; two fingers on a trackpad, or a drag, carry the chart. A
//! grid of round values and times is drawn when it is asked for. Every chart has its own
//! buttons for these, and its own to be held still by.
#[path = "support/charts.rs"]
mod charts;
#[path = "support/scene.rs"]
mod scene;
#[path = "support/window.rs"]
mod window;
use charts::*;
use egui_kittest::kittest::Queryable;
use scene::*;
use triq_workbench::charts::{Charts, Trace, reached, steadied};
use triq_workbench::egui::{self, Modifiers, MouseWheelSource, accesskit::Role, vec2};
use triq_workbench::history::{Connection, Stat};
use triq_workbench::signals::Signals;
use window::{alone, double_click, drag, drawn, scroll};

#[test]
fn a_chart_fits_its_values_on_round_numbers_and_from_then_on_only_widens() {
    // What it first has to show, from 20 to 77: it reaches from one round number to another.
    assert_eq!(steadied(None, (20.0, 77.0)), (20.0, 80.0));
    assert_eq!(steadied(None, (0.013, 0.019)), (0.012, 0.02));
    // A line that is flat has room over it.
    assert_eq!(steadied(None, (7.0, 7.0)), (7.0, 8.0));
    // What stays inside changes nothing: it does not narrow for values that have left it.
    assert_eq!(steadied(Some((20.0, 80.0)), (35.0, 60.0)), (20.0, 80.0));
    assert_eq!(steadied(Some((20.0, 80.0)), (20.0, 80.0)), (20.0, 80.0));
    // A value that would go outside widens it on that side, to a round number, and the other
    // side stays where it was.
    assert_eq!(steadied(Some((20.0, 80.0)), (35.0, 81.0)), (20.0, 100.0));
    assert_eq!(steadied(Some((20.0, 80.0)), (-3.0, 60.0)), (-50.0, 80.0));
    assert_eq!(steadied(Some((20.0, 80.0)), (-3.0, 1300.0)), (-500.0, 1500.0));
}

#[test]
fn a_reach_of_values_is_zoomed_about_a_value_and_carried() {
    // Zoomed in to twice about a quarter of the way up: the value there stays there.
    assert_eq!(reached((0.0, 100.0), 0.0, 2.0, 0.25), (12.5, 62.5));
    assert_eq!(reached((12.5, 62.5), 0.0, 0.5, 0.25), (0.0, 100.0));
    // Carried up by a tenth of its height, it shows what was that much lower.
    assert_eq!(reached((0.0, 100.0), 0.1, 1.0, 0.5), (-10.0, 90.0));
    assert_eq!(reached((0.0, 100.0), -0.25, 1.0, 0.5), (25.0, 125.0));
    // However far it is zoomed in, it still reaches from one value to a larger one.
    let (low, high) = reached((999.0, 1001.0), 0.0, 1e300, 0.5);
    assert!(low < high && low > 999.0 && high < 1001.0, "{low} to {high}");
    let (low, high) = reached((-1.0, 1.0), 0.0, 1e300, 0.5);
    assert!(low < high && high - low < 1e-6, "{low} to {high}");
}

/// The rate of the filter's connection, which was 80, 60, 20 and 40 at two, four, six and
/// eight seconds, the last just now: on the first chart, in a window.
fn rated(scene: &Scene) -> triq::Result<Window<'static>> {
    let (sensor, filtered) =
        (format!("{}/imu/pose", scene.robot.name()), format!("{}/smoother/raw", scene.robot.name()));
    let mut charts = Charts::default();
    charts.add(1, Trace::Heard { connection: Connection { to: filtered, from: sensor }, stat: Stat::Rate });
    let history = history(scene)?;
    let now = history.newest().expect("points");
    Ok(open(Shown { charts, history, signals: Signals::start()?, now }))
}

/// Press the button on a chart that fits its values again.
fn fit(harness: &mut Window<'_>, chart: &str) {
    press_on(harness, chart, "Fit values");
}

#[test]
fn a_chart_keeps_to_round_values_that_only_widen_until_it_is_told_to_snap_or_to_fit() -> triq::Result {
    let _alone = alone();
    let scene = Scene::new()?;
    let mut harness = rated(&scene)?;
    // The last thirty seconds hold 20 to 80: it reaches from the one to the other.
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 80.0));
    // With only the last eight in view three seconds on, the 80 has left it, and the largest
    // is the 70 the line comes in at. The chart does not narrow for that.
    show_the_last(&mut harness, "Chart 1", 8.0);
    harness.state_mut().now += 3.0;
    harness.run_steps(3);
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 80.0));

    // Told to snap, every chart reaches from the lowest in view to the highest, as they are.
    snap(&mut harness);
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 70.0));
    show_the_last(&mut harness, "Chart 1", 5.0);
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 40.0));
    // Let go of that, it fits what is in view on round numbers, and keeps to those.
    show_the_last(&mut harness, "Chart 1", 8.0);
    snap(&mut harness);
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 80.0));
    show_the_last(&mut harness, "Chart 1", 5.0);
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 80.0));
    // Until it is told to fit again: then it reaches as far as what is in view now.
    fit(&mut harness, "Chart 1");
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 40.0));
    // And a value that comes into view beyond that widens it.
    show_the_last(&mut harness, "Chart 1", 8.0);
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 80.0));
    Ok(())
}

#[test]
fn the_wheel_zooms_the_values_and_with_shift_the_time_a_pinch_both_and_two_fingers_carry_the_chart() -> triq::Result {
    let _alone = alone();
    let scene = Scene::new()?;
    let mut harness = rated(&scene)?;
    let at = room(&harness, "Chart 1").center();
    let (wheel, fingers) = (MouseWheelSource::Wheel, MouseWheelSource::Trackpad);
    assert_eq!((reach(&harness, "Chart 1"), past(&harness, "Chart 1")), ((20.0, 80.0), 30.0));

    // The wheel zooms the values about the pointer, while the chart goes on: the top and the
    // bottom both come nearer to the value in the middle. The time it shows is as it was.
    scroll(&mut harness, at, wheel, vec2(0.0, 200.0), Modifiers::NONE);
    let (low, high) = reach(&harness, "Chart 1");
    assert!(low > 30.0 && high < 70.0 && (20.0..24.0).contains(&(high - low)), "{low} to {high}");
    assert_eq!(past(&harness, "Chart 1"), 30.0);
    // What was scaled by hand stays as it is, whatever comes into view or leaves it.
    show_the_last(&mut harness, "Chart 1", 5.0);
    show_the_last(&mut harness, "Chart 1", 30.0);
    assert_eq!(reach(&harness, "Chart 1"), (low, high));

    // Two fingers carry the chart: down, and it shows what is higher, as far apart as before.
    scroll(&mut harness, at, fingers, vec2(0.0, 60.0), Modifiers::NONE);
    let (carried_low, carried_high) = reach(&harness, "Chart 1");
    assert!(carried_low > low + 0.5, "{carried_low} was {low}");
    assert!(((carried_high - carried_low) - (high - low)).abs() < 0.21, "{carried_low} to {carried_high}");
    // A chart that goes on ends at the present, and is not carried through time.
    scroll(&mut harness, at, fingers, vec2(80.0, 0.0), Modifiers::NONE);
    assert_eq!((reach(&harness, "Chart 1"), past(&harness, "Chart 1")), ((carried_low, carried_high), 30.0));
    assert!(written_on(&harness, "Chart 1", "now"));

    // Two clicks fit its values again, as its button does.
    double_click(&mut harness, at);
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 80.0));

    // With Shift held, the wheel zooms the time: less of the past, and the values as they were.
    scroll(&mut harness, at, wheel, vec2(0.0, 200.0), Modifiers::SHIFT);
    let shown = past(&harness, "Chart 1");
    assert!((10.0..12.5).contains(&shown), "it shows the last {shown} s");
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 80.0));
    assert!(written_on(&harness, "Chart 1", "now") && !written_on(&harness, "Chart 1", "30 s ago"));

    // A pinch zooms both at once: less of the past still, and the values nearer.
    harness.hover_at(at);
    harness.event(triq_workbench::egui::Event::Zoom(1.5));
    harness.run_steps(3);
    let (low, high) = reach(&harness, "Chart 1");
    assert!((39.0..41.0).contains(&(high - low)) && low > 20.0 && high < 80.0, "{low} to {high}");
    assert!(((shown / 1.5 - 0.1)..(shown / 1.5 + 0.1)).contains(&past(&harness, "Chart 1")));
    double_click(&mut harness, at);
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 80.0));

    // With Ctrl held, whatever scrolls zooms the values alone: two fingers too, for a
    // trackpad has no wheel. The time it shows is as it was.
    let shown = past(&harness, "Chart 1");
    scroll(&mut harness, at, fingers, vec2(0.0, 200.0), Modifiers::CTRL);
    let (low, high) = reach(&harness, "Chart 1");
    assert!(low > 30.0 && high < 70.0 && (20.0..24.0).contains(&(high - low)), "{low} to {high}");
    assert_eq!(past(&harness, "Chart 1"), shown);
    scroll(&mut harness, at, wheel, vec2(0.0, -200.0), Modifiers::CTRL);
    let (low, high) = reach(&harness, "Chart 1");
    assert!((58.0..62.0).contains(&(high - low)), "back as far apart as it was: {low} to {high}");
    double_click(&mut harness, at);
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 80.0));

    // Held still, the wheel with Shift zooms the time about the pointer, and two fingers carry
    // the chart through it: to the right, and it shows what was earlier, for as long as before.
    press_on(&mut harness, "Chart 1", "Pause");
    let (left, right) = edges(&harness, "Chart 1");
    scroll(&mut harness, at, wheel, vec2(0.0, 100.0), Modifiers::SHIFT);
    let (nearer_left, nearer_right) = edges(&harness, "Chart 1");
    assert!(nearer_left < left - 1.0 && nearer_right > right + 1.0, "{nearer_left} to {nearer_right}");
    scroll(&mut harness, at, fingers, vec2(100.0, 0.0), Modifiers::NONE);
    let (earlier_left, earlier_right) = edges(&harness, "Chart 1");
    assert!(earlier_left > nearer_left + 0.2, "{earlier_left} was {nearer_left}");
    assert!(((earlier_left - earlier_right) - (nearer_left - nearer_right)).abs() < 0.21);
    // A drag carries it as two fingers do: up, and it shows what is lower.
    let before = reach(&harness, "Chart 1");
    drag(&mut harness, at, at - vec2(0.0, 80.0));
    harness.run_steps(3);
    let after = reach(&harness, "Chart 1");
    assert!(after.0 < before.0 - 1.0 && ((after.1 - after.0) - (before.1 - before.0)).abs() < 0.21, "{after:?}");
    Ok(())
}

#[test]
fn a_chart_with_no_room_for_what_its_grid_writes_is_drawn_without_it() -> triq::Result {
    let _alone = alone();
    let scene = Scene::new()?;
    let mut harness = rated(&scene)?;
    press_on(&mut harness, "Chart 1", "Grid");
    assert!(values(&harness, "Chart 1").len() >= 4);
    // In a window made lower and lower, and then narrower and narrower, the chart has less
    // and less room, down to none: a pane of the workbench can be made that small. What the
    // grid writes is written while it fits, and the chart is drawn all the same when not.
    for high in [400.0, 200.0, 150.0, 120.0, 100.0, 90.0, 80.0, 70.0, 60.0, 50.0, 40.0, 30.0] {
        harness.set_size(egui::vec2(1300.0, high));
        harness.run_steps(2);
    }
    for wide in [600.0, 400.0, 300.0, 250.0, 200.0, 150.0, 100.0] {
        harness.set_size(egui::vec2(wide, 300.0));
        harness.run_steps(2);
    }
    // With room again, the grid says its values again.
    harness.set_size(egui::vec2(1300.0, 800.0));
    harness.run_steps(3);
    assert!(values(&harness, "Chart 1").len() >= 4);
    Ok(())
}

#[test]
fn a_grid_of_round_values_and_times_is_drawn_when_it_is_asked_for() -> triq::Result {
    let _alone = alone();
    let scene = Scene::new()?;
    let mut harness = rated(&scene)?;
    // Without it, a chart says the value at its top and the one at its bottom, and no times
    // but those of its edges.
    assert_eq!(values(&harness, "Chart 1").len(), 2);
    assert!(!written_on(&harness, "Chart 1", "10 s") && written_on(&harness, "Chart 1", "30 s ago"));

    press_on(&mut harness, "Chart 1", "Grid");
    // Lines across it at round values, each with its value at the right edge: the larger
    // the higher, and as far from one to the next everywhere.
    let said = values(&harness, "Chart 1");
    let numbers: Vec<f64> = said.iter().map(|(value, _)| *value).collect();
    assert!(numbers.len() >= 4 && numbers.is_sorted_by(|a, b| a > b), "{numbers:?}");
    assert!(numbers.iter().all(|value| value % 10.0 == 0.0 && (20.0..=80.0).contains(value)), "{numbers:?}");
    // The values at the very top and bottom are written a little in from the edge.
    let apart: Vec<f32> = said[1..said.len() - 1].windows(2).map(|pair| pair[1].1 - pair[0].1).collect();
    assert!(apart.iter().all(|gap| (gap - apart[0]).abs() < 1.5 && *gap > 40.0), "{apart:?}");
    assert!(!written_on(&harness, "Chart 1", "80.0"), "the values of the grid say it");
    // And lines up it at round times before the present, each with how long before: what was
    // longer ago is further left. Its edges still say when they are.
    let place = |harness: &Window<'_>, label: &str| {
        let room = room(harness, "Chart 1");
        let written = harness.query_all_by_label(label).find(|written| room.contains(written.rect().center()));
        written.unwrap_or_else(|| panic!("nothing says {label:?} on the chart")).rect().center()
    };
    let (ten, twenty) = (place(&harness, "10 s"), place(&harness, "20 s"));
    assert!(twenty.x < ten.x - 100.0 && (twenty.y - ten.y).abs() < 1.0, "{twenty:?} and {ten:?}");
    assert!(written_on(&harness, "Chart 1", "30 s ago") && written_on(&harness, "Chart 1", "now"));
    // For a human to look at.
    if let Ok(picture) = harness.render() {
        let saved = picture.save(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("chart-grid.png"));
        saved.map_err(|error| triq::Error::Other(error.to_string()))?;
    }

    // Asked for no longer, it is gone.
    press_on(&mut harness, "Chart 1", "Grid");
    assert!(!written_on(&harness, "Chart 1", "10 s"));
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 80.0));
    Ok(())
}

#[test]
fn two_lines_cross_under_the_pointer_and_say_when_and_how_much_that_is() -> triq::Result {
    let _alone = alone();
    let scene = Scene::new()?;
    let mut harness = rated(&scene)?;
    let room = room(&harness, "Chart 1");
    // A quarter of the way down the chart, and three quarters of the way across it.
    let at = room.left_top() + room.size() * vec2(0.75, 0.25);
    harness.hover_at(at);
    harness.run_steps(4);
    // One line up the chart and one across it, both through the pointer, from edge to edge.
    let thin: Vec<[egui::Pos2; 2]> = drawn(&harness)
        .0
        .into_iter()
        .filter(|line| line.width == 1.0 && line.points.len() == 2 && room.expand(1.0).contains_rect(line.within))
        .map(|line| [line.points[0], line.points[1]])
        .collect();
    let through = |along: fn(egui::Pos2) -> f32, across: fn(egui::Pos2) -> f32, long: f32| {
        thin.iter().any(|[from, to]| {
            let on_the_pointer = (across(*from) - across(at)).abs() < 0.6 && (across(*to) - across(at)).abs() < 0.6;
            on_the_pointer && (along(*to) - along(*from)).abs() > long * 0.9
        })
    };
    assert!(through(|place| place.y, |place| place.x, room.height()), "a line up the chart: {thin:?}");
    assert!(through(|place| place.x, |place| place.y, room.width()), "and one across it: {thin:?}");
    // Beside the pointer: what each line was then, when that was, and the value the pointer is
    // level with. The chart reaches from 20 to 80, and the pointer is a quarter of the way down.
    let level = harness.query_all_by_label_contains("level with").next().expect("what the pointer is level with");
    let value: f64 = words(&level).rsplit(' ').next().and_then(|value| value.parse().ok()).expect("a value");
    assert!((63.0..67.5).contains(&value), "{value}");
    assert!(harness.query_all_by_label_contains("s ago").count() >= 2, "and when that was");
    Ok(())
}

#[test]
fn every_chart_is_held_still_and_has_its_grid_by_itself() -> triq::Result {
    let _alone = alone();
    let scene = Scene::new()?;
    let mut harness = rated(&scene)?;
    add(&mut harness);
    let rate = harness.state().history.connections().next().expect("a connection").clone();
    harness.state_mut().charts.add(2, Trace::Heard { connection: rate, stat: Stat::Rate });
    harness.run_steps(3);
    let says = |harness: &Window<'_>, chart: &str, words: &str| written_on(harness, chart, words);

    // `Pause` on a chart holds that chart, while the other goes on: also when time has gone on.
    press_on(&mut harness, "Chart 1", "Pause");
    harness.state_mut().now += 3.0;
    harness.run_steps(3);
    assert!(says(&harness, "Chart 1", "the pause") && !says(&harness, "Chart 1", "now"));
    assert!(says(&harness, "Chart 2", "now") && !says(&harness, "Chart 2", "the pause"));
    assert_eq!(edges(&harness, "Chart 1"), (30.0, 0.0));
    // And so with its grid, and with whether it snaps.
    press_on(&mut harness, "Chart 1", "Grid");
    assert!(says(&harness, "Chart 1", "10 s") && !says(&harness, "Chart 2", "10 s"));
    press_on(&mut harness, "Chart 1", "Grid");
    show_the_last(&mut harness, "Chart 2", 5.0);
    press_on(&mut harness, "Chart 2", "Snap");
    assert_ne!(reach(&harness, "Chart 2"), (20.0, 80.0));
    assert_eq!(reach(&harness, "Chart 1"), (20.0, 80.0));

    // `Pause all charts`, over the charts, holds every one that goes on, at one moment for
    // them all: one that was held already stays where it was held.
    harness.get_by_role_and_label(Role::Button, "Pause all charts").click();
    harness.run_steps(3);
    assert!(says(&harness, "Chart 2", "the pause") && !says(&harness, "Chart 2", "now"));
    harness.state_mut().now += 5.0;
    harness.run_steps(3);
    assert_eq!(edges(&harness, "Chart 1"), (30.0, 0.0));
    assert_eq!(edges(&harness, "Chart 2"), (5.0, 0.0));
    // Pressed again, every chart goes on.
    harness.get_by_role_and_label(Role::Button, "Pause all charts").click();
    harness.run_steps(3);
    assert!(says(&harness, "Chart 1", "now") && says(&harness, "Chart 2", "now"));
    assert!(!says(&harness, "Chart 1", "the pause") && !says(&harness, "Chart 2", "the pause"));
    Ok(())
}

#[test]
fn how_the_charts_are_scaled_is_kept_for_the_next_run() -> triq::Result {
    let _alone = alone();
    let scene = Scene::new()?;
    let mut harness = rated(&scene)?;
    add(&mut harness);
    let rate = harness.state().history.connections().next().expect("a connection").clone();
    harness.state_mut().charts.add(2, Trace::Heard { connection: rate, stat: Stat::Rate });
    harness.run_steps(3);
    // The first chart was scaled by hand and has its grid; the second snaps.
    let at = room(&harness, "Chart 1").center();
    scroll(&mut harness, at, MouseWheelSource::Wheel, vec2(0.0, 200.0), Modifiers::NONE);
    let by_hand = reach(&harness, "Chart 1");
    assert_ne!(by_hand, (20.0, 80.0));
    press_on(&mut harness, "Chart 1", "Grid");
    press_on(&mut harness, "Chart 2", "Snap");

    // As the workbench keeps them, and reads them back.
    let kept = serde_json::to_string(&harness.state().charts).expect("charts that can be kept");
    harness.state_mut().charts = serde_json::from_str(&kept).expect("charts that can be read back");
    harness.run_steps(3);
    assert!(written_on(&harness, "Chart 1", "10 s") && !written_on(&harness, "Chart 2", "10 s"), "the grid");
    press_on(&mut harness, "Chart 1", "Grid");
    assert_eq!(reach(&harness, "Chart 1"), by_hand, "what was scaled by hand is as it was left");
    // The second snaps as before: with five seconds in view, to the 70 the line comes in at.
    show_the_last(&mut harness, "Chart 2", 5.0);
    assert_eq!(reach(&harness, "Chart 2"), (20.0, 70.0));
    Ok(())
}
