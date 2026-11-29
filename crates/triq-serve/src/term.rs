//! `triq serve --term`: the application the page is the face of, with a terminal for its face.
//!
//! Nothing of what it does is its own. It asks the [`Site`] what the page asks it, the same
//! requests answered by the same code with no wire between, and works out what to show with
//! [`crate::logic`], which is the page's own logic in Rust. So a program is started, named,
//! stopped and found again here exactly as it is there, and the two can be used in turn.
//!
//! Keys act on what is selected, and the foot of the window says which, in the words of the
//! page's buttons. A box that is typed in has the keys until Esc.
mod draw;
pub mod font;
mod line;
pub mod look;
mod several;
pub mod squares;

use crate::http::Request;
use crate::logic::{self, Home, Known, Registered, Started};
use crate::site::Site;
use look::Look;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::time::{Duration, Instant};

/// How often the site is asked how things stand, as the page asks it.
const REFRESH: Duration = Duration::from_millis(500);
/// For how long something that went wrong is said at the foot.
const SAID: Duration = Duration::from_secs(8);
/// How many of the last lines a program printed are shown under it when that is asked for.
const PRINTED: usize = 8;

/// Which of the two it shows: the programs, or the command line.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Page {
    Programs,
    Line,
}

/// What is selected among the programs: one that was started, a runtime that was started
/// elsewhere, or a program that can be started.
#[derive(Debug, Clone, PartialEq)]
enum Cursor {
    Started(u64),
    Other(String),
    Program(String),
}

/// The box that is being typed in.
#[derive(Debug, Clone, PartialEq)]
enum Typing {
    /// What finds among those that were started, and among the programs.
    FindRunning,
    FindPrograms,
    /// What a program is to be told when it is started.
    Told(String),
    /// What one that has ended is to be told when it is started again.
    Again(u64),
    /// In the settings: a folder to register, and the folder for the records.
    Folder,
    Records,
}

/// A question in front of everything else, with the answer that is chosen.
#[derive(Debug, Clone, PartialEq)]
enum Dialog {
    Quit(usize),
    /// Shut down a runtime that was not started here.
    Shut(String, usize),
    /// Stop every program that was started here.
    StopAll(usize),
    /// The settings, with the folder that is selected among those registered.
    Settings(usize),
}

/// What is typed to find some, and the family that was chosen.
#[derive(Debug, Default)]
struct Finder {
    search: String,
    of: Option<String>,
}

/// What a program printed, in front of everything else: more of it than is under its name, and
/// how many lines back from its end it was scrolled.
#[derive(Debug)]
struct Expanded {
    id: u64,
    printed: Vec<String>,
    back: usize,
}

pub struct Term {
    site: Site,
    // What the site told last: the programs, those that were started, the commands of the tool
    // that were typed, and the runtimes; and how many things it said went wrong.
    found: Vec<String>,
    started: Vec<Started>,
    asked: Vec<Started>,
    runtimes: Vec<Home>,
    heard: u64,
    /// What went wrong, said at the foot for a while.
    saying: Option<(String, Instant)>,
    /// What the tool can be told, the folders it says are registered, and the machine as it
    /// was last looked at.
    known: Vec<Known>,
    folders: Registered,
    machine: Vec<Value>,
    /// What each program says it takes, as far as it was asked.
    takes: HashMap<String, Option<String>>,
    page: Page,
    /// Dark, light, or auto for as the terminal says it is.
    theme: String,
    /// Whether the name and the headings are drawn of the finer squares, which are octants.
    fine: bool,
    cursor: Option<Cursor>,
    /// Whether the programs were last drawn in two columns: the arrows go by that. And whether
    /// the window was tall enough for the headings in squares.
    wide: Cell<bool>,
    tall: Cell<bool>,
    running: Finder,
    programs: Finder,
    typing: Option<Typing>,
    /// What each program is to be told, as typed in its box; the programs whose box is open;
    /// and what is typed for one that is started again.
    told: HashMap<String, String>,
    boxes: BTreeSet<String>,
    again: String,
    /// Those that were started whose last lines are shown under them.
    open: BTreeSet<u64>,
    expanded: Option<Expanded>,
    dialog: Option<Dialog>,
    /// What is typed in the settings, what they said of it, and where the records are kept.
    field: String,
    noted: String,
    kept: String,
    /// How far down the programs are scrolled.
    scroll: Cell<usize>,
    lines: line::Lines,
    refreshed: Instant,
    /// Set when it is to end: whether the programs that run are left running.
    over: Option<bool>,
}

