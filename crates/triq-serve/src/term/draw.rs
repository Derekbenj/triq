//! How the terminal is drawn: the top with triq's name and what runs, the counts, the two it
//! shows, and the foot with the keys for what is selected; the programs; and what is asked or
//! shown in front of them. In the page's words and colours.
use super::look::Look;
use super::{Cursor, Dialog, PRINTED, Page, Term, Typing};
use crate::logic::{self, Started};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};

/// A window narrower or lower than this has no room for it.
const SMALLEST: (u16, u16) = (64, 18);
/// From this many letters across, the programs of a family are two to a line.
const WIDE: u16 = 100;

pub(super) fn span(text: impl Into<String>, style: Style) -> Span<'static> {
    Span::styled(text.into(), style)
}

/// A line with something at its left and something at its right, as wide as it is given.
pub(super) fn spread(
    left: Vec<Span<'static>>,
    right: Vec<Span<'static>>,
    width: usize,
    ground: Style,
) -> Line<'static> {
    let taken: usize = left.iter().chain(&right).map(Span::width).sum();
    let between = span(" ".repeat(width.saturating_sub(taken)), ground);
    Line::from(left.into_iter().chain([between]).chain(right).collect::<Vec<_>>())
}

/// The keys for something, as the foot says them: each key, and in the page's word what it does.
fn keys(look: &Look, all: &[(&str, String)]) -> Vec<Span<'static>> {
    let key = |(key, does): &(&str, String)| {
        [
            span(format!(" {key} "), look.of(look.accent).add_modifier(Modifier::BOLD)),
            span(format!("{does} "), look.of(look.dim)),
        ]
    };
    all.iter().flat_map(key).collect()
}

impl Term {
    pub fn draw(&self, frame: &mut Frame) {
        let (look, area) = (self.look(), frame.area());
        frame.render_widget(Block::new().style(look.of(look.text)), area);
        if area.width < SMALLEST.0 || area.height < SMALLEST.1 {
            let small = "This window is too small for triq serve: make it larger.";
            return frame.render_widget(Paragraph::new(small).wrap(Wrap { trim: true }), area);
        }
        self.wide.set(area.width >= WIDE);
        let part = |y: u16, height: u16| Rect { x: area.x, y: area.y + y, width: area.width, height };
        self.top(frame, &look, part(0, 3));
        self.counts(frame, &look, part(3, 1));
        self.tabs(frame, &look, part(4, 2));
        let body = Rect { x: area.x + 1, y: area.y + 6, width: area.width - 2, height: area.height - 7 };
        match self.page {
            Page::Programs => self.programs_page(frame, &look, body),
            Page::Line => self.line_page(frame, &look, body),
        }
        self.foot(frame, &look, part(area.height - 1, 1));
        if let Some(expanded) = &self.expanded {
            self.expanded_window(frame, &look, area, expanded);
        }
        if let Some(dialog) = &self.dialog {
            self.dialog_window(frame, &look, area, dialog);
        }
    }

    /// triq's name, what runs, and how it is shown.
    fn top(&self, frame: &mut Frame, look: &Look, area: Rect) {
        let ground = Style::new().bg(look.top);
        frame.render_widget(Block::new().style(ground), area);
        frame.render_widget(Paragraph::new(look.mark()), Rect { x: area.x + 2, width: 25, ..area });
        let runs = self.started.iter().filter(|one| one.ended.is_none()).count();
        let headline = match runs {
            0 => "Nothing is running".to_owned(),
            1 => "1 program is running".to_owned(),
            runs => format!("{runs} programs are running"),
        };
        let said = vec![
            Line::from(span("── ON THIS MACHINE", ground.fg(look.accent))),
            Line::from(span(headline, ground.fg(look.text).add_modifier(Modifier::BOLD))),
        ];
        frame
            .render_widget(Paragraph::new(said), Rect { x: area.x + 30, width: area.width.saturating_sub(30), ..area });
        // How it is shown, with the one that is chosen raised, as the page has it.
        let choice = |name: &str| {
            let chosen = self.theme.eq_ignore_ascii_case(name);
            let style = if chosen {
                ground.fg(look.text).bg(look.raised).add_modifier(Modifier::BOLD)
            } else {
                ground.fg(look.faint)
            };
            span(format!(" {name} "), style)
        };
        let shown = Line::from(vec![choice("Dark"), choice("Light"), choice("Auto")]).right_aligned();
        frame.render_widget(Paragraph::new(shown), Rect { x: area.x, y: area.y + 1, width: area.width - 2, height: 1 });
    }

