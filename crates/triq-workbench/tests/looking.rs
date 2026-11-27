//! Looking around in a chart of numbers over time. `Pause` holds the charts where they are,
//! while what comes in is kept as before; a chart that is held is dragged through time, zoomed
//! with the wheel about the pointer, or told from when to when it shows.
#[path = "support/charts.rs"]
mod charts;
#[path = "support/scene.rs"]
mod scene;
#[path = "support/window.rs"]
mod window;
use charts::*;
use egui_kittest::kittest::{NodeT, Queryable};
use scene::*;
use triq_workbench::charts::{Charts, Trace, looked};
use triq_workbench::egui::{self, accesskit::Role};
use triq_workbench::history::Stat;
use window::*;

#[test]
fn a_window_of_time_is_moved_and_zoomed_within_what_is_kept() {
    // What is kept: from the oldest moment to the pause.
    let kept = (0.0, 100.0);
    // Dragged to the right by a tenth of its width, it shows what was that much earlier.
    assert_eq!(looked((70.0, 100.0), 0.1, 1.0, 0.5, kept), (67.0, 97.0));
    // It is not dragged past the pause, nor past the oldest that is kept.
    assert_eq!(looked((67.0, 97.0), -0.5, 1.0, 0.5, kept), (70.0, 100.0));
    assert_eq!(looked((5.0, 35.0), 0.5, 1.0, 0.5, kept), (0.0, 30.0));
    // Zoomed in to twice, about a quarter of the way across: the moment there stays there.
    assert_eq!(looked((60.0, 100.0), 0.0, 2.0, 0.25, kept), (65.0, 85.0));
    // Zoomed out, it shows no more than is kept; zoomed in, no less than a twentieth of a second.
    assert_eq!(looked((40.0, 60.0), 0.0, 0.01, 0.5, kept), (0.0, 100.0));
    let (since, until) = looked((40.0, 60.0), 0.0, 1e9, 0.5, kept);
    assert!(((until - since) - 0.05).abs() < 1e-9 && since < 50.0 && 50.0 < until, "{since} to {until}");
}

/// How long before the pause a chart says its left and its right edge are.
fn edges(harness: &Window<'_>, chart: &str) -> (f64, f64) {
    let room = room(harness, chart);
    // What is written is the value of what it is written in.
    let words = |said: &egui_kittest::Node<'_>| {
        said.accesskit_node().value().or(said.accesskit_node().label()).unwrap_or_default()
    };
    let said = harness.query_all_by_label_contains("the pause").filter(|said| room.contains(said.rect().center()));
    // Over the chart, after its two boxes, the same words stand alone.
    let mut said: Vec<_> =
        said.filter(|said| said.accesskit_node().role() == Role::Label && words(said) != "before the pause").collect();
    said.sort_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    let before = |said: &egui_kittest::Node<'_>| {
        words(said).split(' ').next().and_then(|seconds| seconds.parse().ok()).unwrap_or(0.0)
    };
    assert_eq!(said.len(), 2, "a chart that is held says when both its edges are");
    (before(&said[0]), before(&said[1]))
}

#[test]
fn a_chart_that_is_paused_stays_where_it_is_and_is_looked_around_in() -> triq::Result {
    let _alone = alone();
    let scene = Scene::new()?;
    let mut harness = arranging(&scene, Charts::default())?;
    let connection = harness.state().history.connections().next().expect("a connection").clone();
    harness.state_mut().charts.add(1, Trace::Heard { connection, stat: Stat::Rate });
    harness.run_steps(3);
    let began = harness.state().now;
    // It ends at the present, and says so.
    assert!(written_on(&harness, "Chart 1", "30 s ago") && written_on(&harness, "Chart 1", "now"));

    // Paused, it ends at the pause, also when time has gone on.
    harness.get_by_label("Pause").click();
    harness.run_steps(3);
    harness.state_mut().now = began + 10.0;
    harness.run_steps(3);
    assert!(!written_on(&harness, "Chart 1", "now"));
    assert_eq!(edges(&harness, "Chart 1"), (30.0, 0.0));

    // Dragged to the right by a quarter of its width, it shows what was a quarter of thirty
    // seconds earlier: the lines go with the pointer.
    let at = room(&harness, "Chart 1");
    drag(&mut harness, at.center(), at.center() + egui::vec2(at.width() / 4.0, 0.0));
    harness.run_steps(3);
    let (left, right) = edges(&harness, "Chart 1");
    assert!(
        (left - 37.5).abs() < 0.6 && (right - 7.5).abs() < 0.6 && ((left - right) - 30.0).abs() < 0.11,
        "{left} to {right}"
    );

    // The wheel zooms about the pointer: in the middle, both edges come nearer to it.
    harness.hover_at(at.center());
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 200.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Unknown,
    });
    harness.run_steps(12);
    let (nearer_left, nearer_right) = edges(&harness, "Chart 1");
    assert!(nearer_left < left - 2.0 && nearer_right > right + 2.0, "{nearer_left} to {nearer_right}");
    let middle = |left: f64, right: f64| (left + right) / 2.0;
    assert!((middle(nearer_left, nearer_right) - middle(left, right)).abs() < 0.3);

    // From when to when it shows is written on it, and is set there.
    harness.get_by_role_and_label(Role::SpinButton, "From").set_value_accesskit(20.0);
    harness.run_steps(3);
    harness.get_by_role_and_label(Role::SpinButton, "to").set_value_accesskit(5.0);
    harness.run_steps(3);
    assert_eq!(edges(&harness, "Chart 1"), (20.0, 5.0));

    // Let go, it ends at the present again, and shows as much of the past as before.
    harness.get_by_label("Pause").click();
    harness.run_steps(3);
    assert!(written_on(&harness, "Chart 1", "30 s ago") && written_on(&harness, "Chart 1", "now"));
    Ok(())
}