/// What the site told of something, read as what it is; or nothing of it, if it is not that.
fn read<Told: serde::de::DeserializeOwned + Default>(of: &Value) -> Told {
    serde_json::from_value(of.clone()).unwrap_or_default()
}

/// Type in a box: a letter at its end, Backspace for the last, and as in a shell Ctrl-U for
/// all of it and Ctrl-W for its last word.
fn edit(text: &mut String, code: KeyCode, ctrl: bool) {
    match code {
        KeyCode::Char('u') if ctrl => text.clear(),
        KeyCode::Char('w') if ctrl => {
            let kept = text.trim_end().rfind(char::is_whitespace).map_or(0, |at| at + 1);
            text.truncate(kept);
        }
        KeyCode::Char(letter) if !ctrl => text.push(letter),
        KeyCode::Backspace => _ = text.pop(),
        _ => {}
    }
}

impl Term {
    pub fn new(site: Site) -> Self {
        let theme = std::fs::read_to_string(site.choice.with_file_name("theme")).unwrap_or_default();
        let theme = if matches!(theme.trim(), "light" | "auto") { theme.trim().to_owned() } else { "dark".to_owned() };
        let letters = std::fs::read_to_string(site.choice.with_file_name("letters")).unwrap_or_default();
        let fine = look::fine(&letters, &std::env::var("TERM_PROGRAM").unwrap_or_default());
        Self {
            site,
            found: Vec::new(),
            started: Vec::new(),
            asked: Vec::new(),
            runtimes: Vec::new(),
            heard: 0,
            saying: None,
            known: Vec::new(),
            folders: Registered::default(),
            machine: Vec::new(),
            takes: HashMap::new(),
            page: Page::Programs,
            theme,
            fine,
            cursor: None,
            wide: Cell::new(true),
            tall: Cell::new(true),
            running: Finder::default(),
            programs: Finder::default(),
            typing: None,
            told: HashMap::new(),
            boxes: BTreeSet::new(),
            again: String::new(),
            open: BTreeSet::new(),
            expanded: None,
            dialog: None,
            field: String::new(),
            noted: String::new(),
            kept: String::new(),
            scroll: Cell::new(0),
            lines: line::Lines::default(),
            refreshed: Instant::now(),
            over: None,
        }
    }

    /// Whether it is to end, and then whether the programs that run are left running.
    pub fn over(&self) -> Option<bool> {
        self.over
    }

    pub fn into_site(self) -> Site {
        self.site
    }

    /// Ask the site what the page would: the same request, answered by the same code.
    fn ask(&mut self, method: &str, path: &str, sent: Value) -> Result<Value, String> {
        let host = ("host".to_owned(), format!("127.0.0.1:{}", self.site.port()));
        let headers = vec![host, ("x-triq-token".to_owned(), self.site.token().to_owned())];
        let body = if sent.is_null() { Vec::new() } else { sent.to_string().into_bytes() };
        let answer = self.site.answer(&Request { method: method.to_owned(), path: path.to_owned(), headers, body });
        match answer.status {
            200 => serde_json::from_slice(&answer.body).map_err(|error| error.to_string()),
            _ => Err(String::from_utf8_lossy(&answer.body).into_owned()),
        }
    }

    /// Ask for something to be done, say what went wrong if it could not be, and look again.
    fn send(&mut self, path: &str, sent: Value) {
        if let Err(problem) = self.ask("POST", path, sent) {
            self.say(&problem);
        }
        self.refresh();
    }

    /// Say something at the foot: for a while, or until something else is said.
    fn say(&mut self, words: &str) {
        self.saying = Some((words.to_owned(), Instant::now()));
    }

    /// Let time pass: look at how things stand, as the page does twice a second, and go on
    /// with the lines that wait to be run.
    pub fn tick(&mut self) {
        self.refresh();
        if self.known.is_empty() {
            self.usage();
        }
        self.advance();
        if self.saying.as_ref().is_some_and(|(_, since)| since.elapsed() > SAID) {
            self.saying = None;
        }
    }

