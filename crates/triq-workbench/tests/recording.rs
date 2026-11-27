//! Recording: while it is on, every message that comes in is written to a file of its topic,
//! a line for each with when it was sent and its numbers. Of everything that is sent on the
//! machine, or of what has a number on a chart.
#[path = "support/scene.rs"]
mod scene;
use scene::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use triq_workbench::recording::{Recording, What, file_of, folder_for, heading, row};
use triq_workbench::signals::{Signals, Wanted};

fn pose(x: f32) -> Pose {
    Pose { translation: [x, 0.0, 0.0], rotation: [0.0, 0.0, 0.0, 1.0] }
}

/// A folder of a test's own, which is not there yet.
fn nowhere(tag: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("triq-recording-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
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
    // Its first line names the columns: when a message was sent, and each of its numbers.
    let names = ["translation[0]".to_owned(), "header.width".to_owned(), "odd, name".to_owned()];
    assert_eq!(heading(&names), "time,translation[0],header.width,\"odd, name\"");
    // A line for each message: the time to the microsecond, and each number as it is, whole.
    // A number that the message does not have leaves its place empty.
    assert_eq!(row(1_700_000_000.123_456_7, &[Some(1.5), None, Some(-0.1)]), "1700000000.123457,1.5,,-0.1");
    assert_eq!(row(2.0, &[Some(1e-7), Some(f64::NAN), Some(3.0)]), "2.000000,0.0000001,NaN,3");

    // A recording is a folder of its own in the folder it is put in: one that is there is not written into.
    let location = nowhere("names");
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
    let folder = nowhere("all").join("first");
    assert!(signals.recording().is_none());

    // Everything on the machine: nothing needs to be watched for it. The workbench reads what it records.
    signals.record(Some(Recording { folder: folder.clone(), what: What::All }));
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
    let folder = nowhere("charts").join("some");
    signals.record(Some(Recording { folder: folder.clone(), what: What::Charts }));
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
    signals.record(Some(Recording { folder: file.join("under"), what: What::Charts }));
    assert!(wait_for(|| signals.recording().is_some_and(|recording| recording.problem.is_some())));
    Ok(())
}
