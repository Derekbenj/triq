//! Recording: while it is on, every message that comes in is written to the files of its
//! topic: a line for each with when it was sent and its numbers, and its bytes as they were
//! sent, with what those are. Of everything that is sent on the machine, of what has a number on
//! a chart, or of the outputs that are chosen.
#[path = "support/scene.rs"]
mod scene;
use scene::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use triq::prelude::*;
use triq_workbench::recording::{Recording, What, about_of, bytes_of, file_of, folder_for, heading, row};
use triq_workbench::signals::{Signals, Wanted};

/// What travels beside a picture: how many pixels across and down it is.
#[derive(Debug, Clone, Copy, Default, ZeroCopySend, Fields)]
#[repr(C)]
#[type_name("Frame")]
struct Frame {
    width: u32,
    height: u32,
}

#[derive(Ports)]
struct CameraPorts {
    image: Output<[u8], Frame>,
}

/// A recording of everything, of what is on the charts, or of some outputs, into a folder.
fn recording(folder: &std::path::Path, what: What, chosen: &[&String]) -> Recording {
    Recording { folder: folder.to_owned(), what, chosen: chosen.iter().map(|output| (*output).clone()).collect() }
}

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
    let folder = std::env::temp_dir().join(format!("triq-recording-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    Scratch(folder)
}

/// The lines of a recording's file of one topic: its heading, and its rows as numbers.
fn recorded(folder: &std::path::Path, topic: &str) -> Option<(String, Vec<Vec<f64>>)> {
    let text = std::fs::read_to_string(folder.join(file_of(topic))).ok()?;
    let mut lines = text.lines();
    let heading = lines.next()?.to_owned();
    let numbers = |line: &str| line.split(',').map(|cell| cell.parse().unwrap_or(f64::NAN)).collect();
    Some((heading, lines.map(numbers).collect()))
}

#[test]
fn a_recording_is_files_of_lines_that_other_programs_read() {
    // A file for each topic, called by it: a name that is one file's, whatever is in the topic's.
    assert_eq!(file_of("robot/imu/pose"), "robot.imu.pose.csv");
    assert_eq!(file_of("a topic: of/another program"), "a_topic__of.another_program.csv");
    // Beside it, the bytes of its messages, and what those are.
    assert_eq!(
        (bytes_of("robot/imu/pose"), about_of("robot/imu/pose")),
        ("robot.imu.pose.raw".into(), "robot.imu.pose.json".into())
    );
    // Its first line names the columns: when a message was sent, and each of its numbers.
    let names = ["translation[0]".to_owned(), "header.width".to_owned(), "odd, name".to_owned()];
    assert_eq!(heading(&names), "time,translation[0],header.width,\"odd, name\"");
    // A line for each message: the time to the microsecond, and each number as it is, whole.
    // A number that the message does not have leaves its place empty.
    assert_eq!(row(1_700_000_000.123_456_7, &[Some(1.5), None, Some(-0.1)]), "1700000000.123457,1.5,,-0.1");
    assert_eq!(row(2.0, &[Some(1e-7), Some(f64::NAN), Some(3.0)]), "2.000000,0.0000001,NaN,3");

    // A recording is a folder of its own in the folder it is put in: one that is there is not written into.
    let scratch = nowhere("names");
    let location = scratch.0.clone();
    assert_eq!(folder_for(&location, "flight"), location.join("flight"));
    triq_workbench::recording::make(&location.join("flight")).unwrap();
    assert_eq!(folder_for(&location, "flight"), location.join("flight-2"));
    triq_workbench::recording::make(&location.join("flight-2")).unwrap();
    assert_eq!(folder_for(&location, "flight"), location.join("flight-3"));
    // Without a name it is called by the time it begins, and a name is kept to what a folder may be called.
    let timed = folder_for(&location, "  ");
    let name = timed.file_name().unwrap().to_string_lossy().into_owned();
    assert!(
        name.len() == 19
            && name.starts_with("20")
            && name.chars().all(|letter| letter.is_ascii_digit() || "-_".contains(letter)),
        "{name}"
    );
    assert_eq!(folder_for(&location, "a/b: c"), location.join("a_b__c"));
}

#[test]
fn every_message_that_comes_in_is_written_while_a_recording_is_on() -> triq::Result {
    let scene = Scene::new()?;
    let (sensor, smooth) =
        (format!("{}/imu/pose", scene.robot.name()), format!("{}/smoother/smooth", scene.robot.name()));
    let signals = Signals::start()?;
    assert!(wait_for(|| signals.topics().iter().any(|topic| topic.name == sensor)), "the topic is listed");
    let scratch = nowhere("all");
    let folder = scratch.0.join("first");
    assert!(signals.recording().is_none());

    // Everything on the machine: nothing needs to be watched for it. The workbench reads what it records.
    signals.record(Some(recording(&folder, What::All, &[])));
    assert!(wait_for(|| scene.imu.pose.subscribers() == 2), "the sensor is read");
    assert!(wait_for(|| signals.recording().is_some()));
    for x in 1..=20 {
        scene.imu.pose.send(pose(x as f32))?;
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    // What the filter makes of them is recorded as well: every topic has a file of its own.
    assert!(wait_for(|| {
        let written = |topic: &str| recorded(&folder, topic).is_some_and(|(_, rows)| rows.len() >= 20);
        written(&sensor) && written(&smooth)
    }));
    let progress = signals.recording().expect("it is on");
    assert!(progress.folder == folder && progress.messages >= 40 && progress.problem.is_none(), "{progress:?}");
    let (heading, rows) = recorded(&folder, &sensor).unwrap();
    assert_eq!(
        heading,
        "time,translation[0],translation[1],translation[2],rotation[0],rotation[1],rotation[2],rotation[3]"
    );
    assert_eq!(rows.iter().map(|row| row[1]).collect::<Vec<_>>(), (1..=20).map(f64::from).collect::<Vec<_>>());
    // When each was sent, in order, by the clock of the machine; and its other numbers.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64();
    assert!(rows.windows(2).all(|pair| pair[0][0] < pair[1][0]) && (now - rows[19][0]).abs() < 30.0);
    assert!(rows.iter().all(|row| row.len() == 8 && row[7] == 1.0));

    // Turned off, nothing more is written, and what nobody looks at is no longer read.
    signals.record(None);
    assert!(wait_for(|| signals.recording().is_none() && scene.imu.pose.subscribers() == 1));
    scene.imu.pose.send(pose(99.0))?;
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert_eq!(recorded(&folder, &sensor).unwrap().1.len(), 20);
    Ok(())
}

#[test]
fn a_recording_of_what_is_on_the_charts_has_those_topics_alone() -> triq::Result {
    let scene = Scene::new()?;
    let (sensor, smooth) =
        (format!("{}/imu/pose", scene.robot.name()), format!("{}/smoother/smooth", scene.robot.name()));
    let signals = Signals::start()?;
    // A number of the sensor is on a chart; the filter's output is only open in the list.
    let on_a_chart: Wanted = BTreeMap::from([
        (sensor.clone(), BTreeSet::from(["translation[0]".to_owned()])),
        (smooth.clone(), BTreeSet::new()),
    ]);
    signals.watch(on_a_chart);
    assert!(wait_for(|| signals.watched(&sensor).is_some() && signals.watched(&smooth).is_some()));
    let scratch = nowhere("charts");
    let folder = scratch.0.join("some");
    signals.record(Some(recording(&folder, What::Charts, &[])));
    assert!(wait_for(|| signals.recording().is_some()));
    let written = wait_for(|| {
        scene.imu.pose.send(pose(3.0)).expect("send");
        recorded(&folder, &sensor).is_some_and(|(_, rows)| rows.len() >= 5)
    });
    assert!(
        written,
        "{:?}, {:?}",
        signals.recording(),
        std::fs::read_dir(&folder).map(|all| all.flatten().map(|each| each.file_name()).collect::<Vec<_>>())
    );
    // The whole message of a topic that has a number on a chart, and nothing of the other.
    let (heading, rows) = recorded(&folder, &sensor).unwrap();
    assert!(heading.ends_with("rotation[3]") && rows.iter().all(|row| row[1] == 3.0 && row[7] == 1.0));
    assert!(recorded(&folder, &smooth).is_none());
    assert_eq!(signals.recording().unwrap().topics, 1);

    // A folder that cannot be made is said, and nothing is recorded.
    signals.record(None);
    assert!(wait_for(|| signals.recording().is_none()));
    let file = folder.with_file_name("a-file");
    std::fs::write(&file, "in the way").unwrap();
    signals.record(Some(recording(&file.join("under"), What::Charts, &[])));
    assert!(wait_for(|| signals.recording().is_some_and(|recording| recording.problem.is_some())));
    Ok(())
}

#[test]
fn the_bytes_of_every_message_are_written_as_they_were_sent_with_what_they_are() -> triq::Result {
    let scene = Scene::new()?;
    let camera: CameraPorts = scene.robot.attach("camera")?;
    let (sensor, image) = (format!("{}/imu/pose", scene.robot.name()), format!("{}/camera/image", scene.robot.name()));
    let signals = Signals::start()?;
    let listed = |name: &String| signals.topics().iter().any(|topic| topic.name == *name);
    assert!(wait_for(|| listed(&sensor) && listed(&image)), "the topics are listed");
    // Of these two topics alone: other programs on the machine may send far more than a test wants.
    let scratch = nowhere("bytes");
    let folder = scratch.0.join("as-sent");
    signals.record(Some(recording(&folder, What::Chosen, &[&sensor, &image])));
    assert!(wait_for(|| scene.imu.pose.subscribers() == 2 && camera.image.subscribers() == 1), "both are read");
    for x in 1..=5 {
        scene.imu.pose.send(pose(x as f32))?;
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    // Two pictures, of two pixels and of three, four bytes to a pixel: lists of different lengths.
    camera.image.send_slice_with(&[1, 2, 3, 4, 5, 6, 7, 8], Frame { width: 2, height: 1 })?;
    std::thread::sleep(std::time::Duration::from_millis(20));
    camera.image.send_slice_with(&[9; 12], Frame { width: 1, height: 3 })?;
    let rows = |topic: &str| recorded(&folder, topic).map_or(0, |(_, rows)| rows.len());
    assert!(wait_for(|| rows(&sensor) == 5 && rows(&image) == 2), "{:?}", signals.recording());
    signals.record(None);
    assert!(wait_for(|| signals.recording().is_none()));

    // The bytes of a topic's messages, one after another with nothing between: a message that
    // is no list is always as many, so the fifth begins four of them in.
    let bytes = std::fs::read(folder.join(bytes_of(&sensor)))?;
    assert_eq!(bytes.len(), 5 * size_of::<Pose>());
    let first_number = |message: &[u8]| f32::from_ne_bytes(*message.first_chunk().expect("four bytes"));
    assert_eq!(bytes.chunks(size_of::<Pose>()).map(first_number).collect::<Vec<_>>(), [1.0, 2.0, 3.0, 4.0, 5.0]);
    // Pictures are their pixels, as a program that makes a film of them takes them.
    let pixels = std::fs::read(folder.join(bytes_of(&image)))?;
    assert_eq!(pixels, [&[1, 2, 3, 4, 5, 6, 7, 8][..], &[9; 12][..]].concat());
    // The file of lines has a line for each message, in the same order: there, how long each
    // list is says where its bytes begin and end, and what was beside it is written out.
    let (heading, lines) = recorded(&folder, &image).expect("its file of lines");
    assert_eq!(heading, "time,length,[0],header.width,header.height");
    let numbers: Vec<&[f64]> = lines.iter().map(|line| &line[1..]).collect();
    assert_eq!(numbers, [[8.0, 1.0, 2.0, 1.0], [12.0, 9.0, 1.0, 3.0]]);

    // And a third file says what the bytes are, for a program that was not built with the type:
    // the topic, what a message is called and how many bytes it is, whether a message is a
    // list of those, and where its numbers lie, and those of what travels beside it.
    let about = |topic: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(folder.join(about_of(topic))).expect("the file")).expect("JSON")
    };
    let (pose, picture) = (about(&sensor), about(&image));
    assert_eq!((pose["topic"].as_str(), pose["message"].as_str()), (Some(sensor.as_str()), Some("Pose")));
    assert_eq!((pose["list"].as_bool(), pose["size"].as_u64()), (Some(false), Some(size_of::<Pose>() as u64)));
    assert_eq!(pose["numbers"][1], serde_json::json!({ "name": "translation[1]", "at": 4, "kind": "F32" }));
    assert_eq!(pose["numbers"].as_array().map(Vec::len), Some(7));
    assert_eq!(
        (picture["message"].as_str(), picture["list"].as_bool(), picture["size"].as_u64()),
        (Some("u8"), Some(true), Some(1))
    );
    let beside: Vec<(&str, &str)> = picture["header"]
        .as_array()
        .expect("what is beside a picture")
        .iter()
        .map(|number| (number["name"].as_str().unwrap(), number["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(beside, [("width", "U32"), ("height", "U32")]);
    Ok(())
}

#[test]
fn a_recording_of_the_outputs_that_are_chosen_has_those_alone() -> triq::Result {
    let scene = Scene::new()?;
    let (sensor, smooth) =
        (format!("{}/imu/pose", scene.robot.name()), format!("{}/smoother/smooth", scene.robot.name()));
    let signals = Signals::start()?;
    assert!(wait_for(|| signals.topics().iter().any(|topic| topic.name == sensor)), "the topic is listed");
    // Nobody looks at it: it is on no chart, and not open in the list. It is read for the recording.
    let scratch = nowhere("chosen");
    let folder = scratch.0.join("one");
    signals.record(Some(recording(&folder, What::Chosen, &[&sensor])));
    assert!(wait_for(|| scene.imu.pose.subscribers() == 2), "the sensor is read");
    let written = wait_for(|| {
        scene.imu.pose.send(pose(6.0)).expect("send");
        recorded(&folder, &sensor).is_some_and(|(_, rows)| rows.len() >= 5)
    });
    assert!(written, "{:?}", signals.recording());
    // Its three files, and nothing of what the filter makes of it, which was not chosen.
    let mut files: Vec<String> =
        std::fs::read_dir(&folder)?.flatten().map(|file| file.file_name().to_string_lossy().into_owned()).collect();
    files.sort();
    assert_eq!(files, [file_of(&sensor), about_of(&sensor), bytes_of(&sensor)]);
    assert!(recorded(&folder, &smooth).is_none());
    assert_eq!(signals.recording().unwrap().topics, 1);
    signals.record(None);
    assert!(wait_for(|| signals.recording().is_none() && scene.imu.pose.subscribers() == 1), "and is let go of");
    Ok(())
}