    fn refresh(&mut self) {
        self.refreshed = Instant::now();
        let Ok(state) = self.ask("GET", "/api/state", Value::Null) else { return };
        (self.started, self.asked) = (read(&state["programs"]["started"]), read(&state["programs"]["asked"]));
        (self.found, self.runtimes) = (read(&state["programs"]["found"]), read(&state["runtimes"]));
        // What went wrong is said once, when it is new.
        let count = state["said"][0].as_u64().unwrap_or(0);
        if count != self.heard {
            self.heard = count;
            if let Some(problem) = state["said"][1].as_str() {
                self.say(problem);
            }
        }
        // A program of which some run is asked what it takes: the next of it is given a name,
        // and what it says has where the name goes.
        let runs = self.started.iter().filter(|one| one.ended.is_none() && self.found.contains(&one.program));
        let runs: Vec<String> = runs.map(|one| one.program.clone()).collect();
        for program in &runs {
            self.takes(program);
        }
        if let Some(expanded) = &mut self.expanded {
            let id = expanded.id;
            match self.started.iter().find(|one| one.id == id).map(|one| one.printed.clone()) {
                // One that was taken away has nothing more to show.
                None => self.expanded = None,
                Some(last) => {
                    let more = self.ask("POST", "/api/printed", json!({ "id": id })).map(|more| read(&more["printed"]));
                    self.expanded.as_mut().expect("it is there").printed = more.unwrap_or(last);
                }
            }
        }
        self.settle();
    }

    /// What the tool can be told, and the folders it says are registered.
    fn usage(&mut self) {
        let usage = self.ask("GET", "/api/usage", Value::Null).ok();
        let usage = usage.as_ref().and_then(|said| said["usage"].as_str()).unwrap_or_default().to_owned();
        (self.known, self.folders) = (logic::commands(&usage), logic::registered(&usage));
    }

    /// What a program says it takes, asked of it the first time this is wanted.
    fn takes(&mut self, program: &str) -> Option<String> {
        if !self.takes.contains_key(program) {
            let said = self.ask("POST", "/api/takes", json!({ "program": program })).ok();
            let said = said.and_then(|said| said["takes"].as_str().map(str::to_owned));
            self.takes.insert(program.to_owned(), said);
        }
        self.takes[program].clone()
    }

    /// Whether a program takes its runtime's name after `--runtime`, as far as it has said
    /// what it takes: then the name that one more of it is given is written so.
    fn by_option(&self, program: &str) -> bool {
        let said = self.takes.get(program).cloned().flatten().unwrap_or_default();
        logic::options(&said).iter().any(|option| option == "--runtime")
    }

    /// What one more of a program would be started with.
    fn proposed(&self, program: &str) -> String {
        logic::another(program, &self.started, &self.runtimes, self.by_option(program))
    }

    /// What is in a program's box: what the next would be started with, until something else
    /// is typed there.
    fn typed(&self, program: &str) -> String {
        self.told.get(program).cloned().unwrap_or_else(|| self.proposed(program))
    }

    fn start(&mut self, program: &str, told: &str) {
        self.send("/api/start", json!({ "program": program, "told": told }));
    }

    /// Start a program as its line says it would be: with what is in its box, if that is open.
    fn go(&mut self, program: &str) {
        let told = if self.boxes.contains(program) { self.typed(program) } else { self.proposed(program) };
        self.start(program, &told);
    }

    /// The options a program names that could end what is being typed for it: those that
    /// begin as its last word does, and are not there already.
    fn offered(&self, program: &str, typed: &str) -> Vec<String> {
        let said = self.takes.get(program).cloned().flatten().unwrap_or_default();
        let (piece, there) = (piece(typed), typed.split_whitespace().collect::<Vec<_>>());
        let fits = |option: &String| option.starts_with(piece) && !there.contains(&option.as_str());
        logic::options(&said).into_iter().filter(fits).collect()
    }

    /// What is typed for a program, with the first option that is offered taken.
    fn taken(&self, program: &str, typed: &str) -> String {
        match self.offered(program, typed).first() {
            Some(option) => format!("{}{option} ", &typed[..typed.len() - piece(typed).len()]),
            None => typed.to_owned(),
        }
    }

    /// Those that were started and are shown, the newest first, as the page has them.
    fn shown(&self) -> Vec<&Started> {
        let shows = |one: &&Started| logic::shows(one, &self.running.search, self.running.of.as_deref());
        self.started.iter().rev().filter(shows).collect()
    }

