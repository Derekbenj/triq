//! The numbers inside messages, over time.
//!
//! The workbench is built without the message types of the programs it looks
//! at. A topic that is watched is read as bytes, on a thread of its own, and
//! the numbers its type lists are taken out of every message. The runtime
//! that owns the output says which numbers those are and where they lie.
//!
//! Reading a topic makes the workbench one more of its readers, so only what
//! somebody looks at is read: a topic opened in the list, or with a number on
//! a chart. The past of a number is kept from when it is put on a chart.
use crate::history::{History, together};
use crate::past::Past;
use crate::recording::{self, Progress, Recording, What, Writer};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use triq::{Field, Remote, Stamp};
use triq_tap::{Tap, Taps, Topic};

/// How often the topics that are watched are read. A reader's queue holds 32
/// messages, or 2 slices, so nothing is missed below a few thousand messages
/// a second, or a few hundred slices.
const EVERY: Duration = Duration::from_millis(2);
/// How often the thread looks whether anything is to be read, while nothing is.
const IDLE: Duration = Duration::from_millis(50);
/// How many messages are taken from one topic before the next has its turn.
const AT_ONCE: usize = 64;
/// How often the topics of the machine are listed again.
const LISTED: Duration = Duration::from_secs(1);
/// How many points of one number are kept: 16 MB of them, and a fifth as much again for the
/// stretches a chart draws where the points are many.
const MOST: usize = 1_000_000;
/// How long a thread that was told to stop is waited for.
const PATIENCE: Duration = Duration::from_secs(1);

/// The topics to read, and of each the numbers whose past a chart wants.
pub type Wanted = BTreeMap<String, BTreeSet<String>>;

pub struct Signals {
    shared: Arc<Shared>,
    /// The thread that reads. `None` only while it is being dropped.
    thread: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    wanted: Wanted,
    /// Every publish-subscribe topic on the machine.
    topics: Vec<Topic>,
    /// What is being read, by topic.
    read: BTreeMap<String, (Watched, Lines)>,
    /// The recording that is asked for, if one is; and how the one that is being written stands.
    recording: Option<Recording>,
    progress: Option<Progress>,
}

/// The past of the numbers a chart wants, by name: when each message was sent, and the value.
type Lines = BTreeMap<String, Past>;

/// A topic that is being read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Watched {
    /// Why it cannot be read, if it cannot.
    pub problem: Option<String>,
    /// Its numbers by name, each as it stood in the newest message.
    pub numbers: Vec<(String, Option<f64>)>,
}

impl Signals {
    /// Start the thread that lists the machine's topics and reads the ones that are watched.
    pub fn start() -> triq::Result<Self> {
        let (taps, shared) = (Taps::new()?, Arc::new(Shared::default()));
        let thread = thread::Builder::new().name("workbench-taps".into()).spawn({
            let shared = shared.clone();
            move || read(&taps, &shared)
        })?;
        Ok(Self { shared, thread: Some(thread) })
    }

    /// Say what to read from now on. What is left out is no longer read, and its past is let go.
    pub fn watch(&self, wanted: Wanted) {
        let mut state = self.shared.state.lock().unwrap();
        if state.wanted != wanted {
            state.wanted = wanted;
        }
    }

    /// Write down what comes in from now on, or stop doing so. A recording is of every topic
    /// on the machine, which are all read for it; of the topics that have a number on a chart;
    /// or of the outputs that were chosen, which are read for it too.
    pub fn record(&self, recording: Option<Recording>) {
        self.shared.state.lock().unwrap().recording = recording;
    }

    /// How the recording stands, while one is being written.
    pub fn recording(&self) -> Option<Progress> {
        self.shared.state.lock().unwrap().progress.clone()
    }

    /// Every publish-subscribe topic on the machine, sorted by name, as of a second ago at most.
    pub fn topics(&self) -> Vec<Topic> {
        self.shared.state.lock().unwrap().topics.clone()
    }

    /// The numbers of a topic that is being read, as they stand.
    pub fn watched(&self, topic: &str) -> Option<Watched> {
        Some(self.shared.state.lock().unwrap().read.get(topic)?.0.clone())
    }

    /// One number of a topic as it stood in the newest message.
    pub fn latest(&self, topic: &str, number: &str) -> Option<f64> {
        let state = self.shared.state.lock().unwrap();
        let numbers = &state.read.get(topic)?.0.numbers;
        numbers.iter().find(|(name, _)| name == number)?.1
    }

    /// One number of a topic between two times, as a chart draws it: pairs of time and value,
    /// oldest first. `fine` is how many points the chart wants across that time at the least,
    /// two for each of its pixels: where there are many times more, it is given the lowest and
    /// highest of each stretch of them, which draws the same. See [`Past::between`]. Asked
    /// for as finely as can be, `usize::MAX`, it is every point.
    pub fn line(&self, topic: &str, number: &str, since: f64, until: f64, fine: usize) -> Vec<(f64, f64)> {
        let state = self.shared.state.lock().unwrap();
        let past = state.read.get(topic).and_then(|(_, lines)| lines.get(number));
        past.map_or(Vec::new(), |past| past.between(since, until, fine))
    }

