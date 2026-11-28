//! How fast the window is drawn: the row at its top says how many frames a second, small and
//! grey, beside what it says of the machine and of what went wrong.
#[path = "support/scene.rs"]
mod scene;
#[path = "support/window.rs"]
mod window;
use egui_kittest::kittest::{NodeT, Queryable};
use window::*;

#[test]
fn the_top_of_the_window_says_how_many_frames_a_second_it_is_drawn_at() -> triq::Result {
    let mut harness = open()?;
    // Nothing is said of it before two frames were drawn: there is nothing to count yet.
    harness.run_steps(8);
    let said = harness.query_all_by_label_contains("frames a second").next().expect("how fast it is drawn");
    let node = said.accesskit_node();
    let words = node.value().or(node.label()).unwrap_or_default();
    // The harness lets a quarter of a second pass with every frame it draws: four a second.
    assert_eq!(words, "4 frames a second");
    // It is in the row at the top, after the names of the windows and what is on the machine.
    let (charts, machine) = (switch(&harness, "Charts").rect(), harness.get_by_label_contains("runtimes, ").rect());
    assert!((said.rect().center().y - charts.center().y).abs() < 4.0 && said.rect().left() > machine.right());
    // And small: lower than the words beside it.
    assert!(said.rect().height() < machine.height(), "{} against {}", said.rect().height(), machine.height());
    Ok(())
}