    /// The programs that are listed, family by family.
    fn listed(&self) -> Vec<logic::Family> {
        logic::families(&self.found, &self.programs.search, self.programs.of.as_deref())
    }

    /// What can be selected, line by line from the top: those that were started, the runtimes
    /// of elsewhere, and the programs of each family, two to a line where there is room.
    fn rows(&self) -> Vec<Vec<Cursor>> {
        let started = self.shown().into_iter().map(|one| vec![Cursor::Started(one.id)]);
        let others = logic::others(&self.runtimes).into_iter().map(|home| vec![Cursor::Other(home.runtime.clone())]);
        let mut rows: Vec<Vec<Cursor>> = started.chain(others).collect();
        for family in self.listed() {
            let programs: Vec<Cursor> = family.programs.into_iter().map(Cursor::Program).collect();
            rows.extend(programs.chunks(if self.wide.get() { 2 } else { 1 }).map(<[Cursor]>::to_vec));
        }
        rows
    }

    /// Keep something selected that is there: the first program at first. When what was
    /// selected has gone, the first of all is; but among the programs it stays among them, also
    /// while none of them is listed, since what finds them is still what is typed in.
    fn settle(&mut self) {
        let rows = self.rows();
        let all: Vec<&Cursor> = rows.iter().flatten().collect();
        if self.cursor.as_ref().is_some_and(|cursor| all.contains(&cursor)) {
            return;
        }
        let program = all.iter().find(|each| matches!(each, Cursor::Program(_))).map(|each| (*each).clone());
        let first = all.first().map(|each| (*each).clone());
        self.cursor = match self.cursor.take() {
            None => program.or(first),
            Some(Cursor::Program(gone)) => program.or(Some(Cursor::Program(gone))),
            Some(_) => first,
        };
    }

    /// Move what is selected by so many lines, or along the lines as they are read.
    fn step(&mut self, lines: isize, along: isize) {
        let rows = self.rows();
        let within = |at: isize, most: usize| at.clamp(0, most as isize - 1) as usize;
        let flat: Vec<&Cursor> = rows.iter().flatten().collect();
        // From a program that is not listed, up is the last of what is, and down the first.
        let Some(at) = flat.iter().position(|each| Some(*each) == self.cursor.as_ref()) else {
            let near = if lines + along < 0 { flat.last() } else { flat.first() };
            self.cursor = near.map(|each| (*each).clone()).or(self.cursor.take());
            return;
        };
        if along != 0 {
            self.cursor = Some(flat[within(at as isize + along, flat.len())].clone());
            return;
        }
        let row =
            rows.iter().position(|cells| cells.iter().any(|each| Some(each) == self.cursor.as_ref())).unwrap_or(0);
        let column = rows[row].iter().position(|each| Some(each) == self.cursor.as_ref()).unwrap_or(0);
        let cells = &rows[within(row as isize + lines, rows.len())];
        self.cursor = Some(cells[column.min(cells.len() - 1)].clone());
    }

    /// The colours it is shown in: as chosen, or as the terminal says it is.
    fn look(&self) -> Look {
        if logic::shown(&self.theme, look::system_light()) == "light" { look::LIGHT } else { look::DARK }
    }

    /// The families to choose from in a section, and the next after the one that is chosen:
    /// every family, then each in turn.
    fn next_family(of: &Option<String>, names: Vec<String>) -> Option<String> {
        let all = logic::families(&names, "", None);
        let at = of.as_ref().and_then(|of| all.iter().position(|each| &each.family == of));
        all.get(at.map_or(0, |at| at + 1)).map(|next| next.family.clone())
    }

    /// One that was started, by its number.
    fn one(&self, id: u64) -> Option<Started> {
        self.started.iter().find(|one| one.id == id).cloned()
    }