    /// One number of a topic as it was nearest a time: when that was, and the value.
    pub fn nearest(&self, topic: &str, number: &str, at: f64) -> Option<(f64, f64)> {
        let state = self.shared.state.lock().unwrap();
        state.read.get(topic)?.1.get(number)?.nearest(at)
    }
}

impl Signals {
    /// Several numbers of a topic between two times, as a chart draws them against each other:
    /// for every message that had them all, when it was sent and what they were, oldest first.
    /// The first number is along x, the second along y and a third along z.
    pub fn points(&self, topic: &str, numbers: &[&str], since: f64, until: f64) -> Vec<(f64, [f64; 3])> {
        let state = self.shared.state.lock().unwrap();
        let Some((_, lines)) = state.read.get(topic) else { return Vec::new() };
        let lines: Option<Vec<_>> = numbers.iter().map(|number| lines.get(*number).map(Past::points)).collect();
        lines.map_or(Vec::new(), |lines| together(&lines, since, until))
    }
}

impl Drop for Signals {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        // The thread looks for this every few milliseconds, and closes what it was reading as it ends.
        self.thread.take().into_iter().for_each(ended);
    }
}

/// Wait for a thread that was told to stop: until it has ended, and let go of what it held.
///
/// The program of a window ends as soon as the window is closed. A thread that is still at
/// work then leaves what it held on the machine, for another program to clear away. A thread
/// that is held up, by a runtime that does not answer, is not waited for for ever.
pub(crate) fn ended(thread: JoinHandle<()>) {
    let deadline = Instant::now() + PATIENCE;
    while !thread.is_finished() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(1));
    }
    if thread.is_finished() {
        let _ = thread.join();
    }
}

/// A topic as it is read: its tap, and where in a message its numbers are.
struct Open {
    /// `None` if the topic could not be opened; `problem` says why.
    tap: Option<Tap>,
    problem: Option<String>,
    numbers: Vec<(String, Place)>,
    /// Whether triq's stamp is beside every message, with the time it was sent.
    stamped: bool,
    /// What its messages are, for whoever reads a recording of their bytes: as JSON.
    about: String,
}

/// Where a number is taken from.
enum Place {
    Message(Field),
    Beside(Field),
    /// How many elements a slice has, given the size of one.
    Length(usize),
}

impl Open {
    fn new(taps: &Taps, name: &str) -> Self {
        let tap = match taps.open(name) {
            Ok(tap) => tap,
            Err(problem) => {
                let (problem, numbers) = (Some(problem.to_string()), Vec::new());
                return Self { tap: None, problem, numbers, stamped: false, about: String::new() };
            }
        };
        // A triq output is called `runtime/node/port`, and its runtime knows what its messages hold.
        let layout = match name.split('/').collect::<Vec<_>>()[..] {
            [runtime, node, port] => Remote::open(runtime).and_then(|remote| remote.layout(node, port)).ok(),
            _ => None,
        };
        let (slice, size, stamped) = (tap.topic().slice, tap.topic().size, layout.is_some());
        let layout = layout.unwrap_or_default();
        // What a message is called and how many bytes one is, whether a message is a list of
        // them, and where the numbers lie: in a message, and in what travels beside it.
        let about = serde_json::json!({
            "topic": name,
            "message": tap.topic().message,
            "size": size,
            "list": slice,
            "numbers": layout.payload,
            "header": layout.header,
        });
        let about = serde_json::to_string_pretty(&about).unwrap_or_default();
        let mut numbers = Vec::new();
        if slice {
            numbers.push(("length".to_owned(), Place::Length(size.max(1))));
        }
        for field in layout.payload {
            // A slice lists the numbers of its first element.
            let name = match (slice, field.name.as_str()) {
                (false, name) => name.to_owned(),
                (true, "value") => "[0]".to_owned(),
                (true, name) => format!("[0].{name}"),
            };
            numbers.push((name, Place::Message(field)));
        }
        for field in layout.header {
            numbers.push((format!("header.{}", field.name), Place::Beside(field)));
        }
        Self { tap: Some(tap), problem: None, numbers, stamped, about }
    }

    /// The oldest message that is waiting: when it was sent, its numbers, and, if they are
    /// to be `kept`, its bytes as they are.
    fn take(&self, kept: bool) -> Option<(f64, Vec<Option<f64>>, Vec<u8>)> {
        let read = |beside: &[u8], message: &[u8]| {
            let sent = Stamp::read(beside).filter(|_| self.stamped).map(|stamp| stamp.sent_ns as f64 / 1e9);
            let value = |place: &Place| match place {
                Place::Message(field) => field.read(message),
                Place::Beside(field) => field.read(beside),
                Place::Length(size) => Some((message.len() / size) as f64),
            };
            let bytes = if kept { message.to_vec() } else { Vec::new() };
            // A topic that is not triq's has no stamp: its messages are placed when they are read.
            (sent.unwrap_or_else(now), self.numbers.iter().map(|(_, place)| value(place)).collect(), bytes)
        };
        self.tap.as_ref()?.take(read).ok().flatten()
    }

