//! The recorder's button and what is beside it, in the row over the charts: of what it records,
//! what the recording is called and the folder it is put in, and how the recording stands.
#[path = "support/charts.rs"]
mod charts;
#[path = "support/scene.rs"]
mod scene;
#[path = "support/window.rs"]
mod window;
use charts::*;
use egui_kittest::kittest::Queryable;
use scene::*;
use std::path::PathBuf;
use triq_workbench::charts::Charts;
use triq_workbench::egui::{self, Key, Modifiers, accesskit::Role};
use triq_workbench::recording::{Recorder, What, file_of};
use window::*;

fn pose(x: f32) -> Pose {
    Pose { translation: [x, 0.0, 0.0], rotation: [0.0, 0.0, 0.0, 1.0] }
}

/// A folder of a test's own, which is not there yet, and is gone again when the test is over:
/// a recording of everything on a machine where a camera runs is large.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn nowhere(tag: &str) -> Scratch {
    let folder = std::env::temp_dir().join(format!("triq-recorder-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    Scratch(folder)
}

/// How many messages of a topic a recording has by now, if it has a file of it.
fn written(folder: &std::path::Path, topic: &str) -> Option<usize> {
    let text = std::fs::read_to_string(folder.join(file_of(topic))).ok()?;
    Some(text.lines().count().saturating_sub(1))
}

/// Write in a box of the recorder's drop-down, in place of what is written there.
fn write(harness: &mut Window<'_>, field: &str, words: &str) {
    harness.get_by_role_and_label(Role::TextInput, field).click();
    harness.run_steps(2);
    key(harness, Modifiers::COMMAND, Key::A);
    key(harness, Modifiers::NONE, Key::Backspace);
    harness.event(egui::Event::Text(words.to_owned()));
    harness.run_steps(4);
}

#[test]
fn record_writes_what_comes_in_to_the_folder_that_is_chosen_under_the_name_that_is_given() -> triq::Result {
    let _alone = alone();
    let scene = Scene::new()?;
    let sensor = format!("{}/imu/pose", scene.robot.name());
    let mut harness = arranging(&scene, Charts::default())?;
    let scratch = nowhere("button");
    let location = scratch.0.clone();
    for inside in ["flights", "bench"] {
        // Made as the workbench makes its own folders: see `make`, and why.
        triq_workbench::recording::make(&location.join(inside)).unwrap();
    }
    // Until it is told otherwise it records what is on the charts, into a folder of the
    // person's own, under the time it begins.
    let usual = harness.state().charts.recorder();
    assert_eq!(
        (usual.recording, usual.what, usual.folder.as_str(), usual.name.as_str()),
        (false, What::Charts, "~/triq-recordings", "")
    );

    // Beside the button, a drop-down: of what it records, what it is called, and where it
    // is put. The folders in that place are listed, to go into.
    harness.get_by_label("of what, and where").click();
    harness.run_steps(3);
    write(&mut harness, "In the folder", &location.display().to_string());
    assert!(harness.query_by_label("bench").is_some(), "the folders in it are listed");
    harness.get_by_label("flights").click();
    harness.run_steps(3);
    assert_eq!(harness.state().charts.recorder().folder, location.join("flights").display().to_string());
    // And out of it again, to the folder it is in.
    harness.get_by_label("Up").click();
    harness.run_steps(3);
    assert_eq!(harness.state().charts.recorder().folder, location.display().to_string());
    harness.get_by_label("flights").click();
    write(&mut harness, "Called", "first try");
    harness.get_by_label("everything that is sent on this machine").click();
    harness.run_steps(3);
    let told = harness.state().charts.recorder();
    assert_eq!((told.what, told.name.as_str(), told.recording), (What::All, "first try", false));
    // What is recorded here is the sensor alone: everything on a machine where other programs
    // run, a camera among them, is more than a test wants written.
    let chosen = [sensor.clone()].into();
    harness.state_mut().charts.set_recorder(Recorder { what: What::Chosen, chosen, ..told });
    harness.run_steps(2);

    // Record: from then on what comes in is written there, and the row over the charts says so.
    harness.get_by_label("Record").click();
    harness.run_steps(3);
    let folder = location.join("flights").join("first_try");
    assert!(wait_for(|| harness.state().signals.recording().is_some_and(|recording| recording.folder == folder)));
    assert!(until_shown(&mut harness, &format!("recording into {}", folder.display())));
    let came = wait_for(|| {
        scene.imu.pose.send(pose(2.0)).expect("send");
        written(&folder, &sensor).is_some_and(|messages| messages >= 3)
    });
    assert!(came, "{:?}", harness.state().signals.recording());
    // A picture, for a human to look at. Drawing it needs a GPU.
    harness.run_steps(3);
    match harness.render() {
        Ok(image) => {
            image.save(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("recorder.png")).expect("save a picture")
        }
        Err(reason) => eprintln!("no picture: {reason}"),
    }
    // Pressed again, it stops; and the next of the same name has a folder of its own.
    harness.get_by_label("Record").click();
    harness.run_steps(3);
    assert!(wait_for(|| harness.state().signals.recording().is_none()));
    assert!(!harness.state().charts.recorder().recording);
    harness.get_by_label("Record").click();
    harness.run_steps(3);
    let second = location.join("flights").join("first_try-2");
    assert!(wait_for(|| harness.state().signals.recording().is_some_and(|recording| recording.folder == second)));

    // It is told the same as by its button from elsewhere: as a triq command tells it.
    let stop = Recorder { recording: false, ..harness.state().charts.recorder() };
    harness.state_mut().charts.set_recorder(stop);
    harness.run_steps(3);
    assert!(wait_for(|| harness.state().signals.recording().is_none()));
    Ok(())
}

/// Draw frames until something is written in the window.
fn until_shown(harness: &mut Window<'_>, words: &str) -> bool {
    wait_for(|| {
        harness.step();
        harness.query_all_by_label_contains(words).next().is_some()
    })
}

/// What a runtime reports of the settings of its node `recorder`.
fn settings_of(runtime: &str) -> Option<serde_json::Value> {
    let reported = triq::Remote::open(runtime).and_then(|remote| remote.inventory()).ok()?;
    Some(reported.nodes.into_iter().find(|node| node.name == "recorder")?.params)
}

#[test]
fn a_triq_command_tells_the_recorder_what_its_button_does() -> triq::Result {
    use serde_json::json;
    use triq_workbench::reach::Reach;
    // The workbench is a runtime, called `workbench` where it is alone, and its recorder is a
    // node of that runtime: its settings are what the button and what is beside it say.
    let name = unique("bench");
    let (mut reach, mut charts) = (Reach::open_as(&name)?, Charts::default());
    reach.sync(&mut charts, None);
    assert_eq!(reach.name(), name);
    let usual =
        json!({ "recording": false, "what": "charts", "folder": "~/triq-recordings", "name": "", "chosen": [] });
    assert_eq!(settings_of(&name), Some(usual));

    // As `triq change workbench/recorder '{"recording": true, "name": "by-command"}'` asks it:
    // the settings that are named are changed, and the button is down.
    let remote = triq::Remote::open(&name)?;
    remote.change_params("recorder", json!({ "recording": true, "name": "by-command", "what": "all" }))?;
    reach.sync(&mut charts, None);
    let told = charts.recorder();
    assert_eq!(
        (told.recording, told.name.as_str(), told.what, told.folder.as_str()),
        (true, "by-command", What::All, "~/triq-recordings")
    );
    // What its button is told is what the node reports from then on.
    charts.set_recorder(Recorder { recording: false, name: "by-hand".to_owned(), ..told });
    reach.sync(&mut charts, None);
    reach.sync(&mut charts, None);
    assert_eq!(settings_of(&name).unwrap()["recording"], json!(false));
    assert_eq!(settings_of(&name).unwrap()["name"], json!("by-hand"));
    assert!(!charts.recorder().recording, "and it stays as the button left it");
    // A setting it does not have is refused, and nothing is changed.
    assert!(remote.change_params("recorder", json!({ "loudness": 3 })).is_err());
    reach.sync(&mut charts, None);
    assert_eq!(charts.recorder().name, "by-hand");

    // There is one recorder. Another of its kind is not kept, and one that is removed is there again.
    remote.spawn("recorder", "second", triq::Placement::Dedicated, json!(null))?;
    reach.sync(&mut charts, None);
    let nodes = |runtime: &str| -> Vec<String> {
        let reported = triq::Remote::open(runtime).and_then(|remote| remote.inventory()).expect("what it reports");
        reported.nodes.into_iter().map(|node| node.name).collect()
    };
    assert!(wait_for(|| nodes(&name) == ["recorder"]), "{:?}", nodes(&name));
    remote.remove("recorder")?;
    reach.sync(&mut charts, None);
    assert!(wait_for(|| nodes(&name) == ["recorder"]), "{:?}", nodes(&name));
    assert_eq!(settings_of(&name).unwrap()["name"], json!("by-hand"));

    // A second workbench on the machine is called by the next name that is free.
    let other = Reach::open_as(&name)?;
    assert_eq!(other.name(), format!("{name}2"));
    Ok(())
}

#[test]
fn that_it_records_is_not_kept_for_the_next_run() {
    let mut charts = Charts::default();
    let chosen = ["robot/imu/pose".to_owned()].into();
    let (folder, name) = ("/somewhere".to_owned(), "kept".to_owned());
    let told = Recorder { recording: true, what: What::Chosen, folder, name, chosen };
    charts.set_recorder(told.clone());
    let kept = serde_json::to_string(&charts).expect("the charts as they are kept");
    let again: Charts = serde_json::from_str(&kept).expect("the charts as they were kept");
    assert_eq!(again.recorder(), Recorder { recording: false, ..told });
}

/// The whole workbench: its recorder is told by a command, and records with the charts out of sight.
#[test]
fn the_workbench_records_at_a_command_whether_its_charts_are_drawn_or_not() -> triq::Result {
    use egui_kittest::Harness;
    use serde_json::json;
    use triq_workbench::Workbench;
    use triq_workbench::feed::Feed;
    use triq_workbench::reach::Reach;
    let scene = Scene::new()?;
    let scratch = nowhere("command");
    let (name, location) = (unique("bench"), scratch.0.clone());
    let reach = Reach::open_as(&name)?;
    let mut harness = Harness::builder().with_size(egui::vec2(1500.0, 900.0)).wgpu().build_ui_state(
        |ui, bench: &mut Workbench| bench.show(ui),
        Workbench::new(Feed::start(|| {})?).reachable(reach),
    );
    harness.run_steps(3);
    // The window of the charts is closed: nothing of them is drawn.
    switch(&harness, "Charts").click();
    harness.run_steps(3);
    assert!(bar(&harness, "Charts").is_none());

    // As `triq change <workbench>/recorder '{...}'` asks.
    let sensor = format!("{}/imu/pose", scene.robot.name());
    let (folder, chosen) = (location.display().to_string(), [&sensor]);
    let told = json!({ "recording": true, "what": "chosen", "chosen": chosen, "folder": folder, "name": "asked" });
    triq::Remote::open(&name)?.change_params("recorder", told)?;
    let came = wait_for(|| {
        harness.step();
        scene.imu.pose.send(pose(4.0)).expect("send");
        written(&location.join("asked"), &sensor).is_some_and(|messages| messages >= 3)
    });
    assert!(came && harness.state().charts().recorder().recording, "{:?}", harness.state().charts().recorder());
    // And stops at a command: the node says how many messages were written while it was on.
    triq::Remote::open(&name)?.change_params("recorder", json!({ "recording": false }))?;
    assert!(wait_for(|| {
        harness.step();
        !harness.state().charts().recorder().recording
    }));
    let reported = triq::Remote::open(&name)?.inventory()?;
    let recorder = reported.nodes.iter().find(|node| node.name == "recorder").expect("its recorder");
    assert!(recorder.outputs[0].port.name == "written" && recorder.outputs[0].sent > 0, "{:?}", recorder.outputs);
    Ok(())
}

#[test]
fn an_output_is_chosen_for_the_recorder_in_the_list_of_numbers_or_by_a_command() -> triq::Result {
    use serde_json::json;
    let _alone = alone();
    let scene = Scene::new()?;
    let (sensor, smooth) =
        (format!("{}/imu/pose", scene.robot.name()), format!("{}/smoother/smooth", scene.robot.name()));
    let mut harness = arranging(&scene, Charts::default())?;
    let scratch = nowhere("chosen");
    let location = scratch.0.clone();
    harness.state_mut().charts.set_recorder(Recorder {
        folder: location.display().to_string(),
        name: "picked".to_owned(),
        ..Recorder::default()
    });

    // Every output in the list has a button that chooses it for the recorder. Pressed, the
    // recorder records what is chosen: that output, and no other.
    unfold(&mut harness, &sensor);
    let on = |harness: &Window<'_>, output: &str| {
        // The button under the output's own name: the nearest below it.
        let name = harness.query_all_by_label(output).min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
        let under = name.expect("the output in the list").rect().bottom();
        let buttons = harness.query_all_by_role_and_label(Role::Button, "record this");
        let below = buttons.filter(|button| button.rect().top() >= under - 1.0);
        below.min_by(|a, b| a.rect().top().total_cmp(&b.rect().top())).expect("its button").rect().center()
    };
    let at = on(&harness, &sensor);
    click(&mut harness, at, egui::PointerButton::Primary);
    harness.run_steps(3);
    let told = harness.state().charts.recorder();
    assert_eq!((told.what, told.chosen.iter().collect::<Vec<_>>()), (What::Chosen, vec![&sensor]));

    // What is beside the recorder's button says which are chosen, and takes one out again.
    harness.get_by_label("of what, and where").click();
    harness.run_steps(3);
    assert!(harness.query_by_label("the outputs that are chosen").is_some());
    harness.get_by_role_and_label(Role::Button, format!("{sensor} ×").as_str()).click();
    harness.run_steps(3);
    assert!(harness.state().charts.recorder().chosen.is_empty());
    let at = on(&harness, &sensor);
    click(&mut harness, at, egui::PointerButton::Primary);
    harness.run_steps(3);

    // Recorded, it has the files of that output alone.
    harness.get_by_label("Record").click();
    harness.run_steps(3);
    let folder = location.join("picked");
    let came = wait_for(|| {
        scene.imu.pose.send(pose(2.0)).expect("send");
        harness.step();
        written(&folder, &sensor).is_some_and(|messages| messages >= 3)
    });
    assert!(came, "{:?}", harness.state().signals.recording());
    assert!(written(&folder, &smooth).is_none());
    harness.get_by_label("Record").click();
    harness.run_steps(3);
    assert!(wait_for(|| harness.state().signals.recording().is_none()));

    // A command chooses as the buttons do: as `triq change workbench/recorder` sends it.
    let asked: Recorder = serde_json::from_value(json!({ "what": "chosen", "chosen": [smooth] })).expect("settings");
    assert_eq!((asked.what, asked.chosen.len(), asked.recording), (What::Chosen, 1, false));
    Ok(())
}