    /// Run the tool with a line, and wait for it to be done, as the settings do.
    fn tool(&mut self, line: &str) -> Option<Started> {
        let id = match self.ask("POST", "/api/command", json!({ "line": line })) {
            Ok(came) => came["asked"].as_u64()?,
            Err(problem) => return Some(Started { failed: true, printed: vec![problem], ..Started::default() }),
        };
        let began = Instant::now();
        loop {
            self.refresh();
            let done = self.asked.iter().find(|one| one.id == id && one.ended.is_some()).cloned();
            if done.is_some() || began.elapsed() > Duration::from_secs(5) {
                return done;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A key was pressed.
    pub fn key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        match () {
            // Ctrl-C ends this alone, as it ends the page's server: what runs is left running.
            () if ctrl && key.code == KeyCode::Char('c') => self.over = Some(true),
            () if self.expanded.is_some() => self.expanded_key(key.code),
            () if self.dialog.is_some() => self.dialog_key(key.code, ctrl),
            () if self.page == Page::Line => self.line_key(key.code, ctrl),
            () if self.typing.is_some() => self.box_key(key.code, ctrl),
            () => self.programs_key(key.code),
        }
        self.settle();
    }

    /// Something was pasted: into the box that is typed in; or on the command line, where
    /// several lines are lines to run one after another.
    pub fn paste(&mut self, pasted: &str) {
        if self.page == Page::Line && self.dialog.is_none() && self.expanded.is_none() {
            return self.pasted(pasted);
        }
        let first = pasted.lines().next().unwrap_or_default().to_owned();
        first.chars().for_each(|letter| self.key(KeyEvent::new(KeyCode::Char(letter), KeyModifiers::NONE)));
    }

    fn expanded_key(&mut self, code: KeyCode) {
        let Some(expanded) = &mut self.expanded else { return };
        let most = expanded.printed.len();
        match code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('e' | 'q') => self.expanded = None,
            KeyCode::Up | KeyCode::Char('k') => expanded.back = (expanded.back + 1).min(most),
            KeyCode::Down | KeyCode::Char('j') => expanded.back = expanded.back.saturating_sub(1),
            KeyCode::PageUp => expanded.back = (expanded.back + 20).min(most),
            KeyCode::PageDown => expanded.back = expanded.back.saturating_sub(20),
            KeyCode::Home => expanded.back = most,
            KeyCode::End => expanded.back = 0,
            _ => {}
        }
    }

    /// The answers a question has, in the page's words. The last leaves things as they are.
    fn answers(&self, dialog: &Dialog) -> Vec<String> {
        let runs = self.started.iter().filter(|one| one.ended.is_none()).count();
        let it = if runs == 1 { "it" } else { "them" };
        let said: &[&str] = match dialog {
            Dialog::Quit(_) if runs == 0 => &["Quit", "Stay"],
            Dialog::Quit(_) => {
                return vec![format!("Stop {it} and quit"), format!("Leave {it} running"), "Stay".to_owned()];
            }
            Dialog::Shut(..) => &["Shut down", "Stay"],
            Dialog::StopAll(_) => &["Stop them", "Stay"],
            Dialog::Settings(_) => &[],
        };
        said.iter().map(|answer| (*answer).to_owned()).collect()
    }

    fn dialog_key(&mut self, code: KeyCode, ctrl: bool) {
        let Some(dialog) = self.dialog.clone() else { return };
        if let Dialog::Settings(selected) = dialog {
            return self.settings_key(selected, code, ctrl);
        }
        let answers = self.answers(&dialog);
        let chosen = match &dialog {
            Dialog::Quit(chosen) | Dialog::Shut(_, chosen) | Dialog::StopAll(chosen) => *chosen,
            Dialog::Settings(_) => 0,
        };
        let choose = |chosen: usize| match &dialog {
            Dialog::Quit(_) => Dialog::Quit(chosen),
            Dialog::Shut(runtime, _) => Dialog::Shut(runtime.clone(), chosen),
            _ => Dialog::StopAll(chosen),
        };
        match code {
            KeyCode::Esc => self.dialog = None,
            KeyCode::Right | KeyCode::Tab | KeyCode::Down => self.dialog = Some(choose((chosen + 1) % answers.len())),
            KeyCode::Left | KeyCode::BackTab | KeyCode::Up => {
                self.dialog = Some(choose((chosen + answers.len() - 1) % answers.len()));
            }
            KeyCode::Enter => {
                self.dialog = None;
                // The last answer of each is to leave things as they are.
                if chosen + 1 == answers.len() {
                    return;
                }
                match dialog {
                    // With programs running, the first answer stops them and the second leaves
                    // them; with none, there is nothing to stop.
                    Dialog::Quit(_) => {
                        let leave = answers.len() == 2 || chosen == 1;
                        self.send("/api/quit", json!({ "leave": leave }));
                        self.over = Some(leave);
                    }
                    Dialog::Shut(runtime, _) => self.send("/api/shutdown", json!({ "runtime": runtime })),
                    Dialog::StopAll(_) => self.stop_all(),
                    Dialog::Settings(_) => {}
                }
            }
            _ => {}
        }
    }

    fn stop_all(&mut self) {
        let runs: Vec<u64> = self.started.iter().filter(|one| one.ended.is_none()).map(|one| one.id).collect();
        runs.into_iter().for_each(|id| self.send("/api/stop", json!({ "id": id })));
    }

    /// The settings: the folders that are registered, one of them selected; `r` types a folder
    /// to register, `u` takes the selected one out, `k` types where the records are kept, and
    /// `l` chooses which squares the name and the headings are drawn of.
    fn settings_key(&mut self, selected: usize, code: KeyCode, ctrl: bool) {
        let typing = self.typing.clone();
        match (typing, code) {
            (Some(_), KeyCode::Esc) => self.typing = None,
            (Some(Typing::Folder), KeyCode::Enter) => {
                let folder = std::mem::take(&mut self.field);
                self.typing = None;
                self.register("register", folder.trim());
            }
            (Some(Typing::Records), KeyCode::Enter) => {
                let folder = std::mem::take(&mut self.field);
                self.typing = None;
                match self.ask("POST", "/api/records", json!({ "folder": folder.trim() })) {
                    Ok(kept) => {
                        self.kept = kept["folder"].as_str().unwrap_or_default().to_owned();
                        self.noted = "The records are kept there from now on, with those there were.".to_owned();
                    }
                    Err(problem) => self.noted = problem,
                }
            }
            (Some(_), _) => edit(&mut self.field, code, ctrl),
            (None, KeyCode::Esc | KeyCode::Char(',' | 'q')) => self.dialog = None,
            (None, KeyCode::Up) => self.dialog = Some(Dialog::Settings(selected.saturating_sub(1))),
            (None, KeyCode::Down) => {
                let last = self.folders.folders.len().saturating_sub(1);
                self.dialog = Some(Dialog::Settings((selected + 1).min(last)));
            }
            (None, KeyCode::Char('r')) => (self.typing, self.field) = (Some(Typing::Folder), String::new()),
            (None, KeyCode::Char('k')) => (self.typing, self.field) = (Some(Typing::Records), String::new()),
            (None, KeyCode::Char('l')) => {
                self.fine = !self.fine;
                // Remembered for the next time, beside how it is shown.
                let chosen = if self.fine { "fine" } else { "squares" };
                _ = std::fs::write(self.site.choice.with_file_name("letters"), chosen);
            }
            (None, KeyCode::Char('u')) => {
                if let Some(folder) = self.folders.folders.get(selected).cloned() {
                    self.register("unregister", &folder);
                    self.dialog = Some(Dialog::Settings(selected.saturating_sub(1)));
                }
            }
            _ => {}
        }
    }

    /// Have the tool register a folder, or take it out, and read again what is registered.
    fn register(&mut self, command: &str, folder: &str) {
        if folder.is_empty() {
            return;
        }
        let line = format!("{command} {}", logic::line(&[folder.to_owned()]));
        let done = self.tool(&line);
        self.noted = done.map_or("The tool did not answer.".to_owned(), |one| logic::said(&one.printed).join(" "));
        self.usage();
    }

    /// A key in a box among the programs.
    fn box_key(&mut self, code: KeyCode, ctrl: bool) {
        let Some(typing) = self.typing.clone() else { return };
        match (&typing, code) {
            (_, KeyCode::Esc) => self.typing = None,
            (Typing::FindRunning, KeyCode::Enter) => self.typing = None,
            // Enter starts the program, when only one is found.
            (Typing::FindPrograms, KeyCode::Enter) => {
                self.typing = None;
                let found: Vec<String> = self.listed().into_iter().flat_map(|family| family.programs).collect();
                if let [only] = &found[..] {
                    self.cursor = Some(Cursor::Program(only.clone()));
                    self.go(only);
                }
            }
            (Typing::FindRunning, _) => edit(&mut self.running.search, code, ctrl),
            (Typing::FindPrograms, _) => edit(&mut self.programs.search, code, ctrl),
            (Typing::Told(program), KeyCode::Enter) => self.go(program),
            (Typing::Told(program), KeyCode::Tab) => {
                let taken = self.taken(program, &self.typed(program));
                self.told.insert(program.clone(), taken);
            }
            // The arrows bring back what it was told before, the newest first.
            (Typing::Told(program), KeyCode::Up | KeyCode::Down) => {
                let before = logic::earlier(&self.started, program);
                let at = before.iter().position(|told| *told == self.typed(program));
                let next = match (code, at) {
                    (KeyCode::Up, None) => Some(0),
                    (KeyCode::Up, Some(at)) => Some(at + 1),
                    (_, Some(at)) => at.checked_sub(1),
                    (_, None) => None,
                };
                if let Some(told) = next.and_then(|next| before.get(next)) {
                    self.told.insert(program.clone(), told.clone());
                }
            }
            (Typing::Told(program), _) => {
                let mut typed = self.typed(program);
                edit(&mut typed, code, ctrl);
                self.told.insert(program.clone(), typed);
            }
            (Typing::Again(id), KeyCode::Enter) => {
                self.typing = None;
                if let Some(one) = self.one(*id) {
                    self.start(&one.program, &self.again.clone());
                }
            }
            (Typing::Again(id), KeyCode::Tab) => {
                if let Some(one) = self.one(*id) {
                    self.again = self.taken(&one.program, &self.again);
                }
            }
            (Typing::Again(_), _) => edit(&mut self.again, code, ctrl),
            (Typing::Folder | Typing::Records, _) => self.typing = None,
        }
    }

    /// A key among the programs, with no box typed in.
    fn programs_key(&mut self, code: KeyCode) {
        let cursor = self.cursor.clone();
        let in_running = matches!(cursor, Some(Cursor::Started(_) | Cursor::Other(_)));
        match (code, cursor) {
            (KeyCode::Up | KeyCode::Char('k'), _) => self.step(-1, 0),
            (KeyCode::Down | KeyCode::Char('j'), _) => self.step(1, 0),
            (KeyCode::Left | KeyCode::Char('h'), _) => self.step(0, -1),
            (KeyCode::Right | KeyCode::Char('l'), _) => self.step(0, 1),
            (KeyCode::PageUp, _) => self.step(-8, 0),
            (KeyCode::PageDown, _) => self.step(8, 0),
            (KeyCode::Home, _) => self.cursor = self.rows().first().and_then(|row| row.first().cloned()),
            (KeyCode::End, _) => self.cursor = self.rows().last().and_then(|row| row.last().cloned()),
            (KeyCode::Char('2') | KeyCode::Tab, _) => self.turn(Page::Line),
            (KeyCode::Char('t'), _) => {
                self.theme = match self.theme.as_str() {
                    "dark" => "light",
                    "light" => "auto",
                    _ => "dark",
                }
                .to_owned();
                // Remembered for the next time, beside where the records' folder is remembered.
                _ = std::fs::write(self.site.choice.with_file_name("theme"), &self.theme);
            }
            (KeyCode::Char(','), _) => {
                self.usage();
                let kept = self.ask("GET", "/api/records", Value::Null).ok();
                self.kept = kept.and_then(|kept| kept["folder"].as_str().map(str::to_owned)).unwrap_or_default();
                (self.dialog, self.noted) = (Some(Dialog::Settings(0)), String::new());
            }
            (KeyCode::Char('q'), _) => self.dialog = Some(Dialog::Quit(0)),
            // Asked first, when it is more than one that would be stopped.
            (KeyCode::Char('S'), _) => match self.started.iter().filter(|one| one.ended.is_none()).count() {
                0 => {}
                1 => self.stop_all(),
                _ => self.dialog = Some(Dialog::StopAll(0)),
            },
            (KeyCode::Char('C'), _) => self.send("/api/forget", json!({})),
            (KeyCode::Char('/'), _) if in_running => self.typing = Some(Typing::FindRunning),
            (KeyCode::Char('/'), _) => self.typing = Some(Typing::FindPrograms),
            (KeyCode::Char('f'), _) if in_running => {
                let names = self.started.iter().map(|one| one.program.clone()).collect();
                self.running.of = Self::next_family(&self.running.of, names);
            }
            (KeyCode::Char('f'), _) => self.programs.of = Self::next_family(&self.programs.of, self.found.clone()),
            (KeyCode::Enter, Some(Cursor::Program(program))) => self.go(&program),
            (KeyCode::Char('a'), Some(Cursor::Program(program))) => {
                // The box is opened and typed in; or closed, and what was left empty forgotten.
                if !self.boxes.remove(&program) {
                    self.boxes.insert(program.clone());
                    self.takes(&program);
                    self.typing = Some(Typing::Told(program));
                } else if self.told.get(&program).is_some_and(String::is_empty) {
                    self.told.remove(&program);
                }
            }
            (KeyCode::Char('s'), Some(Cursor::Other(runtime))) => self.dialog = Some(Dialog::Shut(runtime, 0)),
            (code, Some(Cursor::Started(id))) => self.started_key(code, id),
            _ => {}
        }
    }

    /// A key for one that was started.
    fn started_key(&mut self, code: KeyCode, id: u64) {
        let Some(one) = self.one(id) else { return };
        match (code, one.ended.is_some()) {
            (KeyCode::Enter | KeyCode::Char('e'), _) => {
                self.expanded = Some(Expanded { id, printed: one.printed.clone(), back: 0 });
                self.refresh();
            }
            (KeyCode::Char('o'), _) => {
                if !self.open.remove(&id) {
                    self.open.insert(id);
                }
            }
            // Pressed again on one that did not shut down, it ends it.
            (KeyCode::Char('s'), false) => self.send("/api/stop", json!({ "id": id })),
            // Started again as it was: or, if its name was taken, under one that is free.
            (KeyCode::Char('r'), true) => match logic::clash(&one) {
                Some(taken) => {
                    self.takes(&one.program);
                    let unused = logic::free(&taken, &self.runtimes);
                    self.start(&one.program, &logic::named(&one.told, &unused, self.by_option(&one.program)));
                }
                None => self.start(&one.program, &logic::line(&one.told)),
            },
            // The box opens with what it was started with, to be added to or changed.
            (KeyCode::Char('a'), true) => {
                self.takes(&one.program);
                (self.typing, self.again) = (Some(Typing::Again(id)), logic::line(&one.told));
            }
            (KeyCode::Char('c'), true) => self.send("/api/forget", json!({ "id": id })),
            _ => {}
        }
    }

    /// Show the programs, or the command line.
    fn turn(&mut self, page: Page) {
        (self.page, self.typing) = (page, None);
        if page == Page::Line {
            self.look_at_machine();
        }
    }
}

/// The word that is being typed at the end of a line: nothing, after a space.
fn piece(typed: &str) -> &str {
    if typed.ends_with(char::is_whitespace) { "" } else { typed.split_whitespace().last().unwrap_or_default() }
}

/// Run the terminal over a site until it is asked to end: draw it, take the keys, and let time
/// pass. The site is given back, with whether the programs that run are to be left running.
pub fn run(site: Site) -> std::io::Result<(Site, bool)> {
    // Where there is no terminal to draw on, that is said, and nothing has been begun.
    let mut terminal = ratatui::try_init()?;
    let mut term = Term::new(site);
    // What is pasted comes whole, so that several lines are known to be several.
    _ = ratatui::crossterm::execute!(std::io::stdout(), event::EnableBracketedPaste);
    term.tick();
    let ended = loop {
        if let Some(leave) = term.over() {
            break Ok(leave);
        }
        if let Err(error) = terminal.draw(|frame| term.draw(frame)) {
            break Err(error);
        }
        // A key is acted on at once; with none, time passes twice a second.
        let left = REFRESH.saturating_sub(term.refreshed.elapsed());
        match event::poll(left.min(Duration::from_millis(100))) {
            Ok(true) => match event::read() {
                Ok(Event::Key(key)) => term.key(key),
                Ok(Event::Paste(pasted)) => term.paste(&pasted),
                Ok(_) => {}
                Err(error) => break Err(error),
            },
            Ok(false) => {}
            Err(error) => break Err(error),
        }
        if term.refreshed.elapsed() >= REFRESH {
            term.tick();
        }
    };
    _ = ratatui::crossterm::execute!(std::io::stdout(), event::DisableBracketedPaste);
    ratatui::restore();
    ended.map(|leave| (term.into_site(), leave))
}
