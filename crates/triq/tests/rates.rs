//! How fast samples pass through every port, worked out from reports of the machine.
#[path = "support/helpers.rs"]
mod helpers;
use helpers::*;
use std::time::Duration;
use triq::prelude::*;
use triq::{Inventory, Rate, Rates, Reading, seconds_between};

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
            // Nothing was sent yet: then there is no time at which the newest was.
            let sent = if count == 0 { 0 } else { began + sent };
            for source in node.inputs.iter_mut().flat_map(|input| &mut input.sources) {
                (source.received, source.sent_ns) = (count, sent);
            }
            for output in &mut node.outputs {
                (output.sent, output.sent_ns) = (count, sent);
            }
        }
    }
    machine
}

/// A rate with nothing said of a silence.
fn passing(per_second: f64) -> Rate {
    Rate { per_second, silent: None }
}

const SECOND: u64 = 1_000_000_000;

#[test]
fn reports_of_the_machine_say_how_fast_samples_pass_through_every_port() -> triq::Result {
    let scene = Scene::new()?;
    let (robot, desk) = (scene.robot.name(), scene.desk.name());
    let (sent, shown) = (format!("{robot}/imu/pose"), format!("{desk}/viewer/pose"));
    // A node with nothing connected to it, and nothing to send.
    let _idle: Filter = scene.robot.attach("idle")?;
    // Something was sent before the first report: what comes after it is timed from that.
    scene.send(1)?;
    let before = later(&scene.machine(), scene.machine(), [Duration::ZERO; 2]);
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
    assert_eq!((found[&sent], found[&shown]), (passing(60.0), passing(120.0)));
    // Every port has a rate, whether or not anything passes through it.
    assert_eq!(
        (found[&format!("{robot}/idle/raw")], found[&format!("{robot}/idle/smooth")]),
        (passing(0.0), passing(0.0))
    );
    assert_eq!(
        found[&format!("{desk}/viewer/image")],
        passing(0.0),
        "an input that nothing is connected to reads zero"
    );

    // A port that was not there before has no rate yet. It has one with the report after.
    let (late, from_late): (Sensor, String) = (scene.robot.attach("late")?, format!("{robot}/late/pose"));
    late.pose.send(Pose::default())?;
    let newer = later(&after, scene.machine(), [quarter; 2]);
    assert!(!rates.take(&newer).contains_key(&from_late));
    late.pose.send(Pose::default())?;
    let newest = later(&newer, scene.machine(), [quarter; 2]);
    assert_eq!(rates.take(&newest)[&from_late], passing(4.0));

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
        assert!((found[&port].per_second - 60.0).abs() < 1e-6, "{port}: {}", found[&port]);
    }
    Ok(())
}

#[test]
fn a_rate_is_counted_over_the_last_half_second_or_as_long_as_is_said() -> triq::Result {
    let scene = Scene::new()?;
    let (base, port) = (scene.machine(), format!("{}/imu/pose", scene.robot.name()));
    let read = |rates: &mut Rates, half: u64, count: u64, sent: u64| {
        rates.take(&report(&base, half * SECOND / 2, count, sent)).get(&port).copied()
    };
    // A hundred a second for two seconds, then two hundred, and a report every half second.
    // The report after the change says two hundred: nothing older than half a second counts.
    let faster = |rates: &mut Rates| -> Vec<Option<f64>> {
        let counted = |half: u64| 1 + 50 * half.min(4) + 100 * half.saturating_sub(4);
        (0..=6).map(|half| read(rates, half, counted(half), half * SECOND / 2).map(|rate| rate.per_second)).collect()
    };
    assert_eq!(
        faster(&mut Rates::default()),
        [None, Some(100.0), Some(100.0), Some(100.0), Some(100.0), Some(200.0), Some(200.0)]
    );
    // How long it is counted over can be said. Over three seconds the change is slow to show.
    let slower = faster(&mut Rates::over(Duration::from_secs(3)));
    assert_eq!(slower[4..], [Some(100.0), Some(120.0), Some(400.0 / 3.0)]);

    // A port that stops reads zero at the next report: no sample of it is that far apart.
    let mut rates = Rates::default();
    let stopped: Vec<Option<Rate>> = (0..=8)
        .map(|half| {
            let sent = (half * SECOND / 2).min(2 * SECOND);
            read(&mut rates, half, sent / (SECOND / 100) + 1, sent)
        })
        .collect();
    assert_eq!(stopped[0], None);
    assert!(stopped[1..5].iter().all(|rate| *rate == Some(passing(100.0))), "{stopped:?}");
    assert!(stopped[5..].iter().all(|rate| *rate == Some(passing(0.0))), "{stopped:?}");
    Ok(())
}

