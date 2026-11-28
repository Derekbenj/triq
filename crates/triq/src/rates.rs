//! How fast samples pass through ports, worked out from reports of the machine. A runtime
//! counts what its ports send and receive, and says when; a rate is what a tool makes of the
//! reports it has had of late.
use crate::Inventory;
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

/// One reading of a counter of samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// How many samples so far.
    pub count: u64,
    /// When the newest of them was sent, in nanoseconds since 1970. Zero if the runtime does not say.
    pub sent_ns: u64,
    /// When the runtime read the counter, in nanoseconds since 1970 by its own clock.
    pub taken_ns: u64,
}

/// The seconds that the samples counted between two readings were sent over:
/// from the sending of the newest sample at the first reading to that of the
/// newest at the second. Timed instead by the readings themselves, a stream
/// of sixty a second would have 29, 30 or 31 samples in half a second and
/// seem to waver between 58 and 62. A runtime too old to say when samples
/// were sent is timed by its readings, and so is a stretch with nothing new.
pub fn seconds_between(before: &Reading, now: &Reading) -> f64 {
    let sent = before.sent_ns > 0 && now.sent_ns > before.sent_ns;
    let ns = if sent { now.sent_ns - before.sent_ns } else { now.taken_ns.saturating_sub(before.taken_ns) };
    ns as f64 / 1e9
}

/// The counters a runtime reports: one for each output, by `runtime/node/port`,
/// and one for each output an input hears, by the input and then the output.
fn readings(inventory: &Inventory) -> BTreeMap<(String, &str), Reading> {
    let taken_ns = inventory.taken_ns;
    let mut readings = BTreeMap::new();
    for node in &inventory.nodes {
        for input in &node.inputs {
            let port = format!("{}/{}/{}", inventory.runtime, node.name, input.port.name);
            // The input itself counts nothing, but it is there: with no output to hear, its rate is zero.
            readings.insert((port.clone(), ""), Reading { count: 0, sent_ns: 0, taken_ns });
            for source in &input.sources {
                let reading = Reading { count: source.received, sent_ns: source.sent_ns, taken_ns };
                readings.insert((port.clone(), source.output.as_str()), reading);
            }
        }
        for output in &node.outputs {
            let reading = Reading { count: output.sent, sent_ns: output.sent_ns, taken_ns };
            readings.insert((output.service.clone(), ""), reading);
        }
    }
    readings
}

/// How long a rate is counted over, unless that is said otherwise. Over much less, a port that
/// sends once a second reads none in every other report; over much more, a rate that has
/// changed is slow to say so.
const WINDOW: Duration = Duration::from_secs(3);

/// How fast samples pass through every port, kept from one report of the machine to the next
/// and counted over the last few seconds: three, or as many as [`Rates::over`] is told. A tool
/// that watches the machine has one, and gives it every answer of [`discover`](crate::discover):
///
/// ```no_run
/// let mut rates = triq::Rates::default();
/// loop {
///     let passing = rates.take(&triq::discover()?); // samples a second, by `runtime/node/port`
///     # break;
/// }
/// # Ok::<(), triq::Error>(())
/// ```
#[derive(Debug)]
pub struct Rates {
    /// How long a rate is counted over, in nanoseconds.
    window_ns: u64,
    /// Every counter's readings of late, the oldest first, with the process that counts: by
    /// port and source, as [`readings`] has them.
    counters: BTreeMap<(String, String), (u32, VecDeque<Reading>)>,
}

impl Default for Rates {
    fn default() -> Self {
        Self::over(WINDOW)
    }
}

impl Rates {
    /// Rates that are counted over so long: a rate is steadier the longer that is, and slower
    /// to follow a change.
    pub fn over(window: Duration) -> Self {
        Self { window_ns: window.as_nanos() as u64, counters: BTreeMap::new() }
    }

    /// Take in a report of the machine, and say the rates as they stand with it: samples per
    /// second through every port, by `runtime/node/port`, and zero for a port nothing passes
    /// through. An input's rate is the sum over the outputs it hears.
    ///
    /// A rate is counted from the newest reading that is as old as rates are counted over, or
    /// from the oldest there is, and timed by when the samples were sent: see [`seconds_between`]. So a port
    /// has a rate from its second report on, and none before; nor has anything in a program
    /// that started again, whose counters began anew. What is in no report is forgotten.
    pub fn take(&mut self, machine: &[Inventory]) -> BTreeMap<String, f64> {
        let (mut rates, mut kept) = (BTreeMap::new(), BTreeMap::new());
        for inventory in machine {
            for ((port, source), now) in readings(inventory) {
                let key = (port, source.to_owned());
                let (pid, mut recent) = self.counters.remove(&key).unwrap_or_default();
                // Counted by another process, or less than it was: nothing before this counts.
                let follows = |last: &Reading| last.taken_ns <= now.taken_ns && last.count <= now.count;
                if pid != inventory.pid || !recent.back().is_some_and(follows) {
                    recent.clear();
                }
                while recent.len() > 1 && now.taken_ns - recent[1].taken_ns >= self.window_ns {
                    recent.pop_front();
                }
                if let Some(before) = recent.front().filter(|before| before.taken_ns < now.taken_ns) {
                    let passed = (now.count - before.count) as f64;
                    *rates.entry(key.0.clone()).or_insert(0.0) += passed / seconds_between(before, &now);
                }
                // The same report again is no reading more.
                if recent.back().is_none_or(|last| last.taken_ns < now.taken_ns) {
                    recent.push_back(now);
                }
                kept.insert(key, (inventory.pid, recent));
            }
        }
        self.counters = kept;
        rates
    }
}