    fn counts(&self, frame: &mut Frame, look: &Look, area: Rect) {
        let ground = Style::new().bg(look.strip);
        frame.render_widget(Block::new().style(ground), area);
        let runs = self.started.iter().filter(|one| one.ended.is_none()).count();
        let counted = [
            (runs, "running, started here"),
            (logic::others(&self.runtimes).len(), "started elsewhere"),
            (self.found.len(), "programs to start"),
        ];
        let third = area.width / 3;
        for (at, (count, of)) in counted.into_iter().enumerate() {
            let said = vec![
                span(format!("{count:02} "), ground.fg(look.text).add_modifier(Modifier::BOLD)),
                span(of, ground.fg(look.dim)),
            ];
            let place = Rect { x: area.x + third * at as u16, width: third, ..area };
            frame.render_widget(Paragraph::new(Line::from(said).centered()), place);
        }
    }

    /// The two it shows, with the one that is shown raised.
    fn tabs(&self, frame: &mut Frame, look: &Look, area: Rect) {
        let tab = |page: Page, name: &str| {
            let style = match self.page == page {
                true => look.of(look.text).bg(look.raised).add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
                false => look.of(look.dim),
            };
            span(format!(" {name} "), style)
        };
        let line = Line::from(vec![
            span(" ", look.of(look.dim)),
            tab(Page::Programs, "Programs"),
            tab(Page::Line, "Command line"),
        ]);
        frame.render_widget(Paragraph::new(line), Rect { height: 1, ..area });
    }

    /// The keys for what is selected, or what went wrong, said for a while.
    fn foot(&self, frame: &mut Frame, look: &Look, area: Rect) {
        if let Some((problem, _)) = &self.saying {
            let said = span(format!(" {problem} "), Style::new().fg(look.bg).bg(look.bad).add_modifier(Modifier::BOLD));
            return frame.render_widget(Paragraph::new(Line::from(said)), area);
        }
        let said = |does: &str| does.to_owned();
        let all: Vec<(&str, String)> = match (&self.typing, self.page, &self.cursor) {
            _ if self.dialog.is_some() || self.expanded.is_some() => Vec::new(),
            (_, Page::Line, _) => self.line_keys(),
            (Some(Typing::Told(_) | Typing::Again(_)), ..) => vec![
                ("Enter", said("Start")),
                ("Tab", said("takes an option")),
                ("↑↓", said("what it was told before")),
                ("Esc", said("leaves the box")),
            ],
            (Some(Typing::FindPrograms), ..) => {
                vec![("Enter", said("starts the program, when only one is found")), ("Esc", said("leaves the box"))]
            }
            (Some(_), ..) => vec![("Esc", said("leaves the box"))],
            (None, _, cursor) => {
                let mut all = match cursor {
                    Some(Cursor::Program(program)) => {
                        let runs = !logic::running(&self.started, program).is_empty();
                        let asked = self.boxes.contains(program);
                        vec![
                            ("Enter", said(if runs { "Start another" } else { "Start" })),
                            ("a", said(if asked { "no arguments" } else { "arguments" })),
                        ]
                    }
                    Some(Cursor::Started(id)) => self.one(*id).map_or(Vec::new(), |one| self.started_keys(&one)),
                    Some(Cursor::Other(_)) => vec![("s", said("Shut down"))],
                    None => Vec::new(),
                };
                all.extend([("/", said("find")), ("f", said("family"))]);
                if self.started.iter().any(|one| one.ended.is_some()) {
                    all.push(("C", said("Clear what has ended")));
                }
                all.extend([("Tab", said("Command line")), ("t", said("Dark Light Auto")), (",", said("Settings"))]);
                if self.started.iter().any(|one| one.ended.is_none()) {
                    all.push(("S", said("Stop all")));
                }
                all.push(("q", said("Quit")));
                all
            }
        };
        frame.render_widget(Paragraph::new(Line::from(keys(look, &all))), area);
    }

