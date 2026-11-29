//! A wire of the graph that is clicked stands out, so that it is followed from one end to the
//! other among the rest.
#[path = "support/scene.rs"]
mod scene;
#[path = "support/window.rs"]
mod window;
use egui_kittest::kittest::Queryable;
use scene::*;
use triq_workbench::egui::{self, PointerButton};
use window::*;

/// The lines that are drawn along the wire that comes to the pin at `end`: the wire, and under
/// it whatever makes it stand out.
fn along(harness: &Bench<'_>, end: egui::Pos2) -> Vec<Stroke> {
    let (lines, _) = drawn(harness);
    lines.into_iter().filter(|line| line.points.last().is_some_and(|last| last.distance(end) < 3.0)).collect()
}

/// How many rings and dots are drawn around a place.
fn rings(harness: &Bench<'_>, around: egui::Pos2) -> usize {
    drawn(harness).1.iter().filter(|(middle, _, _)| middle.distance(around) < 3.0).count()
}

#[test]
fn a_wire_that_is_clicked_stands_out_in_its_own_colour_until_it_is_let_go() -> triq::Result {
    let _scene = Scene::new()?;
    let mut harness = open()?;
    assert!(until(&mut harness, |harness| harness.query_by_label("raw: Pose").is_some()), "the cards appear");
    // All of the machine is in view, whatever else runs on it.
    for button in ["Tidy", "Fit"] {
        harness.get_by_label(button).click();
        harness.run_steps(6);
    }
    let beside = harness.get_by_label("Fit").rect().left_bottom() + egui::vec2(10.0, 20.0);

    // The wire from the sensor into the filter is one line, as every wire is.
    let end = pin(&harness, "raw: Pose", false);
    let wire = along(&harness, end);
    assert_eq!(wire.len(), 1, "a wire is one line");
    let (start, middle) = (wire[0].points[0], wire[0].points[wire[0].points.len() / 2]);
    let (colour, width) = (wire[0].color, wire[0].width);
    let ends = [start, end].map(|end| rings(&harness, end));

    // Clicked, it stands out, and goes on doing so with the pointer elsewhere: it is drawn
    // wider, on a glow of its own colour, which is the wire wider and fainter a few times over;
    // and each of the two pins it joins has a ring around it.
    let stands_out = |harness: &Bench<'_>| {
        let lines = along(harness, end);
        let itself = lines.iter().filter(|line| line.color == colour).count();
        let wider = lines.iter().any(|line| line.color == colour && line.width > width);
        let glow = lines.iter().filter(|line| line.color == colour.gamma_multiply(0.25) && line.width > width);
        let ringed = [start, end].map(|end| rings(harness, end)) == ends.map(|rings| rings + 1);
        match (lines.len(), itself, wider, glow.count(), ringed) {
            (1, 1, false, 0, false) => false,
            (5, 1, true, 4, true) => true,
            other => panic!("a wire stands out or it does not: {other:?}"),
        }
    };
    assert!(!stands_out(&harness));
    click(&mut harness, middle, PointerButton::Primary);
    harness.hover_at(beside);
    harness.run_steps(4);
    assert!(stands_out(&harness), "the wire that was clicked stands out");

    // A click beside the cards lets it go.
    click(&mut harness, beside, PointerButton::Primary);
    harness.run_steps(4);
    assert!(!stands_out(&harness), "a click beside the cards lets the wire go");

    // And so does a click on the wire itself, once it stands out.
    for chosen in [true, false] {
        click(&mut harness, middle, PointerButton::Primary);
        harness.hover_at(beside);
        harness.run_steps(4);
        assert_eq!(stands_out(&harness), chosen);
    }
    Ok(())
}
