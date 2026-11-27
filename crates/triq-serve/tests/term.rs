//! `triq serve --term`: the application the page is the face of, with a terminal for its face.
//! It is handled here as a person would handle it, by keys, and looked at as it is drawn, on a
//! terminal that is none: the programs are scripts of the test's own, in folders of their own.
#![cfg(unix)]
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use triq_serve::feed::Feed;
use triq_serve::programs::Programs;
use triq_serve::records::Records;
use triq_serve::site::Site;
use triq_serve::term::Term;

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
    let mut term = Term::new(site);
    term.tick();
    term
}

/// The terminal as it is drawn, line by line, in a window of that many letters and lines.
fn drawn(term: &Term, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("a terminal that is none");
    terminal.draw(|frame| term.draw(frame)).expect("draw it");
    let buffer = terminal.backend().buffer();
    let line = |y: u16| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>().trim_end().to_owned();
    (0..height).map(line).collect::<Vec<_>>().join("\n")
}

fn seen(term: &Term) -> String {
    drawn(term, 130, 44)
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

/// What is drawn as running words: without the edges of a window in front, and with the words
/// that were folded onto a next line following those before them.
fn flowed(seen: &str) -> String {
    let words = seen.lines().flat_map(|line| line.split_whitespace()).filter(|word| *word != "│");
    words.collect::<Vec<_>>().join(" ")
}

/// The line at the foot, which says the keys for what is selected.
fn foot(seen: &str) -> String {
    seen.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or_default().to_owned()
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
    // For a human to look at: `TRIQ_TERM_PICTURE=1 cargo test -p triq-serve --test term -- --nocapture`.
    if std::env::var_os("TRIQ_TERM_PICTURE").is_some() {
        eprintln!("{first}");
    }
    // What the page says, where the page says it: the top, the counts, the two it shows, and
    // the programs family by family.
    for words in [
        "ON THIS MACHINE",
        "Nothing is running",
        "00 running, started here",
        "02 programs to start",
        "Programs",
        "Command line",
        "RUNNING",
        "Nothing was started yet. Pick a program below, or type its name on the command line",
        "START A PROGRAM",
        "TRIQ",
        "STACK",
    ] {
        assert!(first.contains(words), "nothing says {words:?}:\n{first}");
    }
    assert!(line_with(&first, "talker").contains("Start") && line_with(&first, "flyer").contains("Start"));
    // The keys for what is selected are said at the foot: the first program is, and Enter starts it.
    assert!(foot(&first).contains("Enter Start") && foot(&first).contains("a arguments"), "{}", foot(&first));

    press(&mut term, KeyCode::Enter);
    assert!(
        until(&mut term, |seen| seen.contains("1 program is running") && seen.contains("told:")),
        "{}",
        seen(&term)
    );
    let one = seen(&term);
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
    assert!(seen(&term).contains("started with loud --twice"));

    // What was started is above the programs, the newest first. Home goes to it; s stops it.
    press(&mut term, KeyCode::Esc);
    press(&mut term, KeyCode::Home);
    let chosen = seen(&term);
    assert!(foot(&chosen).contains("s Stop") && foot(&chosen).contains("e expand"), "{chosen}");
    letter(&mut term, 's');
    assert!(
        until(&mut term, |seen| seen.contains("1 program is running") && seen.contains("stopped · after")),
        "{}",
        seen(&term)
    );
    // One that has ended is started again as it was, or cleared away.
    let ended = seen(&term);
    assert!(["r Start again", "a With arguments", "c Clear"].iter().all(|key| foot(&ended).contains(key)), "{ended}");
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
    let of = |seen: &str| line_with(seen, "START A PROGRAM");
    letter(&mut term, 'f');
    let triq = seen(&term);
    assert!(of(&triq).contains("family: triq") && triq.contains("talker") && !triq.contains("flyer"), "{triq}");
    letter(&mut term, 'f');
    let stack = seen(&term);
    assert!(of(&stack).contains("family: stack") && stack.contains("flyer") && !stack.contains("talker"), "{stack}");
    letter(&mut term, 'f');
    assert!(of(&seen(&term)).contains("family: every family"));
    letter(&mut term, 'S');
    assert!(until(&mut term, |seen| seen.contains("Nothing is running")));
}

/// The colour of the ground it is drawn on.
fn ground(term: &Term) -> ratatui::style::Color {
    let mut terminal = Terminal::new(TestBackend::new(130, 44)).expect("a terminal that is none");
    terminal.draw(|frame| term.draw(frame)).expect("draw it");
    terminal.backend().buffer()[(0, 20)].bg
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
    // In the page's words, and with its three answers.
    let about = "One program that was started here is running. It does not depend on triq serve: stop it with it, or leave it running, and the next triq serve finds it again.";
    assert!(flowed(&asked).contains(about) && asked.contains("Esc Stay"), "{asked}");
    let answers = line_with(&asked, "Stay");
    assert!(answers.contains("Stop it and quit") && answers.contains("Leave it running"), "{answers}");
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
fn it_is_shown_dark_or_light_or_as_the_terminal_is_and_that_is_remembered() {
    use ratatui::style::Color;
    let (dark, light) = (Color::Rgb(0x11, 0x11, 0x1b), Color::Rgb(0xf6, 0xf5, 0xfb));
    let mut term = term("theme", Vec::new());
    assert_eq!(ground(&term), dark);
    // t goes from one to the next: the one that is chosen is raised at the top, as on the page.
    letter(&mut term, 't');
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
    assert!(!seen(&term).contains("line 55 of sixty") && foot(&seen(&term)).contains("o what it printed"));
    letter(&mut term, 'o');
    let open = seen(&term);
    assert!(open.contains("line 52 of sixty") && !open.contains("line 51 of sixty"), "{open}");
    assert!(foot(&open).contains("o hide what it printed"));
    letter(&mut term, 'o');
    assert!(!seen(&term).contains("line 55 of sixty"));

    // e puts it in a window in front of everything: more of it, and where all of it is.
    letter(&mut term, 'e');
    let large = seen(&term);
    for words in [
        "WHAT IT PRINTED",
        "TALKER",
        "started with no arguments",
        "line 59 of sixty",
        "line 30 of sixty",
        "Its last lines. All of it is in",
        "Collapse",
    ] {
        assert!(large.contains(words), "nothing says {words:?}:\n{large}");
    }
    assert!(!large.contains("START A PROGRAM") && !large.contains("line 0 of sixty"), "{large}");
    // It is scrolled back to its beginning, and to its end again.
    press(&mut term, KeyCode::Home);
    let back = seen(&term);
    assert!(back.contains("line 0 of sixty") && !back.contains("line 59 of sixty"), "{back}");
    press(&mut term, KeyCode::End);
    assert!(seen(&term).contains("line 59 of sixty"));
    // Esc collapses it, and the programs are as they were.
    press(&mut term, KeyCode::Esc);
    assert!(seen(&term).contains("START A PROGRAM") && !seen(&term).contains("WHAT IT PRINTED"));
    close(term);
}

#[test]
fn the_command_line_takes_what_would_be_typed_after_triq_and_shows_what_comes_of_it() {
    let mut term = term("line", vec![script("line", "talker", "echo \"told: $*\"\nsleep 30")]);
    letter(&mut term, '2');
    let empty = seen(&term);
    assert!(
        empty.contains("COMMAND LINE") && empty.contains("Type what you would type after triq in a terminal"),
        "{empty}"
    );
    assert!(!empty.contains("START A PROGRAM") && foot(&empty).contains("Enter Run"), "{empty}");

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
    assert!(until(&mut term, |seen| seen.contains("1 program is running") && seen.contains("started with loud")));

    // Several lines pasted at once are asked about, and run one after another.
    letter(&mut term, '2');
    term.paste("# two of them\npause robot/first\n$ triq pause robot/second\n");
    let pasted = seen(&term);
    assert!(pasted.contains("2 lines were pasted.") && foot(&pasted).contains("Enter Run them"), "{pasted}");
    assert!(foot(&pasted).contains("Esc Forget them") && !pasted.contains("asked: pause robot/first"));
    press(&mut term, KeyCode::Enter);
    assert!(until(&mut term, |seen| seen.contains("asked: pause robot/first")
        && seen.contains("asked: pause robot/second")));
    let both = seen(&term);
    let at = |words: &str| both.find(words).unwrap();
    assert!(at("asked: pause robot/second") < at("asked: pause robot/first"), "the newest first:\n{both}");

    // The cheat sheet is in the place of the answers: its lines to try are typed with Enter.
    press(&mut term, KeyCode::BackTab);
    let sheet = seen(&term);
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

#[test]
fn the_settings_register_a_folder_with_the_tool_and_move_the_records() {
    let mut term = term("settings", Vec::new());
    letter(&mut term, ',');
    let settings = seen(&term);
    for words in [
        "SETTINGS",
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
    assert!(!seen(&term).contains("SETTINGS"));
    let site = term.into_site();
    assert_eq!(site.programs.records.folder(), other);
    assert_eq!(triq_serve::records::chosen(&site.choice), Some(other));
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
