//! The command line: what would be typed after `triq` in a terminal, with what the command
//! takes said under it and the names that could end the word being typed; and under that what
//! came of each line, the newest first, or the cheat sheet. As on the page: a line is done when
//! the one before it is, `list`, `watch` and `json` are drawn from what the runtimes report,
//! the name of a program starts it, and the rest is the tool's.
use super::draw::{button, plain, span, spread};
use super::look::{GO, Look, STOP};
use super::several::Several;
use super::{Page, Term, edit};
use crate::logic::{self, Started};
use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph, Wrap};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How many lines are kept, with what came of them.
const KEPT: usize = 40;
/// How often a list that is kept up to date is looked at again.
const LIVE: Duration = Duration::from_millis(900);

/// What came of a line.
#[derive(Debug, Clone, PartialEq)]
enum Came {
    Sent,
    /// The machine as it was looked at, to be drawn, and how fast samples passed through its
    /// ports then; whether it is kept up to date; and the pattern it is narrowed by, if it is.
    List {
        machine: Vec<Value>,
        rates: Value,
        live: bool,
        filter: Option<String>,
    },
    /// The same as JSON: all of it, or what is of one kind.
    Json {
        machine: Vec<Value>,
        only: Option<String>,
    },
    Wrong(String),
    /// A program was started: by its number.
    Started(u64),
    /// The tool was run with a command: by its number, and as it was last told of.
    Asked {
        id: u64,
        seen: Option<Started>,
    },
}

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    key: u64,
    line: String,
    came: Came,
    /// How many lines that were pasted with it were not run, because it failed.
    rest: usize,
}

/// What the command line holds.
#[derive(Debug, Default)]
pub(super) struct Lines {
    /// The line as it is typed.
    line: String,
    /// What was typed before, the newest last, and which of them the arrows have brought back.
    before: Vec<String>,
    recall: usize,
    /// The lines that were run, the newest last, each with what came of it.
    entries: Vec<Entry>,
    made: u64,
    /// Whether the cheat sheet is shown in the place of the answers, and which of its lines to
    /// try is selected.
    sheet: bool,
    picked: usize,
    /// Lines that were pasted together, in the box where they are changed before they are run
    /// or forgotten.
    several: Option<Several>,
    /// The lines that wait to be run, and the one that is being done, since when.
    queue: VecDeque<String>,
    doing: Option<(u64, Instant)>,
    looked: Option<Instant>,
    scroll: usize,
}

/// What the names all begin with.
fn common(names: &[String]) -> &str {
    let first = names.first().map_or("", String::as_str);
    let shared =
        |name: &String| first.char_indices().zip(name.chars()).take_while(|((_, one), other)| one == other).count();
    let letters = names.iter().map(shared).min().unwrap_or(0);
    first.char_indices().nth(letters).map_or(first, |(at, _)| &first[..at])
}

impl Term {
    /// Look at the machine, as the page does when its line is clicked into.
    pub(super) fn look_at_machine(&mut self) -> Vec<Value> {
        if let Ok(machine) = self.ask("GET", "/api/machine", Value::Null) {
            self.machine = serde_json::from_value(machine).unwrap_or_default();
        }
        self.lines.looked = Some(Instant::now());
        self.machine.clone()
    }

    /// How fast samples pass through each port of the machine, as the application counted it.
    fn look_at_rates(&mut self) -> Value {
        self.ask("GET", "/api/rates", Value::Null).unwrap_or_default()
    }

    /// The names that could end the word being typed.
    fn offers(&self) -> Vec<String> {
        if self.lines.line.trim().is_empty() {
            return Vec::new();
        }
        let known: Vec<String> = self.known.iter().map(|each| each.command.clone()).collect();
        logic::offers(&self.lines.line, &known, &self.found, &self.machine)
    }

    /// The lines to try on the cheat sheet, in the order they are drawn in.
    fn examples(&self) -> Vec<String> {
        let parts = logic::sheet(&self.known, &self.machine, &self.found);
        parts.into_iter().flat_map(|part| part.entries).map(|entry| entry.example).collect()
    }

