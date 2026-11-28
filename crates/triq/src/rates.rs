//! How fast samples pass through ports, worked out from two reports of the machine. A runtime
//! counts what its ports send and receive, and says when; a rate is what a tool makes of two
//! such reports.
use crate::Inventory;
use std::collections::BTreeMap;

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

/// Samples per second through every port, by `runtime/node/port`, from two
/// reports of the machine, such as two answers of [`discover`](crate::discover):
/// zero for a port nothing passes through. An input's rate is the sum over
/// the outputs it hears. A port that is new has no rate yet, and neither has
/// anything in a program that started again in between.
pub fn rates(before: &[Inventory], after: &[Inventory]) -> BTreeMap<String, f64> {
    let mut rates = BTreeMap::new();
    for now in after {
        let earlier = before.iter().find(|earlier| earlier.runtime == now.runtime && earlier.pid == now.pid);
        let Some(earlier) = earlier.filter(|earlier| earlier.taken_ns < now.taken_ns) else { continue };
        let was = readings(earlier);
        for ((port, source), reading) in readings(now) {
            let before = was.get(&(port.clone(), source));
            if let Some((before, passed)) =
                before.and_then(|before| Some((before, reading.count.checked_sub(before.count)?)))
            {
                *rates.entry(port).or_insert(0.0) += passed as f64 / seconds_between(before, &reading);
            }
        }
    }
    rates
}
