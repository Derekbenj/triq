//! A recording: what comes in, written down while it is on.
//!
//! It is a folder with three files for each topic, called by the topic.
//!
//! `robot.imu.pose.csv` is the numbers. Its first line names its columns, `time` and each
//! number of the topic's messages, and every message is a line after that: when it was sent,
//! in seconds since 1970, and its numbers. Lines of text with commas between, which a
//! spreadsheet, a script and PlotJuggler read alike.
//!
//! `robot.imu.pose.raw` is the messages themselves: the bytes of each as it was sent, one
//! message after another with nothing between, in the order of the lines. So whatever a
//! message holds is kept, numbers or not, and nothing here needs to know what it is: a topic
//! of pictures is its pixels, frame after frame, which a program that makes a film takes as
//! they are. A message that is no list is always as many bytes; of a list, the line says how
//! long each is.
//!
//! `robot.imu.pose.json` says what those bytes are, for a program that was not built with the
//! type: what a message is called, how many bytes one is, whether a message is a list of
//! them, and where its numbers lie in it and in what travels beside it.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How often what was written is handed to the system, so that a file can be read while it is
/// still being added to.
const HANDED_ON: Duration = Duration::from_millis(250);

/// What is recorded: the topics that have a number on a chart, every topic there is on the
/// machine, or the outputs that were chosen for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    #[default]
    Charts,
    All,
    Chosen,
}

/// What the recorder is told, by its button and what is beside it, or by a `triq` command:
/// whether it records, of what, the folder its recordings are put in, what the next is
/// called, and the outputs that are chosen, by name, for when it records those. With no name
/// a recording is called by the time it begins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Recorder {
    pub recording: bool,
    pub what: What,
    pub folder: String,
    pub name: String,
    pub chosen: BTreeSet<String>,
}

impl Default for Recorder {
    fn default() -> Self {
        let (folder, name) = ("~/triq-recordings".to_owned(), String::new());
        Self { recording: false, what: What::Charts, folder, name, chosen: BTreeSet::new() }
    }
}

/// A folder as it is written, with `~` for the person's own folder, as a terminal has it.
pub fn at_home(written: &str) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match (written.strip_prefix('~'), home) {
        (Some(""), Some(home)) => home,
        (Some(rest), Some(home)) if rest.starts_with('/') => home.join(&rest[1..]),
        _ => PathBuf::from(written),
    }
}

/// The folders in a folder, by name, for a person to go into one: not those whose names
/// begin with a dot, and no more than a list is read at a glance.
pub fn inside(folder: &Path) -> Vec<String> {
    let listed = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let folders = listed.filter(|each| each.file_type().is_ok_and(|kind| kind.is_dir()));
    let mut names: Vec<String> = folders.map(|each| each.file_name().to_string_lossy().into_owned()).collect();
    names.retain(|name| !name.starts_with('.'));
    names.sort();
    names.truncate(40);
    names
}

/// A recording that is asked for: the folder it is written into, of what it is, and the
/// outputs that were chosen, if it is of those.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recording {
    pub folder: PathBuf,
    pub what: What,
    pub chosen: BTreeSet<String>,
}

/// How a recording stands: where it is written, how many topics have a file by now and how
/// many messages were written, and what went wrong if something did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Progress {
    pub folder: PathBuf,
    pub topics: usize,
    pub messages: u64,
    pub problem: Option<String>,
}

/// A name with only what a file may be called in it: every other letter is `_`.
fn plain(name: &str) -> String {
    let kept = |letter: char| if letter.is_alphanumeric() || "-_.".contains(letter) { letter } else { '_' };
    name.chars().map(kept).collect()
}

/// The file of a topic's numbers in a recording: the topic's name, with a dot where it has a slash.
pub fn file_of(topic: &str) -> String {
    format!("{}.csv", plain(&topic.replace('/', ".")))
}

/// The file of its messages' bytes, beside that.
pub fn bytes_of(topic: &str) -> String {
    format!("{}.raw", plain(&topic.replace('/', ".")))
}

/// And the file that says what those bytes are.
pub fn about_of(topic: &str) -> String {
    format!("{}.json", plain(&topic.replace('/', ".")))
}

/// The first line of a file: what its columns are.
pub fn heading(names: &[String]) -> String {
    // A name with a comma in it is in quotes, as such files have it.
    let cell = |name: &String| match name.contains([',', '"', '\n']) {
        true => format!("\"{}\"", name.replace('"', "\"\"")),
        false => name.clone(),
    };
    std::iter::once("time".to_owned()).chain(names.iter().map(cell)).collect::<Vec<_>>().join(",")
}