#[test]
fn a_port_slower_than_the_reports_keeps_its_rate_until_its_next_sample_is_long_overdue() -> triq::Result {
    let scene = Scene::new()?;
    let base = scene.machine();
    let (sent, heard) = (format!("{}/imu/pose", scene.robot.name()), format!("{}/viewer/pose", scene.desk.name()));
    // A report every half second. `count` samples so far, the newest sent `at` seconds in.
    let read = |rates: &mut Rates, half: u64, count: u64, at: u64| {
        let found = rates.take(&report(&base, half * SECOND / 2, count, at * SECOND));
        assert_eq!(found.get(&sent), found.get(&heard), "an input reads as the one output it hears");
        found.get(&sent).copied()
    };

    // One sample a second: every other report has nothing new. Counted from report to report
    // that would read 1 and 0 in turn. The port keeps the rate it had, since nothing says it stopped.
    let mut rates = Rates::default();
    let slow: Vec<Option<Rate>> = (0..=12).map(|half| read(&mut rates, half, half / 2 + 1, half / 2)).collect();
    assert_eq!(slow[..2], [None, Some(passing(0.0))], "one report says nothing, and one sample is no rate");
    assert!(slow[2..].iter().all(|rate| *rate == Some(passing(1.0))), "{slow:?}");

    // Slower still, one every three seconds, it reads a third: it is timed from sample to sample.
    let mut rates = Rates::default();
    let slower: Vec<Option<Rate>> = (0..=24).map(|half| read(&mut rates, half, half / 6 + 1, half / 6 * 3)).collect();
    assert!(slower[1..6].iter().all(|rate| *rate == Some(passing(0.0))), "{slower:?}");
    assert!(slower[6..].iter().all(|rate| *rate == Some(passing(1.0 / 3.0))), "{slower:?}");

    // One a second until the sixth, five seconds in, and then none. It keeps its rate while it
    // has been silent for no longer than three of its samples are apart, and from when the next
    // one is late it says for how long nothing came. After that it reads zero.
    let mut rates = Rates::default();
    let ended: Vec<Option<Rate>> =
        (0..=18).map(|half| read(&mut rates, half, (half / 2).min(5) + 1, (half / 2).min(5))).collect();
    let late = |seconds: f64| Some(Rate { per_second: 1.0, silent: Some(seconds) });
    assert!(ended[2..=12].iter().all(|rate| *rate == Some(passing(1.0))), "{ended:?}");
    assert_eq!(ended[13..=16], [late(1.5), late(2.0), late(2.5), late(3.0)]);
    assert_eq!(ended[17..], [Some(passing(0.0)), Some(passing(0.0))]);
    Ok(())
}

#[test]
fn a_ports_first_samples_have_no_rate() -> triq::Result {
    let scene = Scene::new()?;
    let (base, port) = (scene.machine(), format!("{}/imu/pose", scene.robot.name()));
    let read = |rates: &mut Rates, half: u64, count: u64, at: u64| {
        rates.take(&report(&base, half * SECOND / 2, count, at * SECOND)).get(&port).copied()
    };
    // Nothing was sent, and then one sample. A rate is samples over the time from one that
    // came before them: there is none before the first, and one sample in the half second
    // since the last report is not two a second.
    let mut rates = Rates::default();
    let begun: Vec<Option<Rate>> = [(0, 0, 0), (1, 0, 0), (2, 1, 1), (3, 1, 1), (8, 2, 4), (9, 2, 4)]
        .map(|(half, count, at)| read(&mut rates, half, count, at))
        .to_vec();
    assert_eq!(begun[..4], [None, Some(passing(0.0)), Some(passing(0.0)), Some(passing(0.0))]);
    // The second is timed from the first.
    assert_eq!(begun[4..], [Some(passing(1.0 / 3.0)), Some(passing(1.0 / 3.0))]);
    Ok(())
}

#[test]
fn a_rate_is_written_with_as_many_decimals_as_say_something() {
    let written = |per_second: f64| passing(per_second).to_string();
    assert_eq!([written(400.0), written(59.94), written(0.0)], ["400/s", "60/s", "0/s"]);
    assert_eq!([written(2.5), written(1.0)], ["2.5/s", "1.0/s"]);
    // Under one a second, one decimal would say 0.3 for one every three seconds, and 0.0 for one every thirty.
    assert_eq!([written(1.0 / 3.0), written(0.1), written(1.0 / 30.0)], ["0.33/s", "0.10/s", "0.03/s"]);
    // For how long nothing came is said in whole seconds, from the first on.
    let late = |silent: f64| Rate { per_second: 0.5, silent: Some(silent) }.to_string();
    assert_eq!([late(2.4), late(3.0), late(0.9)], ["0.50/s (0 for 2 s)", "0.50/s (0 for 3 s)", "0.50/s"]);
}