    /// Do what a line says. What comes of it is under the line at once, and is waited for
    /// before the next line is done.
    fn run(&mut self, line: &str) {
        let line = line.trim();
        let typed = line.strip_prefix("triq").filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
        let typed = typed.map_or(line, str::trim_start).to_owned();
        if typed.is_empty() {
            return;
        }
        self.lines.before.push(typed.clone());
        self.lines.recall = self.lines.before.len();
        if typed == "clear" {
            return self.lines.entries.clear();
        }
        // A list that was kept up to date is left as it is once something else is typed.
        for entry in &mut self.lines.entries {
            if let Came::List { live, .. } = &mut entry.came {
                *live = false;
            }
        }
        let (only, filter) = (logic::kind_in(&typed), logic::filter_in(&typed));
        // What is no pattern is said to be none, before anything is looked at.
        let refused = filter.as_ref().and_then(|pattern| logic::matching(&[], pattern).err());
        let came = match typed.as_str() {
            _ if refused.is_some() => Came::Wrong(refused.unwrap_or_default()),
            _ if matches!(typed.as_str(), "list" | "watch") || filter.is_some() => {
                let (machine, rates) = (self.look_at_machine(), self.look_at_rates());
                Came::List { machine, rates, live: typed.starts_with("watch"), filter }
            }
            _ if typed == "json" || only.is_some() => Came::Json { machine: self.look_at_machine(), only },
            _ => match self.ask("POST", "/api/command", json!({ "line": typed })) {
                Ok(came) => match (came["started"].as_u64(), came["asked"].as_u64()) {
                    (Some(id), _) => Came::Started(id),
                    (_, Some(id)) => Came::Asked { id, seen: None },
                    _ => Came::Sent,
                },
                Err(problem) => Came::Wrong(problem),
            },
        };
        self.lines.made += 1;
        self.lines.entries.push(Entry { key: self.lines.made, line: typed, came, rest: 0 });
        let over = self.lines.entries.len().saturating_sub(KEPT);
        self.lines.entries.drain(..over);
        (self.lines.doing, self.lines.scroll) = (Some((self.lines.made, Instant::now())), 0);
        self.refresh();
    }

    /// Go on with the lines: see what has come of those that were run, keep a list up to date
    /// that is to be, and when the line that is being done is done, do the next.
    pub(super) fn advance(&mut self) {
        let asked = self.asked.clone();
        for entry in &mut self.lines.entries {
            // The server forgets a command after a while: the line keeps what was last seen.
            if let Came::Asked { id, seen } = &mut entry.came {
                *seen = asked.iter().find(|one| one.id == *id).cloned().or(seen.take());
            }
        }
        let live = self.lines.entries.iter().any(|entry| matches!(entry.came, Came::List { live: true, .. }));
        if live && self.lines.looked.is_none_or(|at| at.elapsed() > LIVE) {
            let now = (self.look_at_machine(), self.look_at_rates());
            for entry in &mut self.lines.entries {
                if let Came::List { machine, rates, live: true, .. } = &mut entry.came {
                    (*machine, *rates) = now.clone();
                }
            }
        }
        if let Some((key, began)) = self.lines.doing {
            let entry = self.lines.entries.iter().find(|entry| entry.key == key).cloned();
            // Until the tool has ended; or, for a program that was started, until it is a
            // runtime that can be asked things, or has ended, or three seconds have passed.
            let (waits, failed) = match entry.as_ref().map(|entry| &entry.came) {
                Some(Came::Asked { seen: Some(one), .. }) => (one.ended.is_none(), one.failed),
                Some(Came::Started(id)) => match self.one(*id) {
                    Some(one) => (
                        one.ended.is_none() && one.runtime.is_none() && began.elapsed() < Duration::from_secs(3),
                        one.failed,
                    ),
                    None => (false, false),
                },
                Some(Came::Wrong(_)) => (false, true),
                _ => (false, false),
            };
            if waits && began.elapsed() < Duration::from_secs(60) {
                return;
            }
            self.lines.doing = None;
            // Of lines that were pasted together, the first that fails is the last that is run.
            if failed && !self.lines.queue.is_empty() {
                let rest = self.lines.queue.drain(..).count();
                if let Some(entry) = self.lines.entries.iter_mut().find(|entry| entry.key == key) {
                    entry.rest = rest;
                }
            }
        }
        if let Some(next) = self.lines.queue.pop_front() {
            self.run(&next);
        }
    }

