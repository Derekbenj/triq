//! How fast samples pass through ports, worked out from reports of the machine. A runtime
//! counts what its ports send and receive, and says when; a rate is what a tool makes of the
//! reports it has had of late.
use crate::Inventory;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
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

/// How fast samples pass through a port, as it stands at a reading of its counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rate {
    /// Samples a second.
    pub per_second: f64,
    /// For how many seconds nothing has come, when the next sample is late: when that is longer
    /// than the port's samples were apart. The rate is then the one the port had, which it
    /// keeps until it has been silent three times as long. None while samples come as they did.
    pub silent: Option<f64>,
}

impl Rate {
    /// Two counters of one port together. An input's rate is the sum over the outputs it hears;
    /// and it is silent while every one of them is, for as long as the one heard from last.
    fn and(self, other: Rate) -> Rate {
        let passes = |rate: &Rate| rate.per_second > 0.0 && rate.silent.is_none();
        let silent = match (self.silent, other.silent) {
            _ if passes(&self) || passes(&other) => None,
            (Some(one), Some(other)) => Some(one.min(other)),
            (one, other) => one.or(other),
        };
        Rate { per_second: self.per_second + other.per_second, silent }
    }
}

/// As a tool writes it: `400/s`, `2.5/s`, and under one a second with two decimals, `0.33/s`,
/// since one would say `0.3/s` for a sample every three seconds and `0.0/s` for one every
/// thirty. A port whose next sample is late says after it for how many whole seconds nothing
/// came, from the first on: `0.33/s (0 for 5 s)`.
impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.per_second {
            rate if rate >= 10.0 || rate == 0.0 => write!(f, "{rate:.0}/s")?,
            rate if rate >= 1.0 => write!(f, "{rate:.1}/s")?,
            rate => write!(f, "{rate:.2}/s")?,
        }
        match self.silent {
            Some(silent) if silent >= 1.0 => write!(f, " (0 for {} s)", silent as u64),
            _ => Ok(()),
        }
    }
}

/// How long a rate is counted over, unless that is said otherwise: a tool that reads the
/// machine twice a second counts from one reading to the next, and what a port does now shows
/// at the next. Counted over longer, a rate that has changed is slow to say so.
const WINDOW: Duration = Duration::from_millis(500);

/// How many times as long as its samples were apart a port may be silent and keep its rate.
/// With three, one sample that is late or lost does not make the port read zero.
const PATIENCE: f64 = 3.0;

/// One counter's readings of late, and the rate it has by them.
///
/// A rate is the samples since the newest reading that is as old as rates are counted over,
/// or since the oldest there is, over the time in which those samples were sent: see
/// [`seconds_between`]. So a port has a rate from its second reading on.
///
/// A port whose samples are further apart than that has readings with nothing new in them.
/// Its samples were timed from one to the next when they came, so one every three seconds read
/// a third; and a reading with nothing new does not say that the port stopped. The port keeps
/// its rate, until it has been silent three times as long as its samples were apart: then it
/// reads zero. A port that sends a hundred a second reads zero at the next reading so.
#[derive(Debug, Default)]
pub struct Counter {
    /// The readings back to the one the next rate is counted from, the oldest first.
    recent: VecDeque<Reading>,
    /// The rate by the samples that came last: zero if none did, or if the port stopped.
    kept: f64,
}

impl Counter {
    /// Take in a reading, and say the rate as it stands with it, counted over `window`. None
    /// with the first reading there is. A reading with fewer samples than the last, or from
    /// before it, is of a counter that began anew, and is the first again.
    pub fn take(&mut self, now: Reading, window: Duration) -> Option<Rate> {
        if self.recent.back().is_some_and(|last| now.taken_ns < last.taken_ns || now.count < last.count) {
            *self = Self::default();
        }
        while self.recent.len() > 1 && now.taken_ns - self.recent[1].taken_ns >= window.as_nanos() as u64 {
            self.recent.pop_front();
        }
        let before = self.recent.front().copied().filter(|before| before.taken_ns < now.taken_ns);
        // The same reading again is no reading more.
        if self.recent.back().is_none_or(|last| last.taken_ns < now.taken_ns) {
            self.recent.push_back(now);
        }
        let before = before?;
        if now.count > before.count {
            // A port's first samples follow none that they could be timed from: one sample in
            // the half second since the last reading is not two a second.
            let first = before.sent_ns == 0 && now.sent_ns > 0;
            self.kept = if first { 0.0 } else { (now.count - before.count) as f64 / seconds_between(&before, &now) };
            return Some(Rate { per_second: self.kept, silent: None });
        }
        // Nothing new. A runtime too old to say when samples were sent seems silent for ever.
        let silent = now.taken_ns.saturating_sub(now.sent_ns) as f64 / 1e9;
        if silent * self.kept > PATIENCE {
            self.kept = 0.0;
        }
        Some(Rate { per_second: self.kept, silent: (silent * self.kept > 1.0).then_some(silent) })
    }
}

/// How fast samples pass through every port, kept from one report of the machine to the next.
/// A rate is counted over the last half second, or as long as [`Rates::over`] is told, and a
/// port slower than that keeps its rate from sample to sample: see [`Counter`]. A tool that
/// watches the machine has one, and gives it every answer of [`discover`](crate::discover):
///
/// ```no_run
/// let mut rates = triq::Rates::default();
/// loop {
///     let passing = rates.take(&triq::discover()?); // each port's rate, by `runtime/node/port`
///     # break;
/// }
/// # Ok::<(), triq::Error>(())
/// ```
#[derive(Debug)]
pub struct Rates {
    /// How long a rate is counted over.
    window: Duration,
    /// Every counter, with the process that counts: by port and source, as [`readings`] has them.
    counters: BTreeMap<(String, String), (u32, Counter)>,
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
        Self { window, counters: BTreeMap::new() }
    }

    /// Take in a report of the machine, and say the rates as they stand with it: of every
    /// port, by `runtime/node/port`, and zero for a port nothing passes through. An input's
    /// rate is the sum over the outputs it hears.
    ///
    /// A port has a rate from its second report on, and none before; nor has anything in a
    /// program that started again, whose counters began anew. What is in no report is forgotten.
    pub fn take(&mut self, machine: &[Inventory]) -> BTreeMap<String, Rate> {
        let (mut rates, mut kept) = (BTreeMap::<String, Rate>::new(), BTreeMap::new());
        for inventory in machine {
            for ((port, source), now) in readings(inventory) {
                let key = (port, source.to_owned());
                // Counted by another process, nothing before this counts.
                let counted = self.counters.remove(&key).filter(|(pid, _)| *pid == inventory.pid);
                let (_, mut counter) = counted.unwrap_or_default();
                if let Some(rate) = counter.take(now, self.window) {
                    rates.entry(key.0.clone()).and_modify(|port| *port = port.and(rate)).or_insert(rate);
                }
                kept.insert(key, (inventory.pid, counter));
            }
        }
        self.counters = kept;
        rates
    }
}