    /// The keys for one that was started, as its buttons are on the page.
    fn started_keys(&self, one: &Started) -> Vec<(&'static str, String)> {
        let said = |does: &str| does.to_owned();
        let mut all = match (&one.ended, one.stopping) {
            (None, false) => vec![("s", said("Stop"))],
            (None, true) => vec![("s", said("End it now"))],
            (Some(_), _) => {
                let unused = logic::clash(one).map(|taken| logic::free(&taken, &self.runtimes));
                let again = unused.map_or(said("Start again"), |unused| format!("Start as {unused}"));
                vec![("r", again), ("a", said("With arguments")), ("c", said("Clear"))]
            }
        };
        let printed = if self.open.contains(&one.id) { "hide what it printed" } else { "what it printed" };
        all.extend([("e", said("expand")), ("o", said(printed))]);
        all
    }

    /// The heading of a section, as the page has it: the words in the colour of their
    /// letters, what is over them, and at the right what finds among what is under them.
    fn heading(
        &self,
        look: &Look,
        words: &str,
        over: &str,
        colour: Color,
        finder: Option<(&super::Finder, bool)>,
        width: usize,
    ) -> Line<'static> {
        let left = vec![
            span(words, look.of(colour).add_modifier(Modifier::BOLD)),
            span(format!("  ── {over}"), look.of(look.accent)),
        ];
        let Some((finder, typing)) = finder else { return spread(left, Vec::new(), width, look.of(look.dim)) };
        let family = match finder.of.as_deref() {
            None => "every family",
            Some("") => "triq",
            Some(family) => family,
        };
        let find = match (typing, finder.search.is_empty()) {
            (true, _) => span(format!("{}█", finder.search), look.of(look.text).bg(look.raised)),
            (false, true) => span("/", look.of(look.faint)),
            (false, false) => span(finder.search.clone(), look.of(look.text)),
        };
        let right = vec![
            span(format!("family: {family}   "), look.of(look.dim)),
            span("find: ", look.of(look.dim)),
            find,
            span(" ", look.of(look.dim)),
        ];
        spread(left, right, width, look.of(look.dim))
    }

    /// Under a box for arguments: what the program says it takes, and the options it names
    /// that Tab would take.
    fn takes_lines(&self, look: &Look, program: &str, typed: &str, lines: &mut Vec<Line<'static>>) {
        let note = |words: &str| Line::from(span(format!("      {words}"), look.of(look.faint)));
        match self.takes.get(program) {
            None => lines.push(note("It is being asked what it takes.")),
            Some(None) => lines.push(note("This program does not say what it takes. It would if it answered --help.")),
            Some(Some(said)) => {
                lines.extend(said.lines().map(|line| Line::from(span(format!("      {line}"), look.of(look.dim)))));
                let offered = self.offered(program, typed);
                if !offered.is_empty() {
                    let options =
                        offered.iter().map(|option| span(format!(" {option} "), look.of(look.text).bg(look.raised)));
                    let options = options.flat_map(|option| [option, span(" ", look.of(look.dim))]);
                    lines.push(Line::from(
                        [span("      Tab  ", look.of(look.accent))].into_iter().chain(options).collect::<Vec<_>>(),
                    ));
                }
            }
        }
    }

    /// One that was started: its name, what it was started with, how it stands, and the last
    /// line it printed, or its last lines.
    fn card(&self, look: &Look, one: &Started, selected: bool, width: usize, lines: &mut Vec<Line<'static>>) {
        let ground = if selected { look.of(look.text).bg(look.raised) } else { look.of(look.text) };
        let bar = || span("▌ ", ground.fg(look.family(&one.program)));
        let line =
            |rest: Vec<Span<'static>>| spread([bar()].into_iter().chain(rest).collect(), Vec::new(), width, ground);
        let ended = one.ended.is_some();
        let name = ground.fg(if ended { look.dim } else { look.text }).add_modifier(Modifier::BOLD);
        let before = one.adopted.then(|| span("  from before", ground.fg(look.accent)));
        lines.push(line([span(one.program.clone(), name)].into_iter().chain(before).collect()));
        let told = match one.told.is_empty() {
            true => "started with no arguments".to_owned(),
            false => format!("started with {}", logic::line(&one.told)),
        };
        lines.push(line(vec![span(told, ground.fg(look.dim))]));
        let dot = match (one.failed, ended, one.stopping) {
            (true, ..) => look.stop,
            (_, true, _) => look.faint,
            (_, _, true) => look.warn,
            _ => look.good,
        };
        let lasted = format!("{} {}", if ended { "after" } else { "for" }, logic::age(one.seconds));
        let stands = format!("{} · {lasted} · process {}", logic::doing(one), one.pid);
        lines.push(line(vec![span("■ ", ground.fg(dot)), span(stands, ground.fg(look.ink))]));
        // What one that failed printed is shown without asking: it says why.
        if self.open.contains(&one.id) || one.failed {
            let from = one.printed.len().saturating_sub(PRINTED);
            let printed =
                one.printed[from..].iter().map(|printed| line(vec![span(format!("│ {printed}"), ground.fg(look.ink))]));
            lines.extend(printed);
            if one.printed.is_empty() {
                lines.push(line(vec![span("│ It has printed nothing.", ground.fg(look.faint))]));
            }
        } else {
            let last = one.printed.last().map_or("it has printed nothing", String::as_str);
            lines.push(line(vec![span(last.to_owned(), ground.fg(look.faint))]));
        }
        if self.typing == Some(Typing::Again(one.id)) {
            lines.push(Line::from(vec![
                span("    ▸ ", look.of(look.prompt)),
                span(format!("{}█", self.again), look.of(look.text).bg(look.raised)),
            ]));
            self.takes_lines(look, &one.program, &self.again, lines);
        }
        lines.push(Line::default());
    }

    /// A program that can be started, on its part of a line: its name, how many of it run,
    /// and what Enter does.
    fn item(&self, look: &Look, program: &str, width: usize) -> Vec<Span<'static>> {
        let selected = self.typing.is_none() && self.cursor == Some(Cursor::Program(program.to_owned()));
        let ground = if selected { look.of(look.text).bg(look.raised) } else { look.of(look.text) };
        let runs = logic::running(&self.started, program).len();
        let name = match logic::family(program) {
            "" => program,
            family => &program[family.len() + 1..],
        };
        let left = vec![
            span("▌ ", ground.fg(look.family(program))),
            span(name.to_owned(), ground.add_modifier(Modifier::BOLD)),
        ];
        let badge = (runs > 0).then(|| span(format!("{runs} running  "), ground.fg(look.good)));
        let go =
            span(if runs > 0 { "Start another " } else { "Start " }, ground.fg(look.good).add_modifier(Modifier::BOLD));
        spread(left, badge.into_iter().chain([go]).collect(), width, ground).spans
    }

    /// What is under a program's line: what the next of it is started with, or its box.
    fn under(&self, look: &Look, program: &str, lines: &mut Vec<Line<'static>>) {
        let name = program.strip_prefix(&format!("{}-", logic::family(program))).unwrap_or(program);
        if !self.boxes.contains(program) {
            let proposed = self.proposed(program);
            if !proposed.is_empty() {
                let next = vec![
                    span(format!("    {name}: the next is started with "), look.of(look.faint)),
                    span(format!(" {proposed} "), look.of(look.text).bg(look.raised)),
                ];
                lines.push(Line::from(next));
            }
            return;
        }
        let (typed, typing) = (self.typed(program), self.typing == Some(Typing::Told(program.to_owned())));
        let written = match (typing, typed.is_empty()) {
            (true, _) => span(format!("{typed}█"), look.of(look.text).bg(look.raised)),
            (false, true) => span("what would be typed after its name in a terminal", look.of(look.faint)),
            (false, false) => span(typed.clone(), look.of(look.text)),
        };
        lines.push(Line::from(vec![span(format!("    {name} ▸ "), look.of(look.prompt)), written]));
        let before = logic::earlier(&self.started, program);
        if !before.is_empty() {
            lines.push(Line::from(span(
                format!("      started with these before: {}", before.join("  ·  ")),
                look.of(look.faint),
            )));
        }
        self.takes_lines(look, program, &typed, lines);
    }

    /// What runs, and the programs to start. It is scrolled to keep what is selected in sight.
    fn programs_page(&self, frame: &mut Frame, look: &Look, area: Rect) {
        let width = area.width as usize;
        let mut lines: Vec<Line<'static>> = Vec::new();
        // Where what is selected is, among the lines.
        let mut at = (0, 0);
        let finding = |typing: Typing| self.typing == Some(typing);
        let running = (!self.started.is_empty()).then_some((&self.running, finding(Typing::FindRunning)));
        lines.push(self.heading(look, "RUNNING", "STARTED HERE", look.green[0], running, width));
        let note = |words: &str| Line::from(span(words.to_owned(), look.of(look.dim)));
        if self.started.is_empty() {
            lines.push(note("Nothing was started yet. Pick a program below, or type its name on the command line: it runs as it would from a terminal."));
        } else if self.shown().is_empty() {
            lines.push(note("Nothing that was started is like that."));
        }
        lines.push(Line::default());
        for one in self.shown() {
            let selected = self.cursor == Some(Cursor::Started(one.id));
            let from = lines.len();
            self.card(look, one, selected, width, &mut lines);
            if selected {
                at = (from, lines.len());
            }
        }
        let elsewhere = logic::others(&self.runtimes);
        if !elsewhere.is_empty() {
            lines.push(note("Started elsewhere, and running:"));
        }
        for home in &elsewhere {
            let selected = self.cursor == Some(Cursor::Other(home.runtime.clone()));
            let ground = if selected { look.of(look.text).bg(look.raised) } else { look.of(look.text) };
            let nodes = format!("  {} {}", home.nodes, if home.nodes == 1 { "node" } else { "nodes" });
            let left = vec![
                span("  ● ", ground.fg(look.faint)),
                span(home.runtime.clone(), ground.add_modifier(Modifier::BOLD)),
                span(nodes, ground.fg(look.dim)),
            ];
            if selected {
                at = (lines.len(), lines.len() + 1);
            }
            lines.push(spread(
                left,
                vec![span(format!("process {} ", home.pid), ground.fg(look.faint))],
                width,
                ground,
            ));
        }
        if !elsewhere.is_empty() {
            lines.push(Line::default());
        }
        let programs = Some((&self.programs, finding(Typing::FindPrograms)));
        lines.push(self.heading(look, "START A PROGRAM", "AS FROM A TERMINAL", look.yellow[0], programs, width));
        let listed = self.listed();
        if self.found.is_empty() {
            lines.push(note("No program of triq was found. They are looked for beside the triq tool, in the folders registered with triq register <folder>, and on the PATH."));
        } else if listed.is_empty() {
            lines.push(note("No program has that in its name."));
        }
        let columns = if self.wide.get() { 2 } else { 1 };
        let each = (width - (columns - 1) * 2) / columns;
        for family in listed {
            let colour = look.family(&family.programs[0]);
            let name = if family.family.is_empty() { "TRIQ".to_owned() } else { family.family.to_uppercase() };
            lines.push(Line::from(vec![
                span("■ ", look.of(colour)),
                span(name, look.of(colour).add_modifier(Modifier::BOLD)),
            ]));
            for row in family.programs.chunks(columns) {
                let from = lines.len();
                let cells = row.iter().map(|program| self.item(look, program, each));
                let gap = [span("  ", look.of(look.dim))];
                lines.push(Line::from(cells.flat_map(|cell| cell.into_iter().chain(gap.clone())).collect::<Vec<_>>()));
                row.iter().for_each(|program| self.under(look, program, &mut lines));
                if row.iter().any(|program| self.cursor == Some(Cursor::Program(program.clone()))) {
                    at = (from, lines.len());
                }
            }
            lines.push(Line::default());
        }
        // What is selected is kept in sight, with the heading over it where that is near.
        let (height, mut scroll) = (area.height as usize, self.scroll.get());
        if at.0 < scroll + 1 {
            scroll = at.0.saturating_sub(3);
        } else if at.1 > scroll + height {
            scroll = at.1 - height;
        }
        self.scroll.set(scroll.min(lines.len().saturating_sub(height)));
        frame.render_widget(Paragraph::new(lines).scroll((self.scroll.get() as u16, 0)), area);
    }

    /// A window in front of everything, in the middle: so wide and so high, or as much of
    /// that as there is room for.
    fn window(frame: &mut Frame, look: &Look, area: Rect, width: u16, height: u16) -> Rect {
        let (width, height) = (width.min(area.width - 4), height.min(area.height - 2));
        let window =
            Rect { x: area.x + (area.width - width) / 2, y: area.y + (area.height - height) / 2, width, height };
        frame.render_widget(Clear, window);
        let edge = Block::new().borders(Borders::ALL).border_style(look.of(look.faint)).style(look.of(look.text));
        frame.render_widget(edge, window);
        Rect { x: window.x + 2, y: window.y + 1, width: window.width - 4, height: window.height - 2 }
    }

    /// What a program printed, as large as the window: its name, how it stands, its last
    /// lines, and where all of it is.
    fn expanded_window(&self, frame: &mut Frame, look: &Look, area: Rect, expanded: &super::Expanded) {
        let Some(one) = self.one(expanded.id) else { return };
        let inside = Self::window(frame, look, area, area.width, area.height);
        let width = inside.width as usize;
        let over = spread(
            vec![span("── WHAT IT PRINTED", look.of(look.accent))],
            keys(look, &[("↑↓", "scroll".to_owned()), ("End", "its end".to_owned()), ("Esc", "Collapse".to_owned())]),
            width,
            look.of(look.dim),
        );
        let told = if one.told.is_empty() { "no arguments".to_owned() } else { logic::line(&one.told) };
        let lasted = format!("{} {}", if one.ended.is_some() { "after" } else { "for" }, logic::age(one.seconds));
        let stands = format!("{} · {lasted} · process {} · started with {told}", logic::doing(&one), one.pid);
        let head = vec![
            over,
            Line::from(span(one.program.to_uppercase(), look.of(look.green[0]).add_modifier(Modifier::BOLD))),
            Line::from(span(stands, look.of(look.ink))),
            Line::default(),
        ];
        frame.render_widget(Paragraph::new(head), Rect { height: 4, ..inside });
        // Its last lines, or those before them that it was scrolled back to.
        let room = inside.height.saturating_sub(6) as usize;
        let to = expanded.printed.len().saturating_sub(expanded.back).max(room.min(expanded.printed.len()));
        let text: Vec<Line> = expanded.printed[to.saturating_sub(room)..to]
            .iter()
            .map(|line| Line::from(span(line.clone(), look.of(look.ink))))
            .collect();
        let text = if expanded.printed.is_empty() {
            vec![Line::from(span("It has printed nothing.", look.of(look.faint)))]
        } else {
            text
        };
        frame.render_widget(Paragraph::new(text), Rect { y: inside.y + 4, height: room as u16, ..inside });
        let all = format!("Its last lines. All of it is in {}", one.log.unwrap_or_default());
        let foot = Rect { y: inside.y + inside.height - 1, height: 1, ..inside };
        frame.render_widget(Paragraph::new(Line::from(span(all, look.of(look.faint)))), foot);
    }

    /// A question, with its answers and the one that is chosen; or the settings.
    fn dialog_window(&self, frame: &mut Frame, look: &Look, area: Rect, dialog: &Dialog) {
        if let Dialog::Settings(selected) = dialog {
            return self.settings_window(frame, look, area, *selected);
        }
        let runs = self.started.iter().filter(|one| one.ended.is_none()).count();
        let (over, words, about) = match dialog {
            Dialog::Quit(_) if runs == 0 => {
                ("END TRIQ SERVE", "QUIT", "Nothing that was started here is running.".to_owned())
            }
            Dialog::Quit(_) => {
                let (are, they, it) = match runs {
                    1 => ("One program that was started here is".to_owned(), "It does", "it"),
                    runs => (format!("{runs} programs that were started here are"), "They do", "them"),
                };
                let about = format!(
                    "{are} running. {they} not depend on triq serve: stop {it} with it, or leave {it} running, and the next triq serve finds {it} again."
                );
                ("END TRIQ SERVE", "QUIT", about)
            }
            Dialog::Shut(runtime, _) => {
                ("A RUNTIME", "SHUT DOWN", format!("Shut down {runtime}? It was not started here."))
            }
            _ => ("STARTED HERE", "STOP ALL", format!("Stop the {runs} programs that were started here?")),
        };
        let chosen = match dialog {
            Dialog::Quit(chosen) | Dialog::Shut(_, chosen) | Dialog::StopAll(chosen) => *chosen,
            Dialog::Settings(_) => 0,
        };
        let inside = Self::window(frame, look, area, 76, 13);
        let answer = |(at, answer): (usize, String)| {
            let style = if at == chosen {
                Style::new().fg(look.bg).bg(look.accent).add_modifier(Modifier::BOLD)
            } else {
                look.of(look.text).bg(look.raised)
            };
            [span(format!(" {answer} "), style), span("  ", look.of(look.dim))]
        };
        let lines = vec![
            Line::from(span(format!("── {over}"), look.of(look.accent))),
            Line::from(span(words, look.of(look.pink[0]).add_modifier(Modifier::BOLD))),
            Line::default(),
            Line::from(span(about, look.of(look.dim))),
            Line::default(),
            Line::from(self.answers(dialog).into_iter().enumerate().flat_map(answer).collect::<Vec<_>>()),
            Line::default(),
            Line::from(keys(
                look,
                &[("←→", "choose".to_owned()), ("Enter", "do it".to_owned()), ("Esc", "Stay".to_owned())],
            )),
        ];
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inside);
    }

    /// The settings: where programs are looked for, and where what was started is kept.
    fn settings_window(&self, frame: &mut Frame, look: &Look, area: Rect, selected: usize) {
        let inside = Self::window(frame, look, area, 96, 26);
        let width = inside.width as usize;
        let title = |words: &str| Line::from(span(words.to_owned(), look.of(look.accent).add_modifier(Modifier::BOLD)));
        let note = |words: String| Line::from(span(words, look.of(look.dim)));
        let field = |typing: Typing, key: &'static str, does: &str| {
            let written = match self.typing == Some(typing) {
                true => span(format!(" {}█", self.field), look.of(look.text).bg(look.raised)),
                false => span("", look.of(look.dim)),
            };
            Line::from(keys(look, &[(key, does.to_owned())]).into_iter().chain([written]).collect::<Vec<_>>())
        };
        let mut lines = vec![
            spread(vec![span("── ON THIS MACHINE", look.of(look.accent))], keys(look, &[("Esc", "Close".to_owned())]), width, look.of(look.dim)),
            Line::from(span("SETTINGS", look.of(look.pink[0]).add_modifier(Modifier::BOLD))),
            Line::default(),
            title("WHERE PROGRAMS ARE LOOKED FOR"),
            note("Beside the triq tool, on the PATH, and in the folders registered here. A folder to register is one that holds programs called triq-…, such as the target/release of a project.".to_owned()),
        ];
        for (at, folder) in self.folders.folders.iter().enumerate() {
            let chosen = at == selected && self.typing.is_none();
            let ground = if chosen { look.of(look.text).bg(look.raised) } else { look.of(look.text) };
            let unregister = if chosen { keys(look, &[("u", "Unregister".to_owned())]) } else { Vec::new() };
            lines.push(spread(vec![span(format!("  ▌ {folder}"), ground)], unregister, width, ground));
        }
        if self.folders.folders.is_empty() {
            lines.push(Line::from(span("  No folder is registered.", look.of(look.faint))));
        }
        lines.push(field(Typing::Folder, "r", "Register a folder, such as ~/robot/target/release"));
        if !self.folders.file.is_empty() {
            lines.push(Line::from(span(format!("They are listed in {}.", self.folders.file), look.of(look.faint))));
        }
        lines.extend([
            Line::default(),
            title("WHERE WHAT WAS STARTED IS KEPT"),
            note("Of each program that is started there is a small file that says what it is, and beside it the file the program prints into. A program that is left running is found again by them.".to_owned()),
            Line::from(span(format!("  ▌ {}", self.kept), look.of(look.text))),
            field(Typing::Records, "k", "Keep them here: a folder, by its whole path"),
            Line::default(),
            Line::from(span(self.noted.clone(), look.of(look.warn))),
        ]);
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inside);
    }
}
