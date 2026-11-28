//! What is typed into a box that searches a list: words, each of which is to be found, and
//! each of which is a pattern.
use triq_workbench::search::Search;

fn finds(typed: &str, name: &str, about: &str) -> bool {
    Search::new(typed).finds(name, about)
}

#[test]
fn each_word_that_is_typed_is_to_be_found_in_the_name_or_under_it() {
    // With nothing typed, everything is among what is searched for.
    assert!(finds("", "robot/imu/pose", "output") && finds("   ", "robot/imu/pose", "output"));
    // A word is somewhere in the name, or in what is said under it, in capitals or not.
    assert!(finds("imu", "robot/imu/pose", "output") && finds("OUT", "robot/imu/pose", "output"));
    assert!(finds("Robot", "ROBOT/imu/pose", "output") && !finds("viewer", "robot/imu/pose", "output"));
    // Of several words, each is: wherever, and in whatever order.
    assert!(finds("pose  IMU output", "robot/imu/pose", "output"));
    assert!(!finds("pose viewer", "robot/imu/pose", "output"));
}

#[test]
fn a_word_is_a_pattern_as_the_tool_reads_one() {
    let state = "quadcopter/bravo.body/state";
    // One of several, and where a name begins and where it ends.
    assert!(finds("alpha|bravo", state, "") && !finds("alpha|charlie", state, ""));
    assert!(finds("^quad.*state$", state, "") && !finds("^bravo", state, "") && !finds("body$", state, ""));
    assert!(finds("\\.(body|cascade)/", state, "") && finds("^QUADCOPTER/", state, ""), "in capitals or not");
    // It is looked for in the name and in what is said under it, each by itself.
    assert!(finds("^from", "desk/viewer/pose", "from robot/imu/pose") && !finds("pose.*from", "a/pose", "from b"));
    // Each of several words is one, and each is to be found.
    assert!(finds("^quad (state|mounts)$", state, "") && !finds("^quad (wrench|mounts)$", state, ""));
}

#[test]
fn a_word_is_also_looked_for_as_it_is_written() {
    // As a pattern, `position[1]` is `position1`. It finds what is called `position[1]` too.
    assert!(finds("position[1]", "motion position[1]", "") && finds("position[1]", "position1", ""));
    assert!(!finds("position[2]", "motion position[1]", ""));
    // And a word that is no pattern, as one is while it is typed, is looked for as written.
    assert!(finds("POSITION[", "motion position[1]", "") && finds("(body", "a (body)", ""));
    assert!(!finds("(alpha|bravo", "quadcopter/bravo.body/state", ""));
}