/// The line of one message: when it was sent, to the microsecond, and each of its numbers,
/// written whole. A number the message does not have leaves its place empty.
pub fn row(sent: f64, values: &[Option<f64>]) -> String {
    let cell = |value: &Option<f64>| value.map_or(String::new(), |value| value.to_string());
    std::iter::once(format!("{sent:.6}")).chain(values.iter().map(cell)).collect::<Vec<_>>().join(",")
}

/// The present as a name: `2026-11-27_17-30-05`, by the clock of the world, not of the place.
fn timed() -> String {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let (days, of_day) = (seconds / 86_400, seconds % 86_400);
    // The day of the calendar from the days since 1970: Howard Hinnant's `civil_from_days`.
    let shifted = days as i64 + 719_468;
    let (era, of_era) = (shifted.div_euclid(146_097), shifted.rem_euclid(146_097));
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let day_of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 { month_from_march + 3 } else { month_from_march - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}_{:02}-{:02}-{:02}", of_day / 3600, of_day % 3600 / 60, of_day % 60)
}

/// The folder of a recording that is put in `location` under `name`: one that is not there
/// yet, so that no recording is written into another. A name that is taken has a number after
/// it, and with no name the recording is called by the time it begins.
pub fn folder_for(location: &Path, name: &str) -> PathBuf {
    let name = if name.trim().is_empty() { timed() } else { plain(name.trim()) };
    let numbered = (2..).map(|number| format!("{name}-{number}"));
    let free = std::iter::once(name.clone()).chain(numbered).find(|name| !location.join(name).exists());
    location.join(free.expect("a number that is free"))
}

/// Make a folder, and those it is in that are not there. Each is made for its owner to go
/// into whatever else is so at that moment: iceoryx2 narrows what the whole program may make
/// while it opens something, and a folder made on another thread just then could not be gone
/// into, nor a file be made in it.
pub fn make(folder: &Path) -> std::io::Result<()> {
    if folder.is_dir() {
        return Ok(());
    }
    if let Some(around) = folder.parent() {
        make(around)?;
    }
    match std::fs::create_dir(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => return Err(error),
        _ => {}
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// The files of a recording as they are written.
pub(crate) struct Writer {
    progress: Progress,
    /// The files of each topic that had a message: of its numbers, and of its bytes. None for
    /// one whose files could not be made.
    files: BTreeMap<String, Option<[BufWriter<File>; 2]>>,
    handed_on: Instant,
}

impl Writer {
    /// Begin a recording: make its folder. If that cannot be done, it says so and writes nothing.
    pub fn begin(recording: &Recording) -> Self {
        let made = make(&recording.folder);
        let problem = made.err().map(|error| format!("{} could not be made: {error}", recording.folder.display()));
        let progress = Progress { folder: recording.folder.clone(), topics: 0, messages: 0, problem };
        Self { progress, files: BTreeMap::new(), handed_on: Instant::now() }
    }

    /// Write one message of a topic: the line of its numbers, and its bytes. The topic's files
    /// are made for its first: the one of lines begins with the heading that `about` gives
    /// then, and what `about` says the bytes are is the third file.
    pub fn write(&mut self, topic: &str, about: impl FnOnce() -> (String, String), line: &str, bytes: &[u8]) {
        if self.progress.problem.is_some() {
            return;
        }
        if !self.files.contains_key(topic) {
            let within = |name: String| self.progress.folder.join(name);
            let made = (|| {
                let (heading, said) = about();
                let mut lines = BufWriter::new(File::create(within(file_of(topic)))?);
                writeln!(lines, "{heading}")?;
                std::fs::write(within(about_of(topic)), said)?;
                Ok::<_, std::io::Error>([lines, BufWriter::new(File::create(within(bytes_of(topic)))?)])
            })();
            if let Err(error) = &made {
                self.progress.problem = Some(format!("the files of {topic} could not be written: {error}"));
            }
            self.progress.topics += usize::from(made.is_ok());
            self.files.insert(topic.to_owned(), made.ok());
        }
        if let Some(Some([lines, messages])) = self.files.get_mut(topic) {
            match writeln!(lines, "{line}").and_then(|()| messages.write_all(bytes)) {
                Ok(()) => self.progress.messages += 1,
                Err(error) => self.progress.problem = Some(format!("the recording could not be written: {error}")),
            }
        }
    }

    /// Hand what was written on to the system, if that was not done for a while, or `now`.
    pub fn hand_on(&mut self, now: bool) {
        if now || self.handed_on.elapsed() >= HANDED_ON {
            self.handed_on = Instant::now();
            for file in self.files.values_mut().flatten().flatten() {
                _ = file.flush();
            }
        }
    }

    pub fn progress(&self) -> Progress {
        self.progress.clone()
    }
}
