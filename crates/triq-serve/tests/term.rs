//! `triq serve --term`: the application the page is the face of, with a terminal for its face.
//! It is handled here as a person would handle it, by keys, and looked at as it is drawn, on a
//! terminal that is none: the programs are scripts of the test's own, in folders of their own.
#![cfg(unix)]
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Color;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use triq::prelude::*;
use triq_serve::feed::Feed;
use triq_serve::programs::Programs;
use triq_serve::records::Records;
use triq_serve::site::Site;
use triq_serve::term::Term;
use triq_serve::term::look::{DARK, GO, STOP, VEIL, mixed};

/// A folder of a test's own, which is empty.
fn folder(tag: &str, of: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("triq-term-{}-{tag}-{of}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    triq_serve::records::make(&folder).expect("a folder");
    folder
}

/// A program of the test's own: a script.
fn script(tag: &str, name: &str, does: &str) -> (String, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let path = folder(tag, name).join(format!("triq-{name}"));
    std::fs::write(&path, format!("#!/bin/sh\n{does}\n")).expect("a script");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("a program");
    (name.to_owned(), path)
}

/// One that says what it takes when it is asked, and then says what it was told and runs on.
fn answering(tag: &str, name: &str) -> (String, PathBuf) {
    let says = format!(
        "if [ \"$1\" = \"--help\" ]; then\n  echo \"usage: triq-{name} [--runtime <name>] [--fast]\"\n  echo \"  --fast            twice the pace\"\n  echo \"  --help            say this, and do nothing else\"\n  exit 0\nfi\necho \"told: $*\"\nsleep 30"
    );
    script(tag, name, &says)
}

/// The terminal over programs of the test's own, with its records and what it remembers in
/// folders of the test's own, and for the `triq` tool a script that says what the tool says.
fn term(tag: &str, programs: Vec<(String, PathBuf)>) -> Term {
    let mut site = Site::new(Feed::start(), Programs::new(programs, Records::in_folder(folder(tag, "records"))), 7474);
    let usage = "usage:\n  triq list                                   runtimes, factories, nodes and connections\n  triq pause <runtime/node>\n  triq register <folder>                      find the programs of a folder from now on";
    site.tool = script(
        tag,
        "tool",
        &format!("if [ \"$1\" = help ]; then cat <<'END'\n{usage}\nEND\nexit 0; fi\necho \"asked: $*\""),
    )
    .1;
    site.choice = folder(tag, "chosen").join("records");
    // Drawn of the squares that every terminal draws, whichever terminal the tests are run in.
    std::fs::write(site.choice.with_file_name("letters"), "squares").expect("what was chosen");
    let mut term = Term::new(site);
    term.tick();
    term
}

/// The terminal as it is drawn, in a window of that many letters and lines: every letter
/// with its colours.
fn buffer(term: &Term, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("a terminal that is none");
    terminal.draw(|frame| term.draw(frame)).expect("draw it");
    terminal.backend().buffer().clone()
}

/// The same, line by line, as its letters alone.
fn drawn(term: &Term, width: u16, height: u16) -> String {
    let buffer = buffer(term, width, height);
    let line = |y: u16| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>().trim_end().to_owned();
    (0..height).map(line).collect::<Vec<_>>().join("\n")
}

/// In a window that is tall and wide: there the headings are in squares, as triq's name is.
fn seen(term: &Term) -> String {
    drawn(term, 130, 44)
}

/// In a window that is low: there the headings are in letters.
fn low(term: &Term) -> String {
    drawn(term, 130, 30)
}

/// Where words are first drawn in the tall window, and the colours they are drawn in there: of
/// their letters, and of the ground under them.
fn colours(term: &Term, words: &str) -> ((u16, u16), Color, Color) {
    colours_on(term, words, words)
}

/// The same of words on the first line that says something else too.
fn colours_on(term: &Term, line: &str, words: &str) -> ((u16, u16), Color, Color) {
    let (buffer, seen) = (buffer(term, 130, 44), seen(term));
    let found = seen.lines().enumerate().find(|(_, each)| each.contains(line) && each.contains(words));
    let (y, line) = found.unwrap_or_else(|| panic!("no line says {line:?} and {words:?}:\n{seen}"));
    let x = line[..line.find(words).expect("it is in the line")].chars().count();
    let cell = &buffer[(x as u16, y as u16)];
    ((x as u16, y as u16), cell.fg, cell.bg)
}

/// For a human to look at: with `TRIQ_TERM_PICTURES` naming a folder, what is drawn is written
/// there as a terminal is sent it, colours and all, and `cat` shows it.
fn picture(term: &Term, name: &str, (width, height): (u16, u16)) {
    use ratatui::style::Modifier;
    let Some(folder) = std::env::var_os("TRIQ_TERM_PICTURES") else { return };
    let buffer = buffer(term, width, height);
    let colour = |ground: u8, colour: Color| match colour {
        Color::Rgb(r, g, b) => format!(";{ground};2;{r};{g};{b}"),
        _ => String::new(),
    };
    let cell = |x: u16, y: u16| {
        let cell = &buffer[(x, y)];
        let bold = if cell.modifier.contains(Modifier::BOLD) { ";1" } else { "" };
        let under = if cell.modifier.contains(Modifier::UNDERLINED) { ";4" } else { "" };
        format!("\x1b[0{}{}{bold}{under}m{}", colour(38, cell.fg), colour(48, cell.bg), cell.symbol())
    };
    let line = |y: u16| (0..width).map(|x| cell(x, y)).collect::<String>() + "\x1b[0m\n";
    let all = (0..height).map(line).collect::<String>();
    std::fs::write(PathBuf::from(folder).join(format!("{name}.txt")), all).expect("a picture");
}

fn press(term: &mut Term, key: KeyCode) {
    term.key(KeyEvent::new(key, KeyModifiers::NONE));
}

fn letter(term: &mut Term, letter: char) {
    press(term, KeyCode::Char(letter));
}

fn write(term: &mut Term, text: &str) {
    text.chars().for_each(|each| letter(term, each));
}

/// Let time pass, as the terminal's own loop does, until what is drawn has come to be so.
fn until(term: &mut Term, mut so: impl FnMut(&str) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(6);
    loop {
        term.tick();
        if so(&seen(term)) {
            return true;
        }
        if Instant::now() > deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// What is drawn in a window in front, as running words: what is between its edges, with the
/// words that were folded onto a next line following those before them.
fn flowed(seen: &str) -> String {
    let between = |line: &str| Some(line[line.find('│')? + '│'.len_utf8()..line.rfind('│')?].to_owned());
    let lines: Vec<String> = seen.lines().filter(|line| line.matches('│').count() == 2).filter_map(between).collect();
    lines.iter().flat_map(|line| line.split_whitespace()).collect::<Vec<_>>().join(" ")
}

/// The foot of the tall window, which says the keys for what is selected: on as many lines as
/// they need, which are those on the strip's ground at the bottom.
fn foot(term: &Term) -> String {
    foot_in(term, 130, 44)
}

fn foot_in(term: &Term, width: u16, height: u16) -> String {
    let (buffer, drawn) = (buffer(term, width, height), drawn(term, width, height));
    let lines: Vec<&str> = drawn.lines().collect();
    let on_strip = (0..height).rev().take_while(|y| buffer[(0, *y)].bg == DARK.strip);
    let mut foot: Vec<&str> = on_strip.map(|y| lines[y as usize]).collect();
    foot.reverse();
    foot.join("")
}

/// The line that is drawn with these words in it.
fn line_with(seen: &str, words: &str) -> String {
    seen.lines()
        .find(|line| line.contains(words))
        .unwrap_or_else(|| panic!("no line says {words:?}:\n{seen}"))
        .to_owned()
}

#[test]
fn the_programs_are_listed_with_the_pages_words_and_started_and_stopped_by_keys() {
    let mut term =
        term("keys", vec![script("keys", "talker", "echo \"told: $*\"\nsleep 30"), answering("keys", "stack-flyer")]);
    let first = seen(&term);
    picture(&term, "programs", (130, 44));
    // What the page says, where the page says it: the top with its buttons, the counts, the
    // two it shows, what each part is of, and the programs family by family.
    for words in [
        "ON THIS MACHINE",
        "Nothing is running",
        "Dark",
        "Settings",
        "Quit",
        "00 running, started here",
        "02 programs to start",
        "Programs",
        "Command line",
        "STARTED HERE",
        "Nothing was started yet. Pick a program below, or type its name on the command line",
        "AS FROM A TERMINAL",
        "every family",
        "find a program",
        "TRIQ",
        "STACK",
    ] {
        assert!(first.contains(words), "nothing says {words:?}:\n{first}");
    }
    // The headings are in squares there; where the window is low they are in letters.
    assert!(!first.contains("RUNNING") && !first.contains("START A PROGRAM"), "{first}");
    assert!(low(&term).contains("RUNNING") && low(&term).contains("START A PROGRAM"), "{}", low(&term));
    assert!(line_with(&first, "talker").contains("Start") && line_with(&first, "flyer").contains("Start"));
    // The keys for what is selected are said at the foot: the first program is, and Enter starts it.
    assert!(foot(&term).contains("Enter Start") && foot(&term).contains("a arguments"), "{}", foot(&term));

    press(&mut term, KeyCode::Enter);
    assert!(
        until(&mut term, |seen| seen.contains("1 program is running") && seen.contains("told:")),
        "{}",
        seen(&term)
    );
    let one = seen(&term);
    picture(&term, "running", (130, 44));
    assert!(one.contains("01 running, started here") && one.contains("started with no arguments"), "{one}");
    assert!(line_with(&one, "· process").contains("running · for"), "{one}");
    // Of the program, how many run, and that the next is one more.
    let listed = one.lines().rfind(|line| line.contains("talker")).unwrap().to_owned();
    assert!(listed.contains("1 running") && listed.contains("Start another"), "{listed}");

    // One more, told something: a opens the box under the program, and Enter in it starts.
    letter(&mut term, 'a');
    let asked = seen(&term);
    assert!(asked.contains("This program does not say what it takes. It would if it answered --help."), "{asked}");
    write(&mut term, "loud --twice");
    assert!(seen(&term).contains("loud --twice"));
    press(&mut term, KeyCode::Enter);
    assert!(until(&mut term, |seen| seen.contains("2 programs are running") && seen.contains("told: loud --twice")));
    // What it was started with is set apart, as the page has it.
    assert!(line_with(&seen(&term), "loud --twice").contains("started with"), "{}", seen(&term));

    // What was started is above the programs, the newest first. Home goes to it; s stops it.
    press(&mut term, KeyCode::Esc);
    press(&mut term, KeyCode::Home);
    let chosen = seen(&term);
    assert!(foot(&term).contains("s Stop") && foot(&term).contains("e expand"), "{chosen}");
    letter(&mut term, 's');
    assert!(
        until(&mut term, |seen| seen.contains("1 program is running") && seen.contains("stopped · after")),
        "{}",
        seen(&term)
    );
    // One that has ended is started again as it was, or cleared away.
    let ended = seen(&term);
    assert!(["r Start again", "a With arguments", "c Clear"].iter().all(|key| foot(&term).contains(key)), "{ended}");
    letter(&mut term, 'c');
    assert!(until(&mut term, |seen| !seen.contains("stopped · after")));
    letter(&mut term, 'S');
    assert!(until(&mut term, |seen| seen.contains("Nothing is running")), "Stop all stops every one:\n{}", seen(&term));
}

#[test]
fn a_program_says_what_it_takes_under_its_box_and_tab_takes_an_option() {
    let mut term = term("takes", vec![answering("takes", "stack-flyer")]);
    letter(&mut term, 'a');
    let asked = seen(&term);
    picture(&term, "arguments", (130, 44));
    // In the program's own words, and the options it names to take with Tab.
    assert!(
        asked.contains("usage: triq-stack-flyer [--runtime <name>] [--fast]") && asked.contains("twice the pace"),
        "{asked}"
    );
    assert!(line_with(&asked, "Tab").contains("--runtime") && line_with(&asked, "Tab").contains("--fast"), "{asked}");
    assert!(!line_with(&asked, "Tab").contains("--help"));
    // Tab takes the option that what is typed begins, with room for what it takes; and one
    // that is there already is not offered again.
    write(&mut term, "--f");
    press(&mut term, KeyCode::Tab);
    assert!(seen(&term).contains("--fast "), "{}", seen(&term));
    assert!(!line_with(&seen(&term), "Tab").contains("--fast"));
    press(&mut term, KeyCode::Tab);
    write(&mut term, "nimbus");
    press(&mut term, KeyCode::Enter);
    assert!(until(&mut term, |seen| seen.contains("told: --fast --runtime nimbus")), "{}", seen(&term));
    // Esc leaves the box, and a closes it: the program is one line again.
    press(&mut term, KeyCode::Esc);
    letter(&mut term, 'a');
    assert!(!seen(&term).contains("usage: triq-stack-flyer"));
    letter(&mut term, 'S');
    assert!(until(&mut term, |seen| seen.contains("Nothing is running")));
}

#[test]
fn what_runs_and_what_can_be_started_are_found_by_words_and_by_family() {
    let programs = vec![
        script("find", "talker", "echo \"told: $*\"\nsleep 30"),
        script("find", "stack-flyer", "sleep 30"),
        script("find", "stack-walker", "sleep 30"),
    ];
    let mut term = term("find", programs);
    // / finds among the programs by what is typed; Enter starts the one that is found alone.
    letter(&mut term, '/');
    write(&mut term, "walk");
    let found = seen(&term);
    assert!(found.contains("walker") && !found.contains("flyer") && !found.contains("talker"), "{found}");
    press(&mut term, KeyCode::Enter);
    assert!(until(&mut term, |seen| seen.contains("1 program is running")), "{}", seen(&term));
    // Words that no program has: that is said.
    letter(&mut term, '/');
    write(&mut term, "x no such");
    assert!(seen(&term).contains("No program has that in its name."));
    press(&mut term, KeyCode::Esc);
    // With the box emptied, all are listed again; f shows one family after another.
    letter(&mut term, '/');
    (0..14).for_each(|_| press(&mut term, KeyCode::Backspace));
    press(&mut term, KeyCode::Esc);
    assert!(seen(&term).contains("flyer") && seen(&term).contains("talker"));
    press(&mut term, KeyCode::End);
    // The family that is shown is said beside the box that finds, as the page has the two.
    let of = |seen: &str| line_with(seen, "find a program");
    letter(&mut term, 'f');
    let triq = seen(&term);
    assert!(of(&triq).contains("triq ▾") && triq.contains("talker") && !triq.contains("flyer"), "{triq}");
    letter(&mut term, 'f');
    let stack = seen(&term);
    assert!(of(&stack).contains("stack ▾") && stack.contains("flyer") && !stack.contains("talker"), "{stack}");
    letter(&mut term, 'f');
    assert!(of(&seen(&term)).contains("every family ▾"));
    letter(&mut term, 'S');
    assert!(until(&mut term, |seen| seen.contains("Nothing is running")));
}

/// The colour of the ground it is drawn on.
fn ground(term: &Term) -> Color {
    buffer(term, 130, 44)[(0, 20)].bg
}

fn ctrl(term: &mut Term, letter: char) {
    term.key(KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL));
}

/// Stop what a test left running, as the program does when it ends.
fn close(term: Term) {
    term.into_site().programs.close(&[], false);
}

#[test]
fn quit_asks_whether_what_runs_is_stopped_or_left_running_and_ctrl_c_leaves_it() {
    let mut term = term("quit", vec![script("quit", "talker", "sleep 30")]);
    // With nothing running there is nothing to ask about but whether to quit.
    letter(&mut term, 'q');
    let asked = seen(&term);
    assert!(
        asked.contains("Nothing that was started here is running.") && line_with(&asked, "Stay").contains("Quit"),
        "{asked}"
    );
    press(&mut term, KeyCode::Esc);
    assert_eq!(term.over(), None);

    press(&mut term, KeyCode::Enter);
    assert!(until(&mut term, |seen| seen.contains("1 program is running")));
    letter(&mut term, 'q');
    let asked = seen(&term);
    picture(&term, "quit", (130, 44));
    // In the page's words, and with its three answers.
    let about = "One program that was started here is running. It does not depend on triq serve: stop it with it, or leave it running, and the next triq serve finds it again.";
    assert!(flowed(&asked).contains(about) && asked.contains("Esc Stay"), "{asked}");
    let answers = line_with(&asked, "Stay");
    assert!(answers.contains("Stop it and quit") && answers.contains("Leave it running"), "{answers}");
    // What is behind the question is dimmed, as the page is; and the answer that stops is pink.
    assert_eq!(ground(&term), mixed(VEIL.0, DARK.bg, VEIL.1));
    assert_eq!(colours(&term, "Stop it and quit").2, STOP.0);
    // Esc is to stay. The second answer leaves what runs running, and ends this.
    press(&mut term, KeyCode::Esc);
    assert!(term.over().is_none() && !seen(&term).contains("Leave it running"));
    letter(&mut term, 'q');
    press(&mut term, KeyCode::Right);
    press(&mut term, KeyCode::Enter);
    assert_eq!(term.over(), Some(true));
    close(term);

    // The first answer stops what runs. And Ctrl-C ends this alone, at any time.
    let mut term = self::term("quit2", vec![script("quit2", "talker", "sleep 30")]);
    press(&mut term, KeyCode::Enter);
    assert!(until(&mut term, |seen| seen.contains("1 program is running")));
    letter(&mut term, 'q');
    press(&mut term, KeyCode::Enter);
    assert_eq!(term.over(), Some(false));
    close(term);
    let mut term = self::term("quit3", vec![script("quit3", "talker", "sleep 30")]);
    letter(&mut term, '/');
    ctrl(&mut term, 'c');
    assert_eq!(term.over(), Some(true));
}

#[test]
fn the_name_and_the_headings_are_drawn_of_finer_squares_where_that_is_chosen() {
    use triq_serve::term::look::{DARK, LIGHT, fine};
    // How many of the letters drawn are octants, where the tabs are, and how many lines the
    // heading under some words is high.
    let finely = |seen: &str| seen.chars().filter(|letter| ('\u{1CD00}'..='\u{1CDE5}').contains(letter)).count();
    let tabs = |seen: &str| seen.lines().position(|line| line.contains("Programs") && line.contains("Command line"));
    let high = |seen: &str, over: &str| {
        let lines: Vec<&str> = seen.lines().collect();
        let at = lines.iter().position(|line| line.contains(over)).unwrap_or_else(|| panic!("no {over}:\n{seen}"));
        lines[at + 1..].iter().take_while(|line| !line.trim().is_empty()).count()
    };
    // Of the squares every terminal draws: the top is four lines, and a heading three.
    let mut term = term("letters", Vec::new());
    let squares = seen(&term);
    assert_eq!((finely(&squares), tabs(&squares), high(&squares, "STARTED HERE")), (0, Some(5), 3), "{squares}");

    // In the settings, l chooses the other, and says which it is.
    letter(&mut term, ',');
    let asked = seen(&term);
    assert!(line_with(&asked, "l Fine").contains("Squares"), "{asked}");
    letter(&mut term, 'l');
    press(&mut term, KeyCode::Esc);
    // The name is the page's own letters now, five lines high in a top of six; and a heading
    // is the page's letters too, two lines high. Both are octants, in the colours they had.
    let finer = seen(&term);
    picture(&term, "fine", (130, 44));
    assert_eq!(
        (tabs(&finer), high(&finer, "STARTED HERE"), high(&finer, "AS FROM A TERMINAL")),
        (Some(7), 2, 2),
        "{finer}"
    );
    assert!(finely(&finer) > 60, "{finer}");
    let dark = buffer(&term, 130, 44);
    let coloured = |colour: Color| (0..6).any(|y| (0..30).any(|x| dark[(x, y)].fg == colour));
    assert!(
        [DARK.pink[0], DARK.yellow[0], DARK.cyan[0], DARK.green[0]].into_iter().all(coloured),
        "the name has its four colours"
    );
    // In a low window a heading is in letters, as it is of either squares.
    assert!(low(&term).contains("RUNNING") && tabs(&low(&term)) == Some(7), "{}", low(&term));
    // The settings say which is chosen, and offer the other.
    letter(&mut term, ',');
    picture(&term, "fine-settings", (130, 44));
    assert!(line_with(&seen(&term), "l Squares").contains("Fine"), "{}", seen(&term));
    press(&mut term, KeyCode::Esc);
    // On the light page a heading's letters are the dark of its colour, to be read there.
    letter(&mut term, 't');
    picture(&term, "fine-light", (130, 44));
    let (light, running) = (buffer(&term, 130, 44), LIGHT.heading(LIGHT.green)[0]);
    assert!((0..44).any(|y| (0..40).any(|x| light[(x, y)].fg == running)), "the heading is in its colour");
    letter(&mut term, 't');
    letter(&mut term, 't');

    // It is remembered beside where the theme is, for the next time.
    let site = term.into_site();
    assert_eq!(std::fs::read_to_string(site.choice.with_file_name("letters")).expect("what was chosen"), "fine");
    let mut again = Term::new(site);
    again.tick();
    assert_eq!(tabs(&seen(&again)), Some(7));
    letter(&mut again, ',');
    letter(&mut again, 'l');
    press(&mut again, KeyCode::Esc);
    assert_eq!((finely(&seen(&again)), tabs(&seen(&again))), (0, Some(5)));

    // With nothing chosen it is as the terminal is known to draw: a terminal cannot be asked
    // whether it draws octants, and one that does not shows a box for each.
    assert_eq!(
        [fine("fine", ""), fine("squares", "rex"), fine("", "rex"), fine("", "xterm"), fine("", "")],
        [true, false, true, false, false]
    );
}

#[test]
fn it_is_shown_dark_or_light_or_as_the_terminal_is_and_that_is_remembered() {
    let (dark, light) = (Color::Rgb(0x11, 0x11, 0x1b), Color::Rgb(0xf6, 0xf5, 0xfb));
    let mut term = term("theme", Vec::new());
    assert_eq!(ground(&term), dark);
    // t goes from one to the next: the one that is chosen is raised at the top, as on the page.
    letter(&mut term, 't');
    picture(&term, "light", (130, 44));
    assert_eq!(ground(&term), light);
    assert!(line_with(&seen(&term), "Dark").contains("Light") && line_with(&seen(&term), "Dark").contains("Auto"));
    // The next one starts as this one was left: it is kept beside where the records' folder is.
    let site = term.into_site();
    let kept = std::fs::read_to_string(site.choice.with_file_name("theme")).expect("what was chosen");
    assert_eq!(kept, "light");
    let mut again = Term::new(site);
    again.tick();
    assert_eq!(ground(&again), light);
    letter(&mut again, 't');
    letter(&mut again, 't');
    assert_eq!(ground(&again), dark);
}

#[test]
fn what_a_program_printed_is_shown_under_it_and_in_a_window_as_large_as_the_terminal() {
    let prints = "i=0; while [ $i -lt 60 ]; do echo \"line $i of sixty\"; i=$((i+1)); done\nsleep 30";
    let mut term = term("printed", vec![script("printed", "talker", prints)]);
    press(&mut term, KeyCode::Enter);
    assert!(until(&mut term, |seen| seen.contains("line 59 of sixty")), "{}", seen(&term));
    // Under its name is the last line it printed; o shows its last lines, and hides them again.
    press(&mut term, KeyCode::Home);
    assert!(!seen(&term).contains("line 55 of sixty") && foot(&term).contains("o what it printed"));
    letter(&mut term, 'o');
    let open = seen(&term);
    assert!(open.contains("line 52 of sixty") && !open.contains("line 51 of sixty"), "{open}");
    assert!(foot(&term).contains("o hide what it printed"));
    letter(&mut term, 'o');
    assert!(!seen(&term).contains("line 55 of sixty"));

    // e puts it in a window in front of everything: more of it, and where all of it is.
    letter(&mut term, 'e');
    let large = seen(&term);
    picture(&term, "expanded", (130, 44));
    assert!(low(&term).contains("TALKER"), "its name is over it:\n{}", low(&term));
    for words in [
        "WHAT IT PRINTED",
        "started with no arguments",
        "line 59 of sixty",
        "line 30 of sixty",
        "Its last lines. All of it is in",
        "Collapse",
    ] {
        assert!(large.contains(words), "nothing says {words:?}:\n{large}");
    }
    assert!(!large.contains("AS FROM A TERMINAL") && !large.contains("line 0 of sixty"), "{large}");
    // It is scrolled back to its beginning, and to its end again.
    press(&mut term, KeyCode::Home);
    let back = seen(&term);
    assert!(back.contains("line 0 of sixty") && !back.contains("line 59 of sixty"), "{back}");
    press(&mut term, KeyCode::End);
    assert!(seen(&term).contains("line 59 of sixty"));
    // Esc collapses it, and the programs are as they were.
    press(&mut term, KeyCode::Esc);
    assert!(seen(&term).contains("AS FROM A TERMINAL") && !seen(&term).contains("WHAT IT PRINTED"));
    close(term);
}

#[test]
fn the_command_line_takes_what_would_be_typed_after_triq_and_shows_what_comes_of_it() {
    let mut term = term("line", vec![script("line", "talker", "echo \"told: $*\"\nsleep 30")]);
    letter(&mut term, '2');
    let empty = seen(&term);
    assert!(
        empty.contains("THE TRIQ TOOL") && empty.contains("Type what you would type after triq in a terminal"),
        "{empty}"
    );
    assert!(low(&term).contains("COMMAND LINE"), "{}", low(&term));
    assert!(!empty.contains("AS FROM A TERMINAL") && foot(&term).contains("Enter Run"), "{empty}");
    // The page's buttons are still at the top, without their keys: here a key is a letter of the line.
    let top = line_with(&empty, "Settings");
    assert!(top.contains("Quit") && !top.contains("q Quit") && !top.contains(", Settings"), "{top}");
    // What runs the line is green, as what starts is; and the two under the heading are there.
    assert_eq!(colours(&term, " Run").2, GO.0);
    assert!(line_with(&empty, "Cheat sheet").contains("Answers") && line_with(&empty, "Cheat sheet").contains("Clear"));

    // What the command takes is said under the line as it is typed, and Tab takes what is offered.
    write(&mut term, "li");
    let typed = seen(&term);
    assert!(typed.contains("triq list: runtimes, factories, nodes and connections"), "{typed}");
    press(&mut term, KeyCode::Tab);
    assert!(line_with(&seen(&term), "triq ▸").contains("list █"), "{}", seen(&term));
    press(&mut term, KeyCode::Enter);
    // The list is drawn from what the runtimes report: its line is over it, the newest first.
    let listed = seen(&term);
    assert!(listed.lines().any(|line| line.trim_start().starts_with("triq list")), "{listed}");
    assert!(listed.contains("No runtime is running on this machine.") || listed.contains("pid "), "{listed}");

    // Anything else is the tool's: here it is a script that says what it was asked.
    write(&mut term, "pause robot/imu");
    press(&mut term, KeyCode::Enter);
    assert!(until(&mut term, |seen| seen.contains("asked: pause robot/imu")), "{}", seen(&term));
    // What it says it can be told is a table.
    write(&mut term, "triq help");
    press(&mut term, KeyCode::Enter);
    assert!(
        until(&mut term, |seen| seen.contains("COMMAND") && seen.contains("TAKES") && seen.contains("<runtime/node>")),
        "{}",
        seen(&term)
    );
    // The arrows bring back what was typed before, without the tool's name.
    press(&mut term, KeyCode::Up);
    press(&mut term, KeyCode::Up);
    assert!(line_with(&seen(&term), "triq ▸").contains("pause robot/imu█"));
    ctrl(&mut term, 'u');

    // The name of a program starts it, as its line among the programs does.
    write(&mut term, "talker loud");
    press(&mut term, KeyCode::Enter);
    assert!(
        until(&mut term, |seen| seen.contains("started talker as a program: it is under Running")),
        "{}",
        seen(&term)
    );
    press(&mut term, KeyCode::Esc);
    assert!(until(&mut term, |seen| seen.contains("1 program is running") && seen.contains("started with  loud")));

    // Several lines pasted at once are asked about, and run one after another.
    letter(&mut term, '2');
    term.paste("# two of them\npause robot/first\n$ triq pause robot/second\n");
    let pasted = seen(&term);
    assert!(pasted.contains("2 lines to run.") && foot(&term).contains("Enter Run them"), "{pasted}");
    assert!(foot(&term).contains("Esc Forget them") && !pasted.contains("asked: pause robot/first"));
    press(&mut term, KeyCode::Enter);
    assert!(until(&mut term, |seen| seen.contains("asked: pause robot/first")
        && seen.contains("asked: pause robot/second")));
    let both = seen(&term);
    picture(&term, "line", (130, 44));
    let at = |words: &str| both.find(words).unwrap();
    assert!(at("asked: pause robot/second") < at("asked: pause robot/first"), "the newest first:\n{both}");

    // The cheat sheet is in the place of the answers: its lines to try are typed with Enter.
    press(&mut term, KeyCode::BackTab);
    let sheet = seen(&term);
    picture(&term, "sheet", (130, 44));
    assert!(sheet.contains("LOOK") && sheet.contains("Every runtime, the kinds of node it offers"), "{sheet}");
    assert!(
        sheet.contains("A program is started by its name") && !sheet.contains("asked: pause robot/first"),
        "{sheet}"
    );
    press(&mut term, KeyCode::Enter);
    assert!(line_with(&seen(&term), "triq ▸").contains("list█"), "{}", seen(&term));
    // clear takes the answers away.
    ctrl(&mut term, 'u');
    write(&mut term, "clear");
    press(&mut term, KeyCode::Enter);
    assert!(seen(&term).contains("Type what you would type after triq in a terminal"));
    close(term);
}

/// What is written before the cursor of a box that is typed in, on the cursor's own line: the
/// cursor is the one letter drawn on the colour that letters are written in.
fn before_cursor(term: &Term) -> String {
    let (buffer, seen) = (buffer(term, 130, 44), seen(term));
    let at = (0..44).flat_map(|y| (0..130).map(move |x| (x, y))).find(|at| buffer[*at].bg == DARK.text);
    let (x, y) = at.unwrap_or_else(|| panic!("no cursor is drawn:\n{seen}"));
    let line: String = seen.lines().nth(y as usize).unwrap_or_default().chars().take(x as usize).collect();
    line.trim_start().to_owned()
}

#[test]
fn lines_that_were_pasted_together_are_changed_in_a_box_before_they_are_run() {
    let mut term = term("several", Vec::new());
    letter(&mut term, '2');
    term.paste("# three of them\npause robot/first\n$ triq pause robot/secnd\npause robot/third\n");
    // They are in a box that is typed in, as on the page, in the page's words. Nothing is run yet.
    let pasted = seen(&term);
    assert!(pasted.contains("3 lines to run. Change them here first, if they are not as they should be."), "{pasted}");
    assert!(!pasted.contains("asked:"), "{pasted}");
    let keys = foot(&term);
    for key in ["Enter Run them", "Esc Forget them", "Ctrl-N a new line", "Ctrl-K takes the line out"] {
        assert!(keys.contains(key), "{key:?} is not among the keys: {keys}");
    }
    // The next letter goes where the cursor is: at first after the last of the lines. The line
    // that is typed after triq has no cursor meanwhile.
    assert_eq!(before_cursor(&term), "pause robot/third");
    assert!(!line_with(&pasted, "triq ▸").contains('█'), "{pasted}");

    // The second line is mended: up to it, to its end, back over its last two letters, and the
    // letter it lacked. It is as it was pasted, but for the sign of a shell before it.
    press(&mut term, KeyCode::Up);
    assert_eq!(before_cursor(&term), "triq pause robot/");
    press(&mut term, KeyCode::End);
    press(&mut term, KeyCode::Left);
    press(&mut term, KeyCode::Left);
    assert_eq!(before_cursor(&term), "triq pause robot/sec");
    letter(&mut term, 'o');
    assert!(seen(&term).contains("pause robot/second"), "{}", seen(&term));
    // Backspace takes the letter before the cursor, and Delete the one under it.
    letter(&mut term, 'x');
    press(&mut term, KeyCode::Backspace);
    press(&mut term, KeyCode::Delete);
    assert!(seen(&term).contains("pause robot/secod"), "{}", seen(&term));
    letter(&mut term, 'n');
    assert_eq!(before_cursor(&term), "triq pause robot/secon");

    // The third line is taken out, and another is added under the second and typed.
    press(&mut term, KeyCode::Down);
    ctrl(&mut term, 'k');
    let two = seen(&term);
    assert!(two.contains("2 lines to run.") && !two.contains("pause robot/third"), "{two}");
    ctrl(&mut term, 'n');
    write(&mut term, "pause robot/last");
    assert!(seen(&term).contains("3 lines to run."), "{}", seen(&term));
    // A line with nothing on it is none to run. What is pasted into the box goes where the cursor is.
    ctrl(&mut term, 'n');
    assert!(seen(&term).contains("3 lines to run."), "{}", seen(&term));
    term.paste("resume robot/first\nresume robot/last\n");
    assert!(seen(&term).contains("5 lines to run."), "{}", seen(&term));
    assert_eq!(before_cursor(&term), "resume robot/last");
    // At the start of a line, Backspace joins it to the one before it.
    press(&mut term, KeyCode::Home);
    press(&mut term, KeyCode::Backspace);
    assert_eq!(before_cursor(&term), "resume robot/first");
    assert!(seen(&term).contains("resume robot/firstresume robot/last"), "{}", seen(&term));
    ctrl(&mut term, 'k');
    assert!(seen(&term).contains("3 lines to run."), "{}", seen(&term));

    picture(&term, "several", (130, 44));

    // Enter runs what the box holds then, one after another.
    press(&mut term, KeyCode::Enter);
    let asked = |seen: &str, line: &str| seen.contains(&format!("asked: pause robot/{line}"));
    assert!(
        until(&mut term, |seen| ["first", "second", "last"].iter().all(|line| asked(seen, line))),
        "{}",
        seen(&term)
    );
    let ran = seen(&term);
    assert!(!ran.contains("robot/third") && !ran.contains("robot/secnd") && !ran.contains("resume"), "{ran}");
    assert!(!ran.contains("to run.") && line_with(&ran, "triq ▸").contains('█'), "{ran}");

    // Esc forgets them, and the command line is as it was.
    term.paste("pause robot/one\npause robot/two\n");
    assert!(seen(&term).contains("2 lines to run."));
    press(&mut term, KeyCode::Esc);
    let forgotten = seen(&term);
    assert!(forgotten.contains("THE TRIQ TOOL") && !forgotten.contains("to run."), "{forgotten}");
    assert!(!forgotten.contains("robot/one") && foot(&term).contains("Enter Run"), "{forgotten}");
    close(term);
}

#[derive(Ports)]
struct Bench {
    feed: Output<u64>,
    probe: Input<u64>,
}

/// A node that does nothing: one of a kind, which a runtime places and counts.
struct Idle;

impl Node for Idle {
    type Ports = Bench;
    type Params = ();
    fn new(_: ()) -> triq::Result<Self> {
        Ok(Self)
    }
    fn run(&mut self, _: &mut Bench) -> triq::Result {
        Ok(())
    }
}

#[test]
fn a_list_is_narrowed_by_a_pattern_and_says_how_fast_samples_pass_through_each_port() -> triq::Result {
    let name = format!("term{}-rated", std::process::id());
    let runtime = Runtime::builder(&name).pool("work", 1).start()?;
    let (bench, _other): (Bench, Bench) = (runtime.attach("bench")?, runtime.attach("other")?);
    runtime.connect("bench/feed", "bench/probe")?;
    runtime.register::<Idle>("idle")?;
    runtime.spawn_kind("idle", "a", Placement::Dedicated, serde_json::Value::Null)?;
    runtime.spawn_kind("idle", "one-with-a-long-name", Placement::pool("work"), serde_json::Value::Null)?;
    let mut term = term("rated", vec![]);
    letter(&mut term, '2');
    assert!(until(&mut term, |seen| !seen.contains("00 started elsewhere")), "the machine was looked at");
    // A list is all of the machine, whatever else runs on it: here it has the two nodes.
    write(&mut term, "list");
    press(&mut term, KeyCode::Enter);
    assert!(until(&mut term, |seen| seen.contains("■ bench") && seen.contains("■ other")), "{}", seen(&term));
    // Under a runtime, what is said of its nodes is in columns: each begins as far across
    // for every node, whatever the node before it on the line is called.
    let all = seen(&term);
    let (short, long, kindless) = (line_with(&all, "■ a "), line_with(&all, "■ one-with"), line_with(&all, "■ bench"));
    let across = |line: &str, words: &str| line.find(words).map(|at| line[..at].chars().count());
    assert!(across(&short, "idle").is_some() && across(&short, "idle") == across(&long, "idle"), "{all}");
    assert!(across(&short, "own thread").is_some() && across(&short, "own thread") == across(&long, "pool work"));
    // A node of no kind has no word there, and is said once to be run by its program.
    assert_eq!(across(&kindless, "run by its program"), across(&long, "pool work"), "{all}");
    assert_eq!(kindless.matches("run by its program").count(), 1, "{kindless}");
    ctrl(&mut term, 'l');

    // The word that narrows it is offered after the command, and after it comes a pattern.
    write(&mut term, "watch --f");
    press(&mut term, KeyCode::Tab);
    assert!(line_with(&seen(&term), "triq ▸").contains("watch --filter █"), "{}", seen(&term));
    write(&mut term, &format!("'{name}/(bench|nobody)$'"));
    press(&mut term, KeyCode::Enter);
    // The node the pattern is found in is listed under its runtime, and nothing else is: not
    // the runtime's other node, nor any other runtime.
    assert!(until(&mut term, |seen| seen.contains("■ bench")), "{}", seen(&term));
    let listed = seen(&term);
    assert!(line_with(&listed, &format!(" {name} ")).contains("1 node"), "{listed}");
    assert!(!listed.contains("■ other") && listed.matches(" pid ").count() == 1, "{listed}");
    assert!(line_with(&listed, "triq watch --filter").contains("kept up to date"), "{listed}");

    // Samples are sent until the list says how fast they pass: after what each port carries.
    let rate = |seen: &str, port: &str| -> Option<f64> {
        let line = seen.lines().find(|line| line.contains(port))?;
        line.split([' ', ',']).find_map(|word| word.strip_suffix("/s"))?.parse().ok()
    };
    let passing = |seen: &str| {
        bench.feed.send(7).expect("send");
        while bench.probe.recv().expect("recv").is_some() {}
        [rate(seen, "in probe u64"), rate(seen, "out feed u64")].iter().all(|rate| rate.is_some_and(|rate| rate > 5.0))
    };
    assert!(until(&mut term, passing), "{}", seen(&term));
    let rated = seen(&term);
    picture(&term, "rated", (130, 44));
    let sent = rate(&rated, "out feed u64").expect("a rate");
    assert!(line_with(&rated, "out feed u64").contains(&format!("out feed u64 → 1 input, {sent}/s, ")), "{rated}");

    // What is no pattern is said to be none.
    write(&mut term, "list --filter bench(");
    press(&mut term, KeyCode::Enter);
    let refused = seen(&term);
    assert!(refused.contains("\"bench(\" is not a pattern that can be looked for"), "{refused}");
    close(term);
    Ok(())
}

#[test]
fn the_settings_register_a_folder_with_the_tool_and_move_the_records() {
    let mut term = term("settings", Vec::new());
    letter(&mut term, ',');
    let settings = seen(&term);
    picture(&term, "settings", (130, 44));
    assert!(low(&term).contains("SETTINGS"), "{}", low(&term));
    for words in [
        "WHERE PROGRAMS ARE LOOKED FOR",
        "No folder is registered.",
        "WHERE WHAT WAS STARTED IS KEPT",
        "r Register a folder",
        "k Keep them here",
    ] {
        assert!(settings.contains(words), "nothing says {words:?}:\n{settings}");
    }
    // A folder is registered by the tool, as `triq register` does it: what the tool says is shown.
    letter(&mut term, 'r');
    write(&mut term, "/some/robot/target");
    assert!(seen(&term).contains("/some/robot/target█"));
    press(&mut term, KeyCode::Enter);
    assert!(seen(&term).contains("asked: register /some/robot/target"), "{}", seen(&term));
    // The records go to the folder that is named, and are kept there from then on.
    let other = folder("settings", "elsewhere");
    letter(&mut term, 'k');
    write(&mut term, &other.display().to_string());
    press(&mut term, KeyCode::Enter);
    let moved = seen(&term);
    assert!(
        moved.contains("The records are kept there from now on") && moved.contains(&other.display().to_string()),
        "{moved}"
    );
    // A folder that is not named by its whole path is refused, in the site's own words.
    letter(&mut term, 'k');
    write(&mut term, "not/whole");
    press(&mut term, KeyCode::Enter);
    assert!(seen(&term).contains("is not a folder by its whole path"), "{}", seen(&term));
    press(&mut term, KeyCode::Esc);
    assert!(!seen(&term).contains("WHERE PROGRAMS ARE LOOKED FOR"));
    let site = term.into_site();
    assert_eq!(site.programs.records.folder(), other);
    assert_eq!(triq_serve::records::chosen(&site.choice), Some(other));
}

/// For a human to look at, where pictures are asked for: as many programs as a robot has, of
/// several families, with some of them started and one ended.
fn gallery() {
    if std::env::var_os("TRIQ_TERM_PICTURES").is_none() {
        return;
    }
    let names = [
        "talker",
        "workbench",
        "algorithm-controllers",
        "algorithm-estimators",
        "algorithm-sensors",
        "peripheral-xbox",
        "physics-rapier",
        "simulator-bevy",
        "simulator-bevy-views",
        "stack-quadcopter",
    ];
    let prints = "echo \"step 1205: world at 30125 ms, 4 bodies, 0 lost\"\nsleep 30";
    let mut term = term("gallery", names.iter().map(|name| script("gallery", name, prints)).collect());
    for program in ["stack-quadcopter", "talker"] {
        letter(&mut term, '/');
        write(&mut term, program);
        press(&mut term, KeyCode::Enter);
        letter(&mut term, '/');
        ctrl(&mut term, 'u');
        press(&mut term, KeyCode::Esc);
    }
    until(&mut term, |seen| seen.contains("2 programs are running") && seen.contains("step 1205"));
    press(&mut term, KeyCode::Home);
    letter(&mut term, 's');
    until(&mut term, |seen| seen.contains("stopped · after"));
    picture(&term, "many", (130, 44));
    picture(&term, "many-low", (110, 30));
    // And on the light page: the programs, the command line with an answer, and a question.
    letter(&mut term, 't');
    picture(&term, "many-light", (130, 44));
    letter(&mut term, '2');
    write(&mut term, "list");
    press(&mut term, KeyCode::Enter);
    write(&mut term, "pau");
    picture(&term, "line-light", (130, 44));
    ctrl(&mut term, 'u');
    press(&mut term, KeyCode::Esc);
    letter(&mut term, 'q');
    picture(&term, "quit-light", (130, 44));
    press(&mut term, KeyCode::Esc);
    letter(&mut term, 't');
    letter(&mut term, 't');
    close(term);
}

/// The half blocks that squares are drawn with.
fn squares(symbol: &str) -> bool {
    ["▀", "▄"].contains(&symbol)
}

#[test]
fn it_looks_as_the_page_does_with_its_name_in_squares_and_its_buttons_in_their_colours() {
    let mut term = term("look", vec![script("look", "talker", "sleep 30"), script("look", "stack-flyer", "sleep 30")]);
    let drawn = buffer(&term, 130, 44);
    // The top is triq's name in squares, each letter in its colour, over a faint graph that
    // is drawn in squares too, to the right of what is said.
    let top = |from: u16, to: u16| (0..4).flat_map(move |y| (from..to).map(move |x| (x, y)));
    let name: Vec<Color> = top(2, 28).filter(|at| squares(drawn[*at].symbol())).map(|at| drawn[at].fg).collect();
    for face in [DARK.pink[0], DARK.yellow[0], DARK.cyan[0], DARK.green[0]] {
        assert!(name.contains(&face), "no letter of the name is {face:?}");
    }
    let graph: Vec<Color> = top(70, 130).filter(|at| squares(drawn[*at].symbol())).map(|at| drawn[at].fg).collect();
    assert!(graph.contains(&DARK.card) && graph.contains(&mixed(DARK.pink[0], DARK.top, DARK.wires)), "{graph:?}");

    // Of the two it shows, the one that is shown is raised, over a line of the accent.
    let ((x, y), _, raised) = colours(&term, "Programs");
    assert_eq!(raised, DARK.lifted);
    assert_eq!((drawn[(x, y + 1)].symbol(), drawn[(x, y + 1)].fg), ("▔", DARK.accent));
    let ((x, y), _, flat) = colours(&term, "Command line");
    assert_eq!((flat, drawn[(x, y + 1)].symbol()), (DARK.surface, " "));
    // The same of how it is shown: dark, of the three.
    let ((x, y), _, chosen) = colours(&term, "Dark");
    assert_eq!((chosen, drawn[(x, y + 1)].symbol()), (DARK.lifted, "▔"));

    // A heading is in squares of its colour under the line that says what it is of.
    let ((x, y), over, _) = colours(&term, "── STARTED HERE");
    assert_eq!(over, DARK.accent);
    let heading: Vec<Color> =
        (x..x + 30).filter(|x| squares(drawn[(*x, y + 1)].symbol())).map(|x| drawn[(x, y + 1)].fg).collect();
    assert!(heading.len() > 12 && heading.iter().all(|colour| DARK.green.contains(colour)), "{heading:?}");

    // A program is a card: the one that is selected stands out of the others. What starts it
    // is green, with dark words on it; and what opens its box is words in the accent.
    assert_eq!(colours(&term, "talker").2, DARK.lifted);
    assert_eq!(colours(&term, "flyer").2, DARK.surface);
    let (_, ink, button) = colours(&term, " Start");
    assert_eq!((button, ink), GO);
    assert_eq!(colours(&term, "arguments").1, DARK.accent);

    // One that runs is a card too, and what stops it is pink. The page then has one button more.
    assert!(!seen(&term).contains("Stop all"));
    press(&mut term, KeyCode::Enter);
    assert!(until(&mut term, |seen| seen.contains("1 program is running")), "{}", seen(&term));
    let (_, ink, button) = colours_on(&term, "talker", " Stop");
    assert_eq!((button, ink), STOP);
    assert_eq!(colours(&term, "started with no arguments").2, DARK.surface);
    assert!(line_with(&seen(&term), "Settings").contains("Stop all"), "{}", seen(&term));
    let running = line_with(&seen(&term), "what it printed");
    assert!(running.contains("expand"), "{running}");

    picture(&term, "narrow", (84, 30));
    picture(&term, "small", (64, 18));
    gallery();
    // Each of the page's buttons has its key before its word, and the foot leaves those out.
    let top = line_with(&seen(&term), "Settings");
    assert!(["t  Dark", ", Settings", "S Stop all", "q Quit"].iter().all(|button| top.contains(button)), "{top}");
    assert!(!foot(&term).contains("Quit") && foot(&term).contains("Tab Command line"));
    // In a window too narrow for them, the foot says their keys.
    let narrow = self::drawn(&term, 100, 30);
    assert!(
        line_with(&narrow, "Dark").contains("Auto") && !line_with(&narrow, "Dark").contains("Settings"),
        "{narrow}"
    );
    assert!(foot_in(&term, 100, 30).contains(", Settings") && foot_in(&term, 100, 30).contains("q Quit"), "{narrow}");
    // Where they do not fit on one line the foot has two, and no key is left unsaid.
    let small = foot_in(&term, 64, 18);
    assert!(
        ["Enter Start another", "a arguments", "Tab Command line", "S Stop all", "q Quit"]
            .iter()
            .all(|key| small.contains(key)),
        "{small}"
    );
    assert!(self::drawn(&term, 64, 18).contains("1 program is running"));
    close(term);
}

/// The program itself: `--term` is among what it says it takes, and where there is no terminal
/// to draw on it says so and ends, with nothing served and nothing left behind.
#[test]
fn the_program_takes_term_and_needs_a_terminal_for_it() {
    use std::process::{Command, Stdio};
    let program = env!("CARGO_BIN_EXE_triq-serve");
    let said = Command::new(program).arg("--help").output().expect("run it");
    assert!(String::from_utf8_lossy(&said.stdout).lines().any(|line| line.starts_with("  --term ")), "{said:?}");
    // Its settings and records are looked for in a folder of the test's own.
    let home = folder("program", "home");
    let mut asked = Command::new(program);
    asked.arg("--term").env("XDG_CONFIG_HOME", &home).env("TRIQ_FOLDERS", home.join("folders"));
    let mut run = asked.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("start it");
    let deadline = Instant::now() + Duration::from_secs(10);
    while run.try_wait().expect("look at it").is_none() {
        if Instant::now() > deadline {
            run.kill().expect("end it");
            panic!("with no terminal, it runs on");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let ended = run.wait_with_output().expect("what it said");
    let wrong = String::from_utf8_lossy(&ended.stderr);
    assert!(!ended.status.success() && wrong.contains("--term needs a terminal"), "{wrong}");
}
