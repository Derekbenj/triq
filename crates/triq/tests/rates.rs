//! How fast samples pass through every port, worked out from reports of the machine.
#[path = "support/helpers.rs"]
mod helpers;
use helpers::*;
use std::time::Duration;
use triq::prelude::*;
use triq::{Inventory, Rates, Reading, seconds_between};

#[derive(Ports)]
struct Sensor {
    pose: Output<Pose>,
}

#[derive(Ports)]
#[allow(dead_code)]
struct Filter {
    raw: Input<Pose>,
    smooth: Output<Pose>,
}

#[derive(Ports)]
#[allow(dead_code)]
struct Viewer {
    pose: Input<Pose>,
    image: Input<Pose>,
}

/// A sensor in one runtime, and in another a viewer that hears it.
struct Scene {
    robot: Runtime,
    desk: Runtime,
    imu: Sensor,
    viewer: Viewer,
}

impl Scene {
    fn new() -> triq::Result<Self> {
        let (robot, desk) = (Runtime::new(&unique("robot"))?, Runtime::new(&unique("desk"))?);
        let (imu, viewer): (Sensor, Viewer) = (robot.attach("imu")?, desk.attach("viewer")?);
        // Its other input, for images, is connected to nothing.
        desk.connect(&format!("{}/imu/pose", robot.name()), "viewer/pose")?;
        let live =
            || desk.inventory().nodes[0].inputs.iter().flat_map(|input| &input.sources).any(|from| from.connected);
        assert!(wait_for(live), "the viewer hears the sensor");
        Ok(Self { robot, desk, imu, viewer })
    }

    /// What the two runtimes report, the desk first.
    fn machine(&self) -> Vec<Inventory> {
        vec![self.desk.inventory(), self.robot.inventory()]
    }

    /// Send so many samples, and have the viewer take them.
    fn send(&self, samples: usize) -> triq::Result {
        for _ in 0..samples {
            self.imu.pose.send(Pose::default())?;
        }
        assert_eq!(collect(&self.viewer.pose, samples).len(), samples);
        Ok(())
    }
}

/// Pretend each runtime took its second reading this long after its first,
/// and that the newest sample of every port was sent just as it did.
fn later(before: &[Inventory], mut after: Vec<Inventory>, elapsed: [Duration; 2]) -> Vec<Inventory> {
    for ((after, before), elapsed) in after.iter_mut().zip(before).zip(elapsed) {
        after.taken_ns = before.taken_ns + elapsed.as_nanos() as u64;
        for node in &mut after.nodes {
            let sources = node.inputs.iter_mut().flat_map(|input| &mut input.sources);
            sources.filter(|source| source.received > 0).for_each(|source| source.sent_ns = after.taken_ns);
            node.outputs.iter_mut().filter(|output| output.sent > 0).for_each(|output| output.sent_ns = after.taken_ns);
        }
    }
    after
}

/// The machine as it would be reported so long after `base` was: every counter of samples at
/// `count`, and the newest of them sent so long after. Both times are in nanoseconds.
fn report(base: &[Inventory], after: u64, count: u64, sent: u64) -> Vec<Inventory> {
    let mut machine = base.to_vec();
    for inventory in &mut machine {
        let began = inventory.taken_ns;
        inventory.taken_ns = began + after;
        for node in &mut inventory.nodes {
            for source in node.inputs.iter_mut().flat_map(|input| &mut input.sources) {
                (source.received, source.sent_ns) = (count, began + sent);
            }
            for output in &mut node.outputs {
                (output.sent, output.sent_ns) = (count, began + sent);
            }
        }
    }
    machine
}

const SECOND: u64 = 1_000_000_000;

#[test]
fn reports_of_the_machine_say_how_fast_samples_pass_through_every_port() -> triq::Result {
    let scene = Scene::new()?;
    let (robot, desk) = (scene.robot.name(), scene.desk.name());
    let (sent, shown) = (format!("{robot}/imu/pose"), format!("{desk}/viewer/pose"));
    // A node with nothing connected to it, and nothing to send.
    let _idle: Filter = scene.robot.attach("idle")?;
    let before = scene.machine();
    let mut rates = Rates::default();
    assert!(rates.take(&before).is_empty(), "one report gives no rate");
    assert!(rates.take(&before).is_empty(), "and nor does the same report again");

    scene.send(30)?;
    // Every runtime says when it read its own counters, and no two read them
    // at the same moment. Here the desk (listed first) took a quarter of a
    // second between its readings and the robot half a second.
    let quarter = Duration::from_millis(250);
    let after = later(&before, scene.machine(), [quarter, 2 * quarter]);
    let found = rates.take(&after);
    assert_eq!((found[&sent], found[&shown]), (60.0, 120.0));
    // Every port has a rate, whether or not anything passes through it.
    assert_eq!((found[&format!("{robot}/idle/raw")], found[&format!("{robot}/idle/smooth")]), (0.0, 0.0));
    assert_eq!(found[&format!("{desk}/viewer/image")], 0.0, "an input that nothing is connected to reads zero");

    // A port that was not there before has no rate yet. It has one with the report after.
    let (late, from_late): (Sensor, String) = (scene.robot.attach("late")?, format!("{robot}/late/pose"));
    late.pose.send(Pose::default())?;
    let newer = later(&after, scene.machine(), [quarter; 2]);
    assert!(!rates.take(&newer).contains_key(&from_late));
    late.pose.send(Pose::default())?;
    let newest = later(&newer, scene.machine(), [quarter; 2]);
    assert_eq!(rates.take(&newest)[&from_late], 4.0);

    // A program that started again counts from nothing: its old readings say nothing about its new ones.
    let mut restarted = newest.clone();
    restarted.iter_mut().for_each(|inventory| inventory.pid += 1);
    assert!(rates.take(&later(&newest, restarted, [quarter; 2])).is_empty());
    Ok(())
}

