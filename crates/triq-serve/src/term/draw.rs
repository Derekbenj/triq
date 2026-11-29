//! How the terminal is drawn, in the page's words and colours, and as near to how the page
//! looks as letters come: the top, with triq's name over a faint graph, what runs, and the
//! page's buttons; the counts; the two it shows; what runs and the programs, as cards; what
//! is asked or shown in front of them; and the foot. A button is drawn as it is on the page,
//! and the foot says the key that presses it for what is selected.
use super::look::{GO, Look, STOP, VEIL, mixed};
use super::squares::{self, Squares};
use super::{Cursor, Dialog, Finder, PRINTED, Page, Term, Typing};
use crate::logic::{self, Started};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph, Wrap};

/// A window narrower or lower than this has no room for it.
const SMALLEST: (u16, u16) = (64, 18);
/// From this many letters across, the programs of a family are two to a line.
const WIDE: u16 = 100;
/// From this many lines down the headings are in squares, as the name is.
const TALL: u16 = 32;
/// How many lines the top has: triq's name is as high. Of the finer squares the name is the
/// page's own letters, with what is behind them, and takes two lines more.
const TOP: (u16, u16) = (4, 6);
/// From this many letters across, the page's buttons are at the top, each with its key before
/// its word. In a narrower window the foot says those keys.
const BUTTONS: u16 = 110;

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

/// A button of the page: its word on its colour, in the colour of the words on it.
pub(super) fn button(word: &str, (ground, ink): (Color, Color)) -> Span<'static> {
    span(format!(" {word} "), Style::new().fg(ink).bg(ground).add_modifier(Modifier::BOLD))
}

/// As much of a line as there is room for, with … where there was more.
pub(super) fn cut(text: &str, most: usize) -> String {
    match text.chars().count() <= most {
        true => text.to_owned(),
        false => text.chars().take(most.saturating_sub(1)).chain(['…']).collect(),
    }
}

/// Words folded onto as many lines as they need, none wider than that.
fn folded(words: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in words.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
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

/// A button that neither starts nor stops anything, on a ground of that colour.
pub(super) fn plain(look: &Look, word: &str, on: Color) -> Span<'static> {
    button(word, (look.out_of(on), look.text))
}

/// Something to press that is words alone, as the page's links are, on a ground of that colour.
fn link(look: &Look, words: &str, on: Color) -> Span<'static> {
    span(words.to_owned(), look.of(look.accent).bg(on).add_modifier(Modifier::UNDERLINED))
}

/// What finds among what is under a heading: the family that is shown, and the box for what is
/// typed to find by, which says what it is for while it is empty.
fn finder(look: &Look, finder: &Finder, typing: bool, of: &str) -> Vec<Span<'static>> {
    let family = match finder.of.as_deref() {
        None => "every family",
        Some("") => "triq",
        Some(family) => family,
    };
    let field = look.of(look.text).bg(look.out_of(look.bg));
    let find = match (typing, finder.search.is_empty()) {
        (true, _) => span(format!(" {:<16} ", format!("{}█", finder.search)), field.bg(look.lifted)),
        (false, true) => span(format!(" {of:<16} "), field.fg(look.faint)),
        (false, false) => span(format!(" {:<16} ", finder.search), field),
    };
    vec![span(format!(" {family} ▾ "), field), span("  ", Style::new()), find]
}

impl Term {
    pub fn draw(&self, frame: &mut Frame) {
        let (look, area) = (self.look(), frame.area());
        frame.render_widget(Block::new().style(look.of(look.text).bg(look.bg)), area);
        if area.width < SMALLEST.0 || area.height < SMALLEST.1 {
            let small = "This window is too small for triq serve: make it larger.";
            return frame.render_widget(Paragraph::new(small).wrap(Wrap { trim: true }), area);
        }
        self.wide.set(area.width >= WIDE);
        self.tall.set(area.height >= TALL);
        let part = |y: u16, height: u16| Rect { x: area.x, y: area.y + y, width: area.width, height };
        let top = if self.fine { TOP.1 } else { TOP.0 };
        self.top(frame, &look, part(0, top));
        self.counts(frame, &look, part(top, 1));
        let tabs = top + 1;
        self.tabs(frame, &look, part(tabs, 2));
        let foot = self.foot(&look, area.width);
        let under = foot.len() as u16;
        let height = area.height.saturating_sub(tabs + 2 + under);
        let body = Rect { x: area.x + 1, y: area.y + tabs + 2, width: area.width - 2, height };
        match self.page {
            Page::Programs => self.programs_page(frame, &look, body),
            Page::Line => self.line_page(frame, &look, body),
        }
        let strip = Style::new().bg(look.strip);
        frame.render_widget(Paragraph::new(foot).style(strip), part(area.height - under, under));
        if let Some(expanded) = &self.expanded {
            self.expanded_window(frame, &look, area, expanded);
        }
        if let Some(dialog) = &self.dialog {
            self.dialog_window(frame, &look, area, dialog);
        }
    }