    /// Something was pasted on the command line: several lines are lines to run one after
    /// another, which are put in a box to be changed first; one is typed. With the box there
    /// already, what is pasted goes into it.
    pub(super) fn pasted(&mut self, pasted: &str) {
        if let Some(several) = &mut self.lines.several {
            return several.paste(pasted);
        }
        match &logic::batch(pasted)[..] {
            [] => {}
            [one] => self.lines.line.push_str(one),
            several => self.lines.several = Some(Several::new(several.to_vec())),
        }
    }

    /// A key on the command line.
    pub(super) fn line_key(&mut self, code: KeyCode, ctrl: bool) {
        // With lines that were pasted in their box, Esc forgets them, Enter runs what the box
        // holds then, and every other key is the box's. Without its last line the box is gone.
        if let Some(mut several) = self.lines.several.take() {
            match code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    self.lines.queue.extend(several.held());
                    self.lines.sheet = false;
                    self.advance();
                }
                _ => {
                    several.key(code, ctrl);
                    self.lines.several = Some(several).filter(|several| !several.lines.is_empty());
                }
            }
            return;
        }
        let lines = &mut self.lines;
        match code {
            KeyCode::Esc => self.turn(Page::Programs),
            // On the cheat sheet, with nothing typed, the line to try that is selected is typed.
            KeyCode::Enter if lines.sheet && lines.line.trim().is_empty() => {
                let examples = self.examples();
                if let Some(example) = examples.get(self.lines.picked) {
                    (self.lines.line, self.lines.sheet) = (example.clone(), false);
                }
            }
            KeyCode::Enter => {
                let line = std::mem::take(&mut lines.line);
                lines.queue.push_back(line);
                lines.sheet = false;
                self.advance();
            }
            // Tab takes as much as the names that are offered all begin with, or the first.
            KeyCode::Tab => {
                let names = self.offers();
                let Some(first) = names.first() else { return };
                let (line, shared) = (&self.lines.line, common(&names));
                let typed = if line.ends_with(char::is_whitespace) {
                    0
                } else {
                    line.split_whitespace().last().map_or(0, str::len)
                };
                self.lines.line = match names.len() > 1 && shared.len() > typed {
                    true => logic::completed(line, shared).trim_end().to_owned(),
                    false => logic::completed(line, first),
                };
            }
            KeyCode::BackTab => (lines.sheet, lines.scroll) = (!lines.sheet, 0),
            KeyCode::Char('l') if ctrl => lines.entries.clear(),
            KeyCode::Up | KeyCode::Down if lines.sheet => {
                let most = self.examples().len().saturating_sub(1);
                let picked = self.lines.picked;
                self.lines.picked = if code == KeyCode::Up { picked.saturating_sub(1) } else { (picked + 1).min(most) };
            }
            // The arrows bring back what was typed before.
            KeyCode::Up => {
                lines.recall = lines.recall.saturating_sub(1);
                lines.line = lines.before.get(lines.recall).cloned().unwrap_or_default();
            }
            KeyCode::Down => {
                lines.recall = (lines.recall + 1).min(lines.before.len());
                lines.line = lines.before.get(lines.recall).cloned().unwrap_or_default();
            }
            KeyCode::PageUp => lines.scroll = lines.scroll.saturating_sub(10),
            KeyCode::PageDown => lines.scroll += 10,
            _ => edit(&mut lines.line, code, ctrl),
        }
    }

    /// The keys of the command line, for the foot.
    pub(super) fn line_keys(&self) -> Vec<(&'static str, String)> {
        let said = |does: &str| does.to_owned();
        if self.lines.several.is_some() {
            let mut all = vec![("Enter", said("Run them")), ("Esc", said("Forget them"))];
            all.extend([("↑↓←→", said("to where a letter goes")), ("Ctrl-N", said("a new line"))]);
            all.extend([("Ctrl-K", said("takes the line out")), ("Ctrl-U", said("empties it"))]);
            return all;
        }
        let other = if self.lines.sheet { "Answers" } else { "Cheat sheet" };
        // The way back first: where the window is narrow, the last of them are not seen.
        let mut all = vec![("Enter", said("Run")), ("Esc", said("Programs")), ("Tab", said("takes what is offered"))];
        all.push(("↑↓", said(if self.lines.sheet { "a line to try" } else { "what was typed before" })));
        all.extend([("Shift-Tab", said(other)), ("Ctrl-L", said("Clear")), ("PgUp PgDn", said("scroll"))]);
        all
    }

    /// A node of a list, of that runtime, with its ports under it: what each input hears, how
    /// many inputs each output is heard by, and how fast samples pass through each. Its name
    /// and its kind are written so many letters wide, so that the nodes of a runtime are in
    /// columns.
    fn node_lines(
        look: &Look,
        (runtime, wide): (&str, [usize; 2]),
        node: &Value,
        rates: &Value,
        lines: &mut Vec<Line<'static>>,
    ) {
        let text = |of: &Value, name: &str| of[name].as_str().unwrap_or_default().to_owned();
        let where_ = match &node["placement"] {
            Value::Null => "run by its program".to_owned(),
            Value::String(_) => "own thread".to_owned(),
            placed => format!("pool {}", text(placed, "Pool")),
        };
        // A node that its program runs itself is not counted by the runtime.
        let runs = if node["placement"].is_null() {
            String::new()
        } else {
            format!("{} runs", node["runs"].as_u64().unwrap_or(0))
        };
        let standing = logic::standing(node);
        let dot = match standing.as_str() {
            "running" => look.good,
            "paused" => look.warn,
            _ => STOP.0,
        };
        let [named, kinded] = wide;
        lines.push(Line::from(vec![
            span("  ■ ", look.of(dot)),
            span(format!("{:named$}  ", text(node, "name")), look.of(look.text).add_modifier(Modifier::BOLD)),
            span(format!("{:kinded$}  {where_}  {standing}  {runs}", text(node, "kind")), look.of(look.dim)),
        ]));
        let carried = |port: &Value| {
            format!("{}{}", text(&port["message"], "name"), if port["message"]["slice"] == true { "[]" } else { "" })
        };
        let number = |of: &Value, name: &str| of[name].as_u64().unwrap_or(0);
        if let Some(why) = node["state"]["Stopped"].as_str() {
            lines.push(Line::from(span(format!("      stopped by a panic: {why}"), look.of(look.bad))));
        }
        // A port, with its rate after what it carries: nothing for one that has no rate yet.
        let ported = |said: String, port: &str, after: String| {
            let passing = logic::rate(rates, port);
            let comma = if passing.is_empty() { "" } else { ", " };
            Line::from(vec![
                span(format!("{said}{comma}"), look.of(look.faint)),
                span(passing, look.of(look.ink)),
                span(after, look.of(look.faint)),
            ])
        };
        for input in node["inputs"].as_array().into_iter().flatten() {
            let port = &input["port"];
            let name = format!("{runtime}/{}/{}", text(node, "name"), text(port, "name"));
            lines.push(ported(format!("      in {} {}", text(port, "name"), carried(port)), &name, String::new()));
            for source in input["sources"].as_array().into_iter().flatten() {
                let heard = format!(
                    "        ← {}: {} received, {} lost, {} us",
                    text(source, "output"),
                    number(source, "received"),
                    number(source, "lost"),
                    number(source, "latency_us")
                );
                lines.push(Line::from(span(heard, look.of(look.faint))));
            }
        }
        for output in node["outputs"].as_array().into_iter().flatten() {
            let (port, heard) = (&output["port"], number(output, "subscribers"));
            let heard_by = format!(
                "      out {} {} → {heard} {}",
                text(port, "name"),
                carried(port),
                if heard == 1 { "input" } else { "inputs" }
            );
            lines.push(ported(heard_by, &text(output, "service"), format!(", {} sent", number(output, "sent"))));
        }
    }

    /// The machine as `triq list` tells it, drawn: each runtime, with its name on a bar of its
    /// own as the page has it, its pools, the kinds it offers, and its nodes.
    fn list_lines(look: &Look, machine: &[Value], rates: &Value, width: usize, lines: &mut Vec<Line<'static>>) {
        for home in machine {
            let members = |name: &str| home[name].as_array().cloned().unwrap_or_default();
            let named = |of: &Value, name: &str| of[name].as_str().unwrap_or_default().to_owned();
            let pools: Vec<String> = members("pools")
                .iter()
                .map(|pool| format!("pool {} ×{}", named(pool, "name"), pool["threads"].as_u64().unwrap_or(0)))
                .collect();
            let nodes = members("nodes");
            let bar = Style::new().bg(look.out_of(look.well));
            let name = vec![
                span(format!(" {}", named(home, "runtime")), bar.fg(look.name).add_modifier(Modifier::BOLD)),
                span(format!("  pid {}  {}", home["pid"].as_u64().unwrap_or(0), pools.join(", ")), bar.fg(look.dim)),
            ];
            let count = format!("{} {} ", nodes.len(), if nodes.len() == 1 { "node" } else { "nodes" });
            lines.push(spread(name, vec![span(count, bar.fg(look.faint))], width, bar));
            let kinds: Vec<String> = members("factories").iter().map(|factory| named(factory, "kind")).collect();
            if !kinds.is_empty() {
                lines.push(Line::from(vec![
                    span("  kinds ", look.of(look.text).add_modifier(Modifier::BOLD)),
                    span(kinds.join(", "), look.of(look.dim)),
                ]));
            }
            // The widest name among them, and the widest kind: every node's are written as wide.
            let wide = ["name", "kind"].map(|said| nodes.iter().map(|node| named(node, said).chars().count()).max());
            let of = (named(home, "runtime"), wide.map(Option::unwrap_or_default));
            nodes.iter().for_each(|node| Self::node_lines(look, (&of.0, of.1), node, rates, lines));
        }
    }

    /// A table: its headings, and its rows, each column as wide as the widest in it.
    fn table_lines(look: &Look, headings: &[&str], rows: &[Vec<String>], lines: &mut Vec<Line<'static>>) {
        let width =
            |column: usize| rows.iter().map(|row| row[column].len()).chain([headings[column].len()]).max().unwrap_or(0);
        let widths: Vec<usize> = (0..headings.len()).map(width).collect();
        let row = |cells: Vec<String>| {
            cells.iter().zip(&widths).map(|(cell, width)| format!("{cell:<width$}   ")).collect::<String>()
        };
        let head = row(headings.iter().map(|heading| heading.to_uppercase()).collect());
        lines.push(Line::from(span(head, look.of(look.faint).add_modifier(Modifier::BOLD))));
        lines.extend(rows.iter().map(|cells| Line::from(span(row(cells.clone()), look.of(look.ink)))));
    }

    /// What came of a line, as it is drawn under it; and what is said beside the line.
    fn answer_lines(&self, look: &Look, entry: &Entry, width: usize, lines: &mut Vec<Line<'static>>) -> &'static str {
        let said = |words: String, colour| Line::from(span(words, look.of(colour)));
        let text = |printed: &[String], lines: &mut Vec<Line<'static>>| {
            lines.extend(printed.iter().map(|line| said(line.clone(), look.ink)))
        };
        let mut note = "";
        match &entry.came {
            Came::Sent => lines.push(said("sent".to_owned(), look.faint)),
            Came::List { machine, rates, live, filter } => {
                note = if *live { "kept up to date" } else { "" };
                // Narrowed by a pattern, it is the nodes the pattern is found in: the pattern
                // was tried when the line was run.
                let found = filter.as_ref().and_then(|pattern| logic::matching(machine, pattern).ok());
                let found = found.as_ref().unwrap_or(machine);
                match (machine.is_empty(), found.is_empty()) {
                    (true, _) => lines.push(said("No runtime is running on this machine.".to_owned(), look.dim)),
                    (_, true) => lines.push(said(
                        "No node on this machine has that in its name, its kind or its group.".to_owned(),
                        look.dim,
                    )),
                    _ => Self::list_lines(look, found, rates, width, lines),
                }
            }
            Came::Json { machine, only } => {
                let asked = only.as_ref().map_or(machine.clone(), |kind| logic::of_kind(machine, kind));
                let json = serde_json::to_string_pretty(&asked).unwrap_or_default();
                lines.extend(json.lines().map(|line| said(line.to_owned(), look.ink)));
            }
            Came::Wrong(problem) => lines.push(said(problem.clone(), look.bad)),
            Came::Started(id) => {
                let program = self.one(*id).map_or(String::new(), |one| format!(" {}", one.program));
                lines.push(said(format!("started{program} as a program: it is under Running"), look.good));
            }
            Came::Asked { seen: None, .. } => {}
            Came::Asked { seen: Some(one), .. } => {
                let printed = logic::said(&one.printed);
                let fields = (one.told.first().is_some_and(|told| told == "fields"))
                    .then(|| logic::fields_of(&one.printed))
                    .flatten();
                let usage = (one.told.first().is_some_and(|told| told == "help"))
                    .then(|| logic::commands(&one.printed.join("\n")));
                match (&one.ended, one.failed) {
                    (None, _) => {
                        note = "running";
                        lines.push(said("running".to_owned(), look.faint));
                        text(&printed, lines);
                    }
                    (Some(ended), true) => match printed.is_empty() {
                        true => lines.push(said(ended.clone(), look.bad)),
                        false => lines.extend(printed.iter().map(|line| said(line.clone(), look.bad))),
                    },
                    _ if fields.is_some() => {
                        let rows: Vec<Vec<String>> = fields
                            .into_iter()
                            .flatten()
                            .map(|field| vec![field.part, field.kind, field.at.to_string(), field.name])
                            .collect();
                        Self::table_lines(look, &["in", "stored as", "at byte", "number"], &rows, lines);
                    }
                    _ if usage.as_ref().is_some_and(|usage| !usage.is_empty()) => {
                        let rows: Vec<Vec<String>> = usage
                            .into_iter()
                            .flatten()
                            .map(|each| vec![each.command, each.takes, each.about])
                            .collect();
                        Self::table_lines(look, &["command", "takes", "for"], &rows, lines);
                    }
                    _ if printed.is_empty() => lines.push(said("done".to_owned(), look.good)),
                    _ => text(&printed, lines),
                }
            }
        }
        if entry.rest > 0 {
            let (lines_, were) = if entry.rest == 1 {
                ("the line".to_owned(), "was")
            } else {
                (format!("the {} lines", entry.rest), "were")
            };
            lines.push(said(format!("{lines_} after it {were} not run"), look.warn));
        }
        note
    }

    /// The cheat sheet: the commands the tool has, by what they are for, each with what it
    /// takes, a sentence, and a line to try, of which one is selected.
    fn sheet_lines(&self, look: &Look, lines: &mut Vec<Line<'static>>) -> (usize, usize) {
        let (mut at, mut picked) = (0, (0, 0));
        for part in logic::sheet(&self.known, &self.machine, &self.found) {
            lines.push(Line::from(span(part.title.to_uppercase(), look.of(look.accent).add_modifier(Modifier::BOLD))));
            for entry in part.entries {
                let chosen = at == self.lines.picked;
                let from = lines.len();
                lines.push(Line::from(vec![
                    span(format!("  {} ", entry.command), look.of(look.name).add_modifier(Modifier::BOLD)),
                    span(entry.takes, look.of(look.faint)),
                ]));
                lines.push(Line::from(span(format!("    {}", entry.about), look.of(look.dim))));
                let ground = if chosen { look.of(look.text).bg(look.lifted) } else { look.of(look.ink) };
                lines.push(Line::from(vec![
                    span("    ", look.of(look.dim)),
                    span("triq ", ground.fg(look.prompt)),
                    span(format!("{} ", entry.example), ground),
                ]));
                if chosen {
                    picked = (from, lines.len());
                }
                at += 1;
            }
            lines.push(Line::default());
        }
        let keys = "On the line: Tab takes what is offered, the arrows bring back what was typed before, quotes are as in a terminal, and clear takes the answers away. Here: the arrows choose a line to try, and Enter types it.";
        lines.push(Line::from(span(keys, look.of(look.faint))));
        picked
    }

    /// The command line as it is drawn: its heading, and under it, sunk in as a terminal is, the
    /// line with what runs it, what its command takes, what is offered, and the answers or the
    /// cheat sheet.
    pub(super) fn line_page(&self, frame: &mut Frame, look: &Look, area: Rect) {
        let lines_ = &self.lines;
        let tab = |name: &str, shown: bool| {
            let style = match shown {
                true => look.of(look.text).bg(look.lifted).add_modifier(Modifier::BOLD),
                false => look.of(look.dim).bg(look.surface),
            };
            span(format!(" {name} "), style)
        };
        let right = vec![
            tab("Answers", !lines_.sheet),
            tab("Cheat sheet", lines_.sheet),
            span("  ", Style::new()),
            plain(look, "Clear", look.bg),
        ];
        let mut heading = self.heading(look, ("THE TRIQ TOOL", "COMMAND LINE"), look.cyan, right, area.width as usize);
        heading.push(Line::default());
        let over = (heading.len() as u16).min(area.height);
        frame.render_widget(Paragraph::new(heading), Rect { height: over, ..area });
        let sunk = Rect { y: area.y + over, height: area.height - over, ..area };
        frame.render_widget(Block::new().style(Style::new().bg(look.well)), sunk);
        let inside =
            Rect { x: sunk.x + 2, y: sunk.y + 1, width: sunk.width - 4, height: sunk.height.saturating_sub(1) };
        let width = inside.width as usize;
        // The line shows its end, where it is longer than there is room for.
        let run = button("Run", GO);
        let room = width.saturating_sub("triq ▸ ".chars().count() + run.width() + 1);
        // The cursor is on the line, unless it is in the box of lines that were pasted.
        let typed = format!("{}{}", lines_.line, if lines_.several.is_some() { "" } else { "█" });
        let typed: String = typed.chars().skip(typed.chars().count().saturating_sub(room)).collect();
        let mut top = vec![
            Line::from(vec![
                span("triq ▸ ", look.of(look.prompt).add_modifier(Modifier::BOLD)),
                span(format!("{typed:<room$}"), look.of(look.text).bg(look.out_of(look.well))),
                span(" ", Style::new()),
                run,
            ]),
            Line::from(span(logic::hint(&lines_.line, &self.known).unwrap_or_default(), look.of(look.faint))),
        ];
        let offers = self.offers();
        if !offers.is_empty() {
            // The first is the one Tab takes.
            let offer = |(at, name): (usize, &String)| {
                let ink = if at == 0 { look.accent } else { look.ink };
                [span(format!(" {name} "), look.of(ink).bg(look.out_of(look.well))), span(" ", Style::new())]
            };
            top.push(Line::from(offers.iter().enumerate().flat_map(offer).collect::<Vec<_>>()));
        }
        if let Some(several) = &lines_.several {
            top.extend(several.drawn(look, width));
        }
        top.push(Line::from(span("─".repeat(width), look.of(look.line))));
        let height = (top.len() as u16).min(inside.height);
        frame.render_widget(Paragraph::new(top), Rect { height, ..inside });
        let under = Rect { y: inside.y + height, height: inside.height - height, ..inside };
        let mut lines: Vec<Line<'static>> = Vec::new();
        let mut scroll = lines_.scroll;
        if lines_.sheet {
            let picked = self.sheet_lines(look, &mut lines);
            // The line to try that is selected is kept in sight.
            if picked.1 > under.height as usize {
                scroll = picked.1 - under.height as usize;
            }
        } else if lines_.entries.is_empty() {
            let none = "Type what you would type after triq in a terminal: list, connect and an output and an input, pause and a node, or the name of a program. Tab takes what is offered, and the arrows bring back what was typed before. Several lines pasted at once can be changed before they are run, one after another.";
            lines.push(Line::from(span(none, look.of(look.dim))));
        } else {
            // The newest first.
            for entry in lines_.entries.iter().rev() {
                let at = lines.len();
                lines.push(Line::default());
                let note = self.answer_lines(look, entry, width, &mut lines);
                let typed = vec![
                    span("triq ", look.of(look.prompt)),
                    span(entry.line.clone(), look.of(look.text).add_modifier(Modifier::BOLD)),
                ];
                lines[at] = spread(typed, vec![span(note, look.of(look.faint))], width, Style::new());
                lines.push(Line::default());
            }
        }
        let scroll = scroll.min(lines.len().saturating_sub(1));
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).scroll((scroll as u16, 0)), under);
    }
}