#[test]
fn a_rate_is_timed_by_when_the_samples_were_sent() -> triq::Result {
    // 29 samples between two readings half a second apart. Their send times
    // say sixty a second; the time between the readings would say 58.
    let before = Reading { count: 100, sent_ns: 5_000_000_000, taken_ns: 9_000_000_000 };
    let sent_ns = before.sent_ns + 29 * 1_000_000_000 / 60;
    let now = Reading { count: 129, sent_ns, taken_ns: before.taken_ns + 500_000_000 };
    assert!((29.0 / seconds_between(&before, &now) - 60.0).abs() < 1e-6);
    // A runtime too old to say when samples were sent is timed by its readings.
    let old = |reading: Reading| Reading { sent_ns: 0, ..reading };
    assert_eq!(29.0 / seconds_between(&old(before), &old(now)), 58.0);
    // With nothing new, the time that passed is the time between the readings.
    let idle = Reading { count: 100, taken_ns: now.taken_ns, ..before };
    assert_eq!(seconds_between(&before, &idle), 0.5);

    // The rates of the machine are worked out this way: for an output, and for each output an input hears.
    let scene = Scene::new()?;
    scene.send(1)?;
    let first = scene.machine();
    let mut second = first.clone();
    for inventory in &mut second {
        inventory.taken_ns += 500_000_000;
        for node in &mut inventory.nodes {
            for source in node.inputs.iter_mut().flat_map(|input| &mut input.sources) {
                (source.received, source.sent_ns) = (source.received + 29, source.sent_ns + 29 * 1_000_000_000 / 60);
            }
            for output in &mut node.outputs {
                (output.sent, output.sent_ns) = (output.sent + 29, output.sent_ns + 29 * 1_000_000_000 / 60);
            }
        }
    }
    let mut rates = Rates::default();
    rates.take(&first);
    let found = rates.take(&second);
    for port in [format!("{}/imu/pose", scene.robot.name()), format!("{}/viewer/pose", scene.desk.name())] {
        assert!((found[&port] - 60.0).abs() < 1e-6, "{port}: {}", found[&port]);
    }
    Ok(())
}

#[test]
fn a_rate_is_counted_over_the_last_three_seconds_or_as_many_as_is_said() -> triq::Result {
    let scene = Scene::new()?;
    let (base, port) = (scene.machine(), format!("{}/imu/pose", scene.robot.name()));
    // One sample a second, the first as the first report is made, and a report every half
    // second. Counted from one report to the next it would read 1 and 0 a second in turn, as
    // every other report has nothing new. Counted over three seconds it reads 1.
    let mut rates = Rates::default();
    let read = |rates: &mut Rates, half: u64, count: u64, sent: u64| {
        rates.take(&report(&base, half * SECOND / 2, count, sent)).get(&port).copied()
    };
    let slow: Vec<Option<f64>> = (0..=20).map(|half| read(&mut rates, half, half / 2 + 1, half / 2 * SECOND)).collect();
    assert_eq!(slow[..2], [None, Some(0.0)], "one report says nothing, and at the next nothing more was sent");
    assert!(slow[2..].iter().all(|rate| *rate == Some(1.0)), "{slow:?}");
    // How long it is counted over can be said: over half a second, it is 1 and 0 in turn.
    let mut rates = Rates::over(Duration::from_millis(500));
    let rough: Vec<Option<f64>> = (0..=7).map(|half| read(&mut rates, half, half / 2 + 1, half / 2 * SECOND)).collect();
    assert_eq!(rough[2..], [1.0, 0.0, 1.0, 0.0, 1.0, 0.0].map(Some));

    // A hundred a second for two seconds, and then none. What was sent is still within the
    // three seconds for as long after it stopped, and reads as fast as it was sent; then none.
    let mut rates = Rates::default();
    let stopped: Vec<Option<f64>> = (0..=12)
        .map(|half| {
            let sent = (half * SECOND / 2).min(2 * SECOND);
            read(&mut rates, half, sent / (SECOND / 100) + 1, sent)
        })
        .collect();
    assert_eq!(stopped[0], None);
    assert!(stopped[1..10].iter().all(|rate| *rate == Some(100.0)), "{stopped:?}");
    assert!(stopped[10..].iter().all(|rate| *rate == Some(0.0)), "{stopped:?}");
    Ok(())
}