    /// triq's name over the graph, what runs in a sentence, and the page's buttons.
    fn top(&self, frame: &mut Frame, look: &Look, area: Rect) {
        let ground = Style::new().bg(look.top);
        frame.render_widget(Block::new().style(ground), area);
        // The graph is drawn of the larger squares, for a top of four lines.
        let mut squares = Squares::new(area.width as usize, TOP.0 as usize * 2);
        squares::graph(&mut squares, look);
        let name = match self.fine {
            true => {
                // The same graph, in the middle of a top that is higher, with the name over it.
                let mut finer = Squares::fine(area.width as usize * 2, area.height as usize * 4);
                finer.doubled(&squares, (0, usize::from(area.height.saturating_sub(TOP.0)) * 2));
                squares::fine_name(&mut finer, look, (4, 2));
                squares = finer;
                squares::FINE_NAME.0.div_ceil(2)
            }
            false => {
                squares::name(&mut squares, look, (2, 1));
                squares::NAME.0
            }
        };
        frame.render_widget(Paragraph::new(squares.lines()), area);
        // What is put over the graph has the ground under it to itself.
        let mut put = |spans: Vec<Span<'static>>, x: u16, y: u16| {
            let width = (spans.iter().map(Span::width).sum::<usize>() as u16).min(area.right().saturating_sub(x));
            frame.render_widget(Paragraph::new(Line::from(spans)).style(ground), Rect { x, y, width, height: 1 });
        };
        let runs = self.started.iter().filter(|one| one.ended.is_none()).count();
        let headline = match runs {
            0 => "Nothing is running".to_owned(),
            1 => "1 program is running".to_owned(),
            runs => format!("{runs} programs are running"),
        };
        let beside = area.x + name as u16 + 5;
        // The two lines beside the name are in the middle of the top.
        let first = area.y + (area.height - 2) / 2;
        let over = "── ON THIS MACHINE";
        let headline = span(headline, look.of(look.text).add_modifier(Modifier::BOLD));
        let said = beside + headline.width() as u16;
        put(vec![span(over, look.of(look.accent))], beside, first);
        put(vec![headline], beside, first + 1);
        // How it is shown, with the one that is chosen raised over a line of the accent; and
        // in a wide window the page's other buttons after it. Each has its key before its
        // word while the key presses it: not while what is typed is typed into something.
        let choice = |name: &str| {
            let chosen = self.theme.eq_ignore_ascii_case(name);
            let style = match chosen {
                true => look.of(look.text).bg(look.lifted).add_modifier(Modifier::BOLD),
                false => look.of(look.dim).bg(look.surface),
            };
            (span(format!(" {name} "), style), chosen)
        };
        let in_front = self.dialog.is_some() || self.expanded.is_some();
        let pressed = self.page == Page::Programs && self.typing.is_none() && !in_front;
        let key = |key: &str| {
            span(format!(" {} ", if pressed { key } else { " " }), look.of(look.accent).add_modifier(Modifier::BOLD))
        };
        let keyed = |by: &str, word: &str| {
            let on = Style::new().bg(look.out_of(look.top)).add_modifier(Modifier::BOLD);
            [key(by).patch_style(on), span(format!("{word} "), on.fg(look.text)), span(" ", Style::new())]
        };
        let wide = area.width >= BUTTONS;
        let mut shown: Vec<Span<'static>> = wide.then(|| key("t")).into_iter().collect();
        let mut under: Vec<Span<'static>> =
            shown.iter().map(|before| span(" ".repeat(before.width()), Style::new())).collect();
        for (choice, chosen) in ["Dark", "Light", "Auto"].map(choice) {
            under.push(span(if chosen { "▔" } else { " " }.repeat(choice.width()), look.of(look.accent)));
            shown.push(choice);
        }
        shown.push(span(" ", Style::new()));
        if wide {
            shown.extend(keyed(",", "Settings"));
            shown.extend(keyed("S", "Stop all").into_iter().filter(|_| runs > 0));
            shown.extend(keyed("q", "Quit"));
        }
        let all = shown.iter().map(Span::width).sum::<usize>() as u16;
        let from = area.right().saturating_sub(all + 1);
        if from >= beside + over.chars().count() as u16 + 3 {
            put(shown, from, first);
        }
        // The line under the one that is chosen, where the sentence does not reach that far.
        if from >= said + 2 {
            put(under, from, first + 1);
        }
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
                span(format!("{count:02} "), look.of(look.text).add_modifier(Modifier::BOLD)),
                span(of, look.of(look.dim)),
            ];
            let place = Rect { x: area.x + third * at as u16, width: third, ..area };
            frame.render_widget(Paragraph::new(Line::from(said).centered()), Rect { width: third - 1, ..place });
            // A line between one and the next, as on the page, where they are not too near.
            if at > 0 && third >= 28 {
                frame.render_widget(Paragraph::new(span("│", look.of(look.line))), Rect { width: 1, ..place });
            }
        }
    }

    /// The two it shows, with the one that is shown raised over a line of the accent.
    fn tabs(&self, frame: &mut Frame, look: &Look, area: Rect) {
        let tab = |page: Page, name: &str| {
            let shown = self.page == page;
            let style = match shown {
                true => look.of(look.text).bg(look.lifted).add_modifier(Modifier::BOLD),
                false => look.of(look.dim).bg(look.surface),
            };
            (span(format!(" {name} "), style), shown)
        };
        let tabs = [tab(Page::Programs, "Programs"), tab(Page::Line, "Command line")];
        let under = tabs
            .iter()
            .map(|(tab, shown)| span(if *shown { "▔" } else { " " }.repeat(tab.width()), look.of(look.accent)));
        let under = Line::from(under.collect::<Vec<_>>());
        let tabs = Line::from(tabs.iter().map(|(tab, _)| tab.clone()).collect::<Vec<_>>());
        frame.render_widget(Paragraph::new(vec![tabs, under]), Rect { x: area.x + 1, width: area.width - 1, ..area });
    }

    /// The keys for what is selected, on as many lines as they need in a window that wide; or
    /// what went wrong, said for a while.
    fn foot(&self, look: &Look, width: u16) -> Vec<Line<'static>> {
        if let Some((problem, _)) = &self.saying {
            let said = span(format!(" {problem} "), Style::new().fg(look.bg).bg(look.bad).add_modifier(Modifier::BOLD));
            return vec![Line::from(said)];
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
                all.push(("Tab", said("Command line")));
                // The keys of the page's buttons, where the window is too narrow for the buttons.
                if width < BUTTONS {
                    all.extend([("t", said("Dark Light Auto")), (",", said("Settings"))]);
                    if self.started.iter().any(|one| one.ended.is_none()) {
                        all.push(("S", said("Stop all")));
                    }
                    all.push(("q", said("Quit")));
                }
                all
            }
        };
        // A key stays on the line of what it does.
        let mut lines = vec![Line::default()];
        for key in keys(look, &all).chunks(2) {
            let wide: usize = key.iter().map(Span::width).sum();
            if lines.last().is_some_and(|line| line.width() > 0 && line.width() + wide > width as usize) {
                lines.push(Line::default());
            }
            lines.last_mut().expect("there is one at least").spans.extend(key.iter().cloned());
        }
        lines
    }

    /// What starts one that has ended again, in the page's words: as it was, or, if its name
    /// was taken, under one that is free.
    fn again(&self, one: &Started) -> String {
        let unused = logic::clash(one).map(|taken| logic::free(&taken, &self.runtimes));
        unused.map_or("Start again".to_owned(), |unused| format!("Start as {unused}"))
    }

    /// The keys for one that was started, as its buttons are on the page.
    fn started_keys(&self, one: &Started) -> Vec<(&'static str, String)> {
        let said = |does: &str| does.to_owned();
        let mut all = match (&one.ended, one.stopping) {
            (None, false) => vec![("s", said("Stop"))],
            (None, true) => vec![("s", said("End it now"))],
            (Some(_), _) => vec![("r", self.again(one)), ("a", said("With arguments")), ("c", said("Clear"))],
        };
        let printed = if self.open.contains(&one.id) { "hide what it printed" } else { "what it printed" };
        all.extend([("e", said("expand")), ("o", said(printed))]);
        all
    }

    /// The heading of a section, as the page has it: over it a line that says what it is of,
    /// and its words in squares of their colour: in the page's own letters, of the finer
    /// squares, or in letters of the larger ones with their sides behind them. Where the
    /// window is not tall enough for that, or not wide enough, the words are in letters of the
    /// terminal, with what they are of after them. At its right is what goes with it: what
    /// finds among what is under it, or its buttons.
    pub(super) fn heading(
        &self,
        look: &Look,
        (over, words): (&str, &str),
        colours: [Color; 3],
        right: Vec<Span<'static>>,
        width: usize,
    ) -> Vec<Line<'static>> {
        let over = span(format!("── {over}"), look.of(look.accent));
        let beside: usize = right.iter().map(Span::width).sum();
        let [letters, sides] = look.heading(colours);
        let squares = match self.fine {
            true => squares::fine_letters(words, letters),
            false => squares::letters(words, [letters, sides]),
        };
        let squares = squares.filter(|squares| self.tall.get() && squares.letters_wide() + beside + 2 <= width);
        let Some(squares) = squares else {
            // What they are of is left out, where there is not room for it.
            let words = span(format!("{}  ", words.to_uppercase()), look.of(letters).add_modifier(Modifier::BOLD));
            let over = Some(over).filter(|over| words.width() + over.width() + beside + 2 <= width);
            return vec![spread([words].into_iter().chain(over).collect(), right, width, Style::new())];
        };
        // What goes with it is beside the foot of its words.
        let mut lines = squares.lines();
        let foot = lines.pop().map_or(Vec::new(), |foot| foot.spans);
        [Line::from(over)].into_iter().chain(lines).chain([spread(foot, right, width, Style::new())]).collect()
    }

    /// Under a box for arguments: what the program says it takes, and the options it names
    /// that Tab would take.
    fn takes_lines(&self, look: &Look, program: &str, typed: &str, lines: &mut Vec<Line<'static>>) {
        let note = |words: &str| Line::from(span(format!("      {words}"), look.of(look.faint)));
        match self.takes.get(program) {
            None => lines.push(note("It is being asked what it takes.")),
            Some(None) => lines.push(note("This program does not say what it takes. It would if it answered --help.")),
            Some(Some(said)) => {
                // In its own words, sunk in as what a program prints is.
                let wide = said.lines().map(|line| line.chars().count()).max().unwrap_or(0);
                let sunk = look.of(look.dim).bg(look.well);
                let line =
                    |line: &str| Line::from(vec![span("      ", Style::new()), span(format!(" {line:<wide$} "), sunk)]);
                lines.extend(said.lines().map(line));
                let offered = self.offered(program, typed);
                if !offered.is_empty() {
                    let options = offered.iter().map(|option| plain(look, option, look.bg));
                    let options = options.flat_map(|option| [option, span(" ", Style::new())]);
                    lines.push(Line::from(
                        [span("      Tab  ", look.of(look.accent))].into_iter().chain(options).collect::<Vec<_>>(),
                    ));
                }
            }
        }
    }

    /// One that was started, as its card: its name and its buttons, what it was started with,
    /// how it stands, and the last line it printed with, when they are asked for, its last lines.
    fn card(&self, look: &Look, one: &Started, selected: bool, width: usize, lines: &mut Vec<Line<'static>>) {
        let on = if selected { look.lifted } else { look.surface };
        let ground = look.of(look.text).bg(on);
        let gap = || span(" ", ground);
        // Each of its lines has its family's colour at its edge.
        let line = |left: Vec<Span<'static>>, right: Vec<Span<'static>>| {
            let edge = span("▌ ", ground.fg(look.family(&one.program)));
            spread([edge].into_iter().chain(left).collect(), right.into_iter().chain([gap()]).collect(), width, ground)
        };
        let ended = one.ended.is_some();
        let name =
            span(one.program.clone(), ground.fg(if ended { look.dim } else { look.text }).add_modifier(Modifier::BOLD));
        let before = one.adopted.then(|| [gap(), span(" from before ", look.of(look.accent).bg(look.out_of(on)))]);
        let buttons = match (ended, one.stopping) {
            (false, false) => vec![button("Stop", STOP)],
            (false, true) => vec![button("End it now", STOP)],
            (true, _) => vec![
                button(&self.again(one), GO),
                gap(),
                plain(look, "With arguments", on),
                gap(),
                plain(look, "Clear", on),
            ],
        };
        lines.push(line([name].into_iter().chain(before.into_iter().flatten()).collect(), buttons));
        let told = match one.told.is_empty() {
            true => vec![span("started with no arguments", ground.fg(look.dim))],
            false => vec![
                span("started with ", ground.fg(look.dim)),
                span(format!(" {} ", logic::line(&one.told)), look.of(look.text).bg(look.out_of(on))),
            ],
        };
        lines.push(line(told, Vec::new()));
        let dot = match (one.failed, ended, one.stopping) {
            (true, ..) => STOP.0,
            (_, true, _) => look.faint,
            (_, _, true) => look.warn,
            _ => look.good,
        };
        let lasted = format!("{} {}", if ended { "after" } else { "for" }, logic::age(one.seconds));
        let stands = format!("{} · {lasted} · process {}", logic::doing(one), one.pid);
        lines.push(line(vec![span("■ ", ground.fg(dot)), span(stands, ground.fg(look.ink))], Vec::new()));
        // What one that failed printed is shown without asking: it says why.
        let open = self.open.contains(&one.id);
        let printed = if open { "hide what it printed" } else { "what it printed" };
        let links = vec![link(look, "expand", on), gap(), gap(), link(look, printed, on)];
        let room = width.saturating_sub(links.iter().map(Span::width).sum::<usize>() + 6);
        let last = one.printed.last().map_or("it has printed nothing", String::as_str);
        lines.push(line(vec![span(cut(last, room), ground.fg(look.faint))], links));
        if open || one.failed {
            let (room, sunk) = (width.saturating_sub(5), look.of(look.ink).bg(look.well));
            let from = one.printed.len().saturating_sub(PRINTED);
            let printed =
                one.printed[from..].iter().map(|printed| span(format!(" {:<room$} ", cut(printed, room)), sunk));
            lines.extend(printed.map(|printed| line(vec![printed], Vec::new())));
            if one.printed.is_empty() {
                lines.push(line(
                    vec![span(format!(" {:<room$} ", "It has printed nothing."), sunk.fg(look.faint))],
                    Vec::new(),
                ));
            }
        }
        if self.typing == Some(Typing::Again(one.id)) {
            lines.push(Line::from(vec![
                span("    ▸ ", look.of(look.prompt)),
                span(format!("{}█", self.again), look.of(look.text).bg(look.lifted)),
            ]));
            self.takes_lines(look, &one.program, &self.again, lines);
        }
        lines.push(Line::default());
    }

    /// A program that can be started, as its card: one line with its family's colour at its
    /// edge, its name, how many of it run, and what starts it.
    fn item(&self, look: &Look, program: &str, width: usize) -> Vec<Span<'static>> {
        let selected = self.typing.is_none() && self.cursor == Some(Cursor::Program(program.to_owned()));
        let on = if selected { look.lifted } else { look.surface };
        let ground = look.of(look.text).bg(on);
        let runs = logic::running(&self.started, program).len();
        let name = match logic::family(program) {
            "" => program,
            family => &program[family.len() + 1..],
        };
        let left = vec![
            span("▌ ", ground.fg(look.family(program))),
            span(name.to_owned(), ground.add_modifier(Modifier::BOLD)),
        ];
        let badge = (runs > 0)
            .then(|| [span(format!(" {runs} running "), look.of(look.good).bg(look.good_well)), span("  ", ground)]);
        let arguments = link(look, if self.boxes.contains(program) { "no arguments" } else { "arguments" }, on);
        let go = button(if runs > 0 { "Start another" } else { "Start" }, GO);
        let right = badge.into_iter().flatten().chain([arguments, span("  ", ground), go, span(" ", ground)]);
        spread(left, right.collect(), width, ground).spans
    }

    /// What is under a program's line: what the next of it is started with, or its box.
    fn under(&self, look: &Look, program: &str, lines: &mut Vec<Line<'static>>) {
        let name = program.strip_prefix(&format!("{}-", logic::family(program))).unwrap_or(program);
        if !self.boxes.contains(program) {
            let proposed = self.proposed(program);
            if !proposed.is_empty() {
                let next = vec![
                    span(format!("    {name}: the next is started with "), look.of(look.faint)),
                    span(format!(" {proposed} "), look.of(look.text).bg(look.out_of(look.bg))),
                ];
                lines.push(Line::from(next));
            }
            return;
        }
        let (typed, typing) = (self.typed(program), self.typing == Some(Typing::Told(program.to_owned())));
        let field = look.of(look.text).bg(look.out_of(look.bg));
        let written = match (typing, typed.is_empty()) {
            (true, _) => span(format!(" {typed}█ "), field.bg(look.lifted)),
            (false, true) => span(" what would be typed after its name in a terminal ", field.fg(look.faint)),
            (false, false) => span(format!(" {typed} "), field),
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
        let running = match self.started.is_empty() {
            true => Vec::new(),
            false => finder(look, &self.running, finding(Typing::FindRunning), "find what runs"),
        };
        lines.extend(self.heading(look, ("STARTED HERE", "RUNNING"), look.green, running, width));
        lines.push(Line::default());
        let note = |words: &str| folded(words, width).into_iter().map(|line| Line::from(span(line, look.of(look.dim))));
        if self.started.is_empty() {
            lines.extend(note("Nothing was started yet. Pick a program below, or type its name on the command line: it runs as it would from a terminal."));
            lines.push(Line::default());
        } else if self.shown().is_empty() {
            lines.extend(note("Nothing that was started is like that."));
            lines.push(Line::default());
        }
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
            lines.extend(note("Started elsewhere, and running:"));
        }
        for home in &elsewhere {
            let selected = self.cursor == Some(Cursor::Other(home.runtime.clone()));
            let ground = look.of(look.text).bg(if selected { look.lifted } else { look.surface });
            let nodes = format!("  {} {}", home.nodes, if home.nodes == 1 { "node" } else { "nodes" });
            let left = vec![
                span("▌ ", ground.fg(look.faint)),
                span(home.runtime.clone(), ground.add_modifier(Modifier::BOLD)),
                span(nodes, ground.fg(look.dim)),
            ];
            let right = vec![
                span(format!("process {}  ", home.pid), ground.fg(look.faint)),
                button("Shut down", (look.bad_well, look.bad)),
                span(" ", ground),
            ];
            if selected {
                at = (lines.len(), lines.len() + 1);
            }
            lines.push(spread(left, right, width, ground));
        }
        if !elsewhere.is_empty() {
            lines.push(Line::default());
        }
        let programs = finder(look, &self.programs, finding(Typing::FindPrograms), "find a program");
        lines.extend(self.heading(look, ("AS FROM A TERMINAL", "START A PROGRAM"), look.yellow, programs, width));
        lines.push(Line::default());
        let listed = self.listed();
        if self.found.is_empty() {
            lines.extend(note("No program of triq was found. They are looked for beside the triq tool, in the folders registered with triq register <folder>, and on the PATH."));
        } else if listed.is_empty() {
            lines.extend(note("No program has that in its name."));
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
                let gap = [span("  ", Style::new())];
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
            scroll = at.0.saturating_sub(if self.tall.get() { 6 } else { 3 });
        } else if at.1 > scroll + height {
            scroll = at.1 - height;
        }
        self.scroll.set(scroll.min(lines.len().saturating_sub(height)));
        frame.render_widget(Paragraph::new(lines).scroll((self.scroll.get() as u16, 0)), area);
    }

    /// A window in front of everything, in the middle: so wide and so high, or as much of
    /// that as there is room for. What is behind it is dimmed, as the page is.
    fn window(frame: &mut Frame, look: &Look, area: Rect, width: u16, height: u16) -> Rect {
        let veiled = |colour: Color| mixed(VEIL.0, colour, VEIL.1);
        for position in area.positions() {
            let cell = &mut frame.buffer_mut()[position];
            (cell.fg, cell.bg) = (veiled(cell.fg), veiled(cell.bg));
        }
        let (width, height) = (width.min(area.width - 4), height.min(area.height - 2));
        let window =
            Rect { x: area.x + (area.width - width) / 2, y: area.y + (area.height - height) / 2, width, height };
        frame.render_widget(Clear, window);
        let edge = Block::bordered().border_type(BorderType::Rounded).border_style(look.of(look.edge));
        frame.render_widget(edge.style(look.of(look.text).bg(look.surface)), window);
        Rect { x: window.x + 3, y: window.y + 1, width: window.width - 6, height: window.height - 2 }
    }

    /// A window in front that is as high as what it says, which is given for how wide the
    /// window is inside.
    fn says(frame: &mut Frame, look: &Look, area: Rect, width: u16, says: impl FnOnce(usize) -> Vec<Line<'static>>) {
        let lines = says(width.min(area.width - 4) as usize - 6);
        let inside = Self::window(frame, look, area, width, lines.len() as u16 + 2);
        frame.render_widget(Paragraph::new(lines), inside);
    }

    /// What a program printed, as large as the window: its name, how it stands, its last
    /// lines, and where all of it is.
    fn expanded_window(&self, frame: &mut Frame, look: &Look, area: Rect, expanded: &super::Expanded) {
        let Some(one) = self.one(expanded.id) else { return };
        let inside = Self::window(frame, look, area, area.width, area.height);
        let width = inside.width as usize;
        let scrolls = keys(look, &[("↑↓", "scroll".to_owned()), ("End", "its end".to_owned()), ("Esc", String::new())]);
        let right = scrolls.into_iter().chain([plain(look, "Collapse", look.surface)]).collect();
        let mut head = self.heading(look, ("WHAT IT PRINTED", &one.program), look.green, right, width);
        let told = if one.told.is_empty() { "no arguments".to_owned() } else { logic::line(&one.told) };
        let lasted = format!("{} {}", if one.ended.is_some() { "after" } else { "for" }, logic::age(one.seconds));
        let stands = format!("{} · {lasted} · process {} · started with {told}", logic::doing(&one), one.pid);
        let dot = match (one.failed, one.ended.is_some(), one.stopping) {
            (true, ..) => STOP.0,
            (_, true, _) => look.faint,
            (_, _, true) => look.warn,
            _ => look.good,
        };
        head.extend([Line::default(), Line::from(vec![span("■ ", look.of(dot)), span(stands, look.of(look.ink))])]);
        let over = head.len() as u16 + 1;
        frame.render_widget(Paragraph::new(head), Rect { height: over.min(inside.height), ..inside });
        // Its last lines, or those before them that it was scrolled back to, sunk in.
        let sunk = Rect { y: inside.y + over, height: inside.height.saturating_sub(over + 2), ..inside };
        frame.render_widget(Block::new().style(Style::new().bg(look.well)), sunk);
        let room = sunk.height as usize;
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
        frame.render_widget(Paragraph::new(text), Rect { x: sunk.x + 1, width: sunk.width - 2, ..sunk });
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
        // The answer that stops something is pink, as what stops is; the one that is chosen
        // is the one in full colour.
        let stops = !matches!(dialog, Dialog::Quit(_)) || runs > 0;
        let answer = |(at, answer): (usize, String)| {
            let colours = match (at == chosen, at == 0 && stops) {
                (true, true) => STOP,
                (true, false) => (look.accent, look.bg),
                (false, true) => (look.out_of(look.surface), STOP.0),
                (false, false) => (look.out_of(look.surface), look.dim),
            };
            [button(&answer, colours), span("  ", Style::new())]
        };
        Self::says(frame, look, area, 78, |width| {
            let mut lines = self.heading(look, (over, words), look.pink, Vec::new(), width);
            lines.push(Line::default());
            lines.extend(folded(&about, width).into_iter().map(|line| Line::from(span(line, look.of(look.dim)))));
            lines.extend([
                Line::default(),
                Line::from(self.answers(dialog).into_iter().enumerate().flat_map(answer).collect::<Vec<_>>()),
                Line::default(),
                Line::from(keys(
                    look,
                    &[("←→", "choose".to_owned()), ("Enter", "do it".to_owned()), ("Esc", "Stay".to_owned())],
                )),
            ]);
            lines
        });
    }

    /// The settings: where programs are looked for, where what was started is kept, and which
    /// squares the name and the headings are drawn of.
    fn settings_window(&self, frame: &mut Frame, look: &Look, area: Rect, selected: usize) {
        let title = |words: &str| Line::from(span(words.to_owned(), look.of(look.accent).add_modifier(Modifier::BOLD)));
        let set_apart = look.of(look.text).bg(look.out_of(look.surface));
        let field = |typing: Typing, key: &'static str, does: &str| {
            let written = match self.typing == Some(typing) {
                true => span(format!(" {}█ ", self.field), look.of(look.text).bg(look.lifted)),
                false => span("", Style::new()),
            };
            Line::from(keys(look, &[(key, does.to_owned())]).into_iter().chain([written]).collect::<Vec<_>>())
        };
        Self::says(frame, look, area, 96, |width| {
            let note = |words: &str, colour: Color| {
                folded(words, width).into_iter().map(move |line| Line::from(span(line, look.of(colour))))
            };
            let close = keys(look, &[("Esc", String::new())]).into_iter().chain([plain(look, "Close", look.surface)]);
            let mut lines = self.heading(look, ("ON THIS MACHINE", "SETTINGS"), look.pink, close.collect(), width);
            lines.extend([Line::default(), title("WHERE PROGRAMS ARE LOOKED FOR")]);
            lines.extend(note("Beside the triq tool, on the PATH, and in the folders registered here. A folder to register is one that holds programs called triq-…, such as the target/release of a project.", look.dim));
            for (at, folder) in self.folders.folders.iter().enumerate() {
                let chosen = at == selected && self.typing.is_none();
                let ground = if chosen { look.of(look.text).bg(look.lifted) } else { set_apart };
                let unregister = if chosen { keys(look, &[("u", "Unregister".to_owned())]) } else { Vec::new() };
                lines.push(spread(vec![span(format!(" {folder} "), ground)], unregister, width, Style::new()));
            }
            if self.folders.folders.is_empty() {
                lines.push(Line::from(span("No folder is registered.", look.of(look.faint))));
            }
            lines.push(field(Typing::Folder, "r", "Register a folder, such as ~/robot/target/release"));
            if !self.folders.file.is_empty() {
                lines.extend(note(&format!("They are listed in {}.", self.folders.file), look.faint));
            }
            lines.extend([Line::default(), title("WHERE WHAT WAS STARTED IS KEPT")]);
            lines.extend(note("Of each program that is started there is a small file that says what it is, and beside it the file the program prints into. A program that is left running is found again by them.", look.dim));
            lines.extend([
                Line::from(span(format!(" {} ", self.kept), set_apart)),
                field(Typing::Records, "k", "Keep them here: a folder, by its whole path"),
            ]);
            lines.extend([Line::default(), title("WHAT THE NAME AND THE HEADINGS ARE DRAWN OF")]);
            lines.extend(note("Of squares that every terminal draws, two to a letter; or of finer ones, eight to a letter, which make the page's own letters. The finer ones are octants, which not every terminal draws: where they come out as boxes or question marks, choose the squares.", look.dim));
            let choice = |word: &str, chosen: bool| match chosen {
                true => span(format!(" {word} "), look.of(look.text).bg(look.lifted).add_modifier(Modifier::BOLD)),
                false => span(format!(" {word} "), look.of(look.dim).bg(look.out_of(look.surface))),
            };
            let other = if self.fine { "Squares" } else { "Fine" };
            let chosen = [choice("Fine", self.fine), choice("Squares", !self.fine)];
            lines
                .push(Line::from(chosen.into_iter().chain(keys(look, &[("l", other.to_owned())])).collect::<Vec<_>>()));
            // What came of the last thing that was asked for here.
            if !self.noted.is_empty() {
                lines.push(Line::default());
                lines.extend(note(&self.noted, look.warn));
            }
            lines
        });
    }
}