    /// As the window is told of it before any message came.
    fn watched(&self) -> Watched {
        let numbers = self.numbers.iter().map(|(name, _)| (name.clone(), None)).collect();
        Watched { problem: self.problem.clone(), numbers }
    }
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |since| since.as_secs_f64())
}

/// The body of the thread: read what is wanted until the workbench closes.
fn read(taps: &Taps, shared: &Shared) {
    let mut open: BTreeMap<String, Open> = BTreeMap::new();
    let mut listed = None::<Instant>;
    // The recording that is being written, and its files.
    let mut written: Option<(Recording, Writer)> = None;
    while !shared.stop.load(Ordering::Acquire) {
        if listed.is_none_or(|at| at.elapsed() >= LISTED) {
            if let Ok(topics) = taps.topics() {
                // A topic that could not be opened is forgotten once it is there, and so opened
                // again below: a chart may want a number of a program that only starts later.
                let there = |name: &String| topics.iter().any(|topic| topic.name == *name);
                open.retain(|name, open| open.tap.is_some() || !there(name));
                let mut state = shared.state.lock().unwrap();
                state.read.retain(|name, _| open.contains_key(name));
                state.topics = topics;
            }
            listed = Some(Instant::now());
        }
        let (wanted, recording, topics) = {
            let state = shared.state.lock().unwrap();
            let topics: Vec<String> = state.topics.iter().map(|topic| topic.name.clone()).collect();
            (state.wanted.clone(), state.recording.clone(), topics)
        };
        // A recording that is asked for is begun, and one that is no longer asked for is ended.
        if written.as_ref().map(|(asked, _)| asked) != recording.as_ref() {
            if let Some((_, mut writer)) = written.take() {
                writer.hand_on(true);
            }
            written = recording.map(|recording| (recording.clone(), Writer::begin(&recording)));
        }
        // What is read is what is wanted; while everything is recorded, every topic there is;
        // and while what was chosen is recorded, that.
        let all = written.as_ref().is_some_and(|(recording, _)| recording.what == What::All);
        let chosen = written.as_ref().filter(|(recording, _)| recording.what == What::Chosen);
        let chosen = chosen.map_or(BTreeSet::new(), |(recording, _)| recording.chosen.clone());
        let mut read: BTreeSet<&String> = wanted.keys().chain(&chosen).collect();
        read.extend(topics.iter().filter(|_| all));
        // Stop reading what is no longer wanted, and start on what is new.
        open.retain(|topic, _| read.contains(topic));
        for topic in read.into_iter().filter(|topic| !open.contains_key(*topic)).collect::<Vec<_>>() {
            open.insert(topic.clone(), Open::new(taps, topic));
        }
        // Recorded, every message of a topic is written: of every topic, of those that have a
        // number on a chart, or of those that were chosen. Their bytes are kept for that.
        let charted = |topic: &String| wanted.get(topic).is_some_and(|numbers| !numbers.is_empty());
        let recorded = |topic: &String| written.is_some() && (all || chosen.contains(topic) || charted(topic));
        let recorded: Vec<bool> = open.keys().map(recorded).collect();
        // Take what is waiting, without holding up the window, and then hand it over.
        let waiting =
            |(open, kept): (&Open, &bool)| std::iter::from_fn(|| open.take(*kept)).take(AT_ONCE).collect::<Vec<_>>();
        let taken: Vec<_> = open.values().zip(&recorded).map(waiting).collect();
        let mut state = shared.state.lock().unwrap();
        state.read.retain(|topic, _| wanted.contains_key(topic) && open.contains_key(topic));
        for (((topic, open), messages), recorded) in open.iter().zip(taken).zip(recorded) {
            if let Some((_, writer)) = written.as_mut().filter(|_| recorded) {
                let about = || {
                    let names = open.numbers.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
                    (recording::heading(&names), open.about.clone())
                };
                for (sent, values, bytes) in &messages {
                    writer.write(topic, about, &recording::row(*sent, values), bytes);
                }
            }
            // What is read for the recording alone is nothing the window is shown.
            if !wanted.contains_key(topic) {
                continue;
            }
            let (watched, lines) = state.read.entry(topic.clone()).or_insert_with(|| (open.watched(), Lines::new()));
            // Only the numbers that are on a chart have a past.
            lines.retain(|number, _| wanted[topic].contains(number));
            for (sent, values, _) in messages {
                for ((name, latest), value) in watched.numbers.iter_mut().zip(values) {
                    *latest = value;
                    if let (Some(value), true) = (value, wanted[topic].contains(name)) {
                        let past = lines.entry(name.clone()).or_default();
                        past.push(sent, value);
                        past.keep(MOST, sent - History::LONGEST);
                    }
                }
            }
        }
        if let Some((_, writer)) = &mut written {
            writer.hand_on(false);
        }
        state.progress = written.as_ref().map(|(_, writer)| writer.progress());
        drop(state);
        thread::sleep(if open.is_empty() { IDLE } else { EVERY });
    }
    // What was written last is handed on before the thread ends.
    if let Some((_, mut writer)) = written {
        writer.hand_on(true);
    }
}
