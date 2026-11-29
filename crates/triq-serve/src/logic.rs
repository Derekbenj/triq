//! What an interface works out from what it is told: the page's `assets/logic.js`, in Rust, for
//! the terminal. One function here for each there, by the same name and with the same answers,
//! which `tests/logic.rs` and `tests/logic.test.mjs` hold them to; so that a person finds the
//! page and the terminal doing the same. Nothing here touches a screen.
use regex_lite::Regex;
use serde::Deserialize;
use serde_json::{Value, json};

/// A program that was started, as the state tells of it. A command of the tool that was typed
/// is told the same way.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Started {
    pub id: u64,
    pub program: String,
    pub told: Vec<String>,
    pub pid: u32,
    /// The runtime it is, once it is one, and how many nodes that has.
    pub runtime: Option<String>,
    pub nodes: Option<u64>,
    pub seconds: u64,
    pub stopping: bool,
    /// How it ended, if it has.
    pub ended: Option<String>,
    pub failed: bool,
    pub printed: Vec<String>,
    /// The file it prints into.
    pub log: Option<String>,
    /// Whether a triq-serve before this one started it, and left it running.
    pub adopted: bool,
}

/// A runtime, as the state tells of it: little, enough to know it by and to shut it down.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Home {
    pub runtime: String,
    pub pid: u32,
    pub nodes: u64,
    /// The number of the program started here that it is, if it is one.
    pub started: Option<u64>,
}

/// Whether a name has every word that was typed in it.
pub fn found(search: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| name.contains(word))
}

/// A program is of the family its name begins with: algorithm-sensors is of the family
/// algorithm. One whose name is a single word is of none.
pub fn family(name: &str) -> &str {
    name.split_once('-').map_or("", |(family, _)| family)
}

/// The programs of one family.
#[derive(Debug, Clone, PartialEq)]
pub struct Family {
    pub family: String,
    pub programs: Vec<String>,
}

/// The programs that have what was typed in their names, family by family, those of no family
/// first. With a family given, only that one: the empty name is the family of those with none.
pub fn families(programs: &[String], search: &str, of: Option<&str>) -> Vec<Family> {
    let mut listed: Vec<Family> = Vec::new();
    for name in programs.iter().filter(|name| found(search, name) && of.is_none_or(|of| family(name) == of)) {
        match listed.iter_mut().find(|each| each.family == family(name)) {
            Some(known) => known.programs.push(name.clone()),
            None => listed.push(Family { family: family(name).to_owned(), programs: vec![name.clone()] }),
        }
    }
    listed.sort_by(|one, other| one.family.cmp(&other.family));
    listed
}

/// Those of a program that were started and still run.
pub fn running<'a>(started: &'a [Started], program: &str) -> Vec<&'a Started> {
    started.iter().filter(|each| each.program == program && each.ended.is_none()).collect()
}

/// A word as it is typed for a terminal to take it whole: as it is, if nothing in it would
/// end it; in quotes, if something would; and if it has such a quote itself, with a backslash
/// before each letter that would.
fn quoted(word: &str) -> String {
    let ends = |letter: char| letter.is_whitespace() || matches!(letter, '\'' | '"' | '\\');
    if !word.is_empty() && !word.chars().any(ends) {
        return word.to_owned();
    }
    if !word.contains('\'') {
        return format!("'{word}'");
    }
    word.chars().flat_map(|letter| ends(letter).then_some('\\').into_iter().chain([letter])).collect()
}

/// What a program was told, as a line that tells it the same again.
pub fn line(told: &[String]) -> String {
    told.iter().map(|word| quoted(word)).collect::<Vec<_>>().join(" ")
}

/// What a program was told before, the newest first and each once: to be told it again.
pub fn earlier(started: &[Started], program: &str) -> Vec<String> {
    let mut told: Vec<String> = Vec::new();
    for each in started.iter().rev().filter(|each| each.program == program && !each.told.is_empty()) {
        if !told.contains(&line(&each.told)) {
            told.push(line(&each.told));
        }
    }
    told
}

/// What one more of a program is told, while others of it run: what the last of them was told.
/// If they are runtimes it is given a name as well, since two runtimes cannot have one name:
/// the name of the first, with the first number that leaves it free. `option` is whether the
/// program says it takes its runtime's name after `--runtime`.
pub fn another(program: &str, started: &[Started], runtimes: &[Home], option: bool) -> String {
    let runs = running(started, program);
    let Some(last) = runs.last() else { return String::new() };
    match runs.iter().find_map(|each| each.runtime.as_deref()) {
        Some(first) => named(&last.told, &free(first, runtimes), option),
        None => line(&last.told),
    }
}

/// A name that no runtime has: the one given without the number it may end in, or that with the
/// first number, from 2, that leaves it free.
pub fn free(name: &str, runtimes: &[Home]) -> String {
    let taken = |name: &str| runtimes.iter().any(|each| each.runtime == name);
    let stem = match name.trim_end_matches(|letter: char| letter.is_ascii_digit()) {
        "" => name,
        stem => stem,
    };
    let numbered = (2..).map(|number| format!("{stem}{number}"));
    std::iter::once(stem.to_owned()).chain(numbered).find(|unused| !taken(unused)).expect("a number that is free")
}

/// What a program is told, with a name for its runtime. One that was told its name after
/// `--runtime` has the new one there. Another has it in front: after that word, if the program
/// says it takes its name so (`option`), and else alone, where a program of triq takes a name
/// that stands alone. A name that stood alone in front before gives its place to it.
pub fn named(told: &[String], name: &str, option: bool) -> String {
    let name = name.to_owned();
    if let Some(said) = told.iter().position(|word| word == "--runtime") {
        let after = told.iter().skip(said + 2).cloned();
        return line(&told[..=said].iter().cloned().chain([name]).chain(after).collect::<Vec<_>>());
    }
    let rest = if told.first().is_some_and(|first| !first.starts_with('-')) { &told[1..] } else { told };
    let front = option.then(|| "--runtime".to_owned());
    line(&front.into_iter().chain([name]).chain(rest.iter().cloned()).collect::<Vec<_>>())
}

/// What is typed for a program, with one more option at its end and room for what the option
/// takes. One that is there already is not put there again.
pub fn added(typed: &str, option: &str) -> String {
    if typed.split_whitespace().any(|word| word == option) {
        return typed.to_owned();
    }
    format!("{} {option} ", typed.trim_end()).trim_start().to_owned()
}

/// The name one that was started found taken, if that is what it ended of: triq says so in
/// these words, which a program that returns the error from its main prints inside quotes.
pub fn clash(one: &Started) -> Option<String> {
    if !one.failed {
        return None;
    }
    let printed = one.printed.join("\n");
    printed.match_indices("a runtime named ").find_map(|(at, begins)| {
        let rest = &printed[at + begins.len()..];
        let rest = rest.strip_prefix('\\').unwrap_or(rest).strip_prefix('"')?;
        let name: String = rest.chars().take_while(|letter| !matches!(letter, '"' | '\\')).collect();
        let rest = &rest[name.len()..];
        let rest = rest.strip_prefix('\\').unwrap_or(rest).strip_prefix('"')?;
        (!name.is_empty() && rest.starts_with(" is already running")).then_some(name)
    })
}

/// What one that was started is doing, in words.
pub fn doing(one: &Started) -> String {
    match (&one.ended, one.stopping, &one.runtime) {
        (Some(ended), ..) => ended.clone(),
        (None, true, _) => "stopping".to_owned(),
        (None, false, None) => "running".to_owned(),
        (None, false, Some(runtime)) => {
            let nodes = one.nodes.unwrap_or(0);
            format!("running as {runtime}, {nodes} {}", if nodes == 1 { "node" } else { "nodes" })
        }
    }
}

/// For how long, in the largest units that say it.
pub fn age(seconds: u64) -> String {
    let minutes = seconds / 60;
    match (seconds < 60, minutes < 60, minutes % 60) {
        (true, ..) => format!("{seconds} s"),
        (_, true, _) => format!("{minutes} min"),
        (_, _, 0) => format!("{} h", minutes / 60),
        (_, _, rest) => format!("{} h {rest} min", minutes / 60),
    }
}

/// The runtimes that no program started here is: they were started elsewhere.
pub fn others(runtimes: &[Home]) -> Vec<&Home> {
    runtimes.iter().filter(|each| each.started.is_none()).collect()
}

/// A command of the tool: its name, what it takes, and what it is for, as the tool says them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Known {
    pub command: String,
    pub takes: String,
    pub about: String,
}

/// What the tool can be told, read from what it says when it is asked: each line that begins
/// with its name is a command, with what it takes, and after two spaces or more what it is for.
pub fn commands(usage: &str) -> Vec<Known> {
    let of = |line: &str| {
        let rest =
            line.strip_prefix("  triq ").filter(|rest| rest.starts_with(|letter: char| letter.is_ascii_lowercase()))?;
        let (command, rest) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let (takes, about) = match rest.find("  ") {
            Some(gap) => (&rest[..gap], &rest[gap..]),
            None => (rest, ""),
        };
        Some(Known { command: command.to_owned(), takes: takes.trim().to_owned(), about: about.trim().to_owned() })
    };
    usage.lines().filter_map(of).collect()
}

/// The words of a line as far as it is typed, without the tool's name: the last is the one
/// being typed, and is empty after a space.
fn typed_words(line: &str) -> Vec<&str> {
    let line = line.trim_start();
    let after = line.strip_prefix("triq").filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace));
    let line = after.map_or(line, str::trim_start);
    let mut words: Vec<&str> = line.split_whitespace().collect();
    if line.is_empty() || line.ends_with(char::is_whitespace) {
        words.push("");
    }
    words
}

/// What the tool takes for the command that is being typed, to be shown under the line. While
/// the command's own name is being typed, that is the one command it can still become.
pub fn hint(line: &str, known: &[Known]) -> Option<String> {
    let typed = typed_words(line);
    let (first, more) = (typed[0], typed.len() > 1);
    let becomes =
        |each: &&Known| if more { each.command == first } else { !first.is_empty() && each.command.starts_with(first) };
    let mut becomes = known.iter().filter(becomes);
    let (Some(Known { command, takes, about }), None) = (becomes.next(), becomes.next()) else { return None };
    Some(if takes.is_empty() { format!("triq {command}: {about}") } else { format!("triq {command} {takes}") })
}

/// The members of a list in what a runtime reports of itself.
fn list<'a>(of: &'a Value, name: &str) -> impl Iterator<Item = &'a Value> {
    of[name].as_array().into_iter().flatten()
}

fn text<'a>(of: &'a Value, name: &str) -> &'a str {
    of[name].as_str().unwrap_or_default()
}

/// The kinds there are on the machine, each once: those that are offered, and those of its nodes.
fn kinds(machine: &[Value]) -> Vec<String> {
    let all = machine.iter().flat_map(|each| list(each, "factories").chain(list(each, "nodes")));
    let mut kinds: Vec<String> = all.map(|of| text(of, "kind").to_owned()).filter(|kind| !kind.is_empty()).collect();
    kinds.sort();
    kinds.dedup();
    kinds
}

/// The names that can stand where the last word of a line is being typed, in the order they are
/// offered in: a command or a program, or what the command takes in that place, from the machine.
pub fn offers(line: &str, known: &[String], programs: &[String], machine: &[Value]) -> Vec<String> {
    let typed = typed_words(line);
    let (command, place, piece) = (typed[0], typed.len() - 1, typed[typed.len() - 1]);
    let word = |at: usize| typed.get(at).copied().unwrap_or_default();
    let home = machine.iter().find(|each| text(each, "runtime") == word(1));
    let runtimes = || machine.iter().map(|each| text(each, "runtime").to_owned()).collect::<Vec<_>>();
    let named = |each: &Value, node: &Value| format!("{}/{}", text(each, "runtime"), text(node, "name"));
    let nodes =
        || machine.iter().flat_map(|each| list(each, "nodes").map(|node| named(each, node))).collect::<Vec<_>>();
    let outputs = || machine.iter().flat_map(|each| list(each, "nodes")).flat_map(|node| list(node, "outputs"));
    let from = outputs().find(|output| text(output, "service") == word(1));
    // An input is offered to an output that sends what it takes.
    let inputs = || {
        let of = |each: &Value, node: &Value| {
            let takes = |input: &&Value| from.is_none_or(|from| input["port"]["message"] == from["port"]["message"]);
            let name = |input: &Value| format!("{}/{}", named(each, node), text(&input["port"], "name"));
            list(node, "inputs").filter(takes).map(name).collect::<Vec<_>>()
        };
        machine.iter().flat_map(|each| list(each, "nodes").flat_map(|node| of(each, node))).collect::<Vec<_>>()
    };
    let of = |home: Option<&Value>, what: &str, name: &str| -> Vec<String> {
        home.into_iter().flat_map(|home| list(home, what)).map(|each| text(each, name).to_owned()).collect()
    };
    let names: Vec<String> = match (command, place) {
        (_, 0) => known.iter().chain(programs).cloned().collect(),
        ("spawn", 1) | ("shutdown", 1) => runtimes(),
        ("spawn", 2) => of(home, "factories", "kind"),
        ("spawn", _) if word(place - 1) == "--pool" => of(home, "pools", "name"),
        ("spawn", _) if place > 3 && piece.starts_with('-') => vec!["--pool".to_owned(), "--params".to_owned()],
        ("connect" | "disconnect" | "fields", 1) => {
            outputs().map(|output| text(output, "service").to_owned()).collect()
        }
        ("connect" | "disconnect", 2) => inputs(),
        ("set" | "change" | "group" | "pause" | "resume" | "remove", 1) => nodes(),
        ("list" | "watch", 1) => vec!["--filter".to_owned()],
        ("json", 1) => vec!["--kind".to_owned()],
        ("json", 2) if word(1) == "--kind" => kinds(machine),
        _ => Vec::new(),
    };
    names.into_iter().filter(|name| name.starts_with(piece) && name != piece).collect()
}

/// A line with an offer taken: it stands where the last word was being typed, with a space
/// after it for the next.
pub fn completed(line: &str, offer: &str) -> String {
    let piece = typed_words(line).pop().unwrap_or_default();
    format!("{}{offer} ", &line[..line.len() - piece.len()])
}

/// The kind that a line asks the machine's JSON of, as `json --kind imu` does. None for `json`
/// alone, which is all of it, and for any other line.
pub fn kind_in(typed: &str) -> Option<String> {
    match typed.split_whitespace().collect::<Vec<_>>()[..] {
        ["json", "--kind", kind] if typed == typed.trim() => Some(kind.to_owned()),
        _ => None,
    }
}

/// What the tool prints for `json --kind`: each runtime with its nodes of that kind and the
/// factory that makes them, and without its others. One that has nothing of the kind is left out.
pub fn of_kind(machine: &[Value], kind: &str) -> Vec<Value> {
    let narrowed = machine.iter().filter_map(|each| {
        let of = |what: &str| list(each, what).filter(|of| text(of, "kind") == kind).cloned().collect::<Vec<_>>();
        let (factories, nodes) = (of("factories"), of("nodes"));
        let mut each = (!(factories.is_empty() && nodes.is_empty())).then(|| each.clone())?;
        (each["factories"], each["nodes"]) = (json!(factories), json!(nodes));
        Some(each)
    });
    narrowed.collect()
}

/// The pattern that a line narrows the list by, as `watch --filter alpha` does: as it is typed,
/// or in the quotes a terminal needs around one that has more than letters in it. None for
/// `list` and `watch` alone, which are all of it, and for any other line.
pub fn filter_in(typed: &str) -> Option<String> {
    // What comes after the space that ends a word: nothing does where there is no space.
    fn spaced(rest: &str) -> Option<&str> {
        Some(rest.strip_prefix(char::is_whitespace)?.trim_start())
    }
    let told = typed.strip_prefix("list").or_else(|| typed.strip_prefix("watch"))?;
    let pattern = spaced(spaced(told)?.strip_prefix("--filter")?)?;
    let within =
        |quote: char| pattern.strip_prefix(quote)?.strip_suffix(quote).filter(|inside| !inside.contains(quote));
    let bare = || Some(pattern).filter(|pattern| !pattern.is_empty() && !pattern.contains(char::is_whitespace));
    within('\'').or_else(|| within('"')).or_else(bare).map(str::to_owned)
}

/// What the tool prints for `list --filter`: the nodes that a pattern is found in, which is a
/// regular expression: in the name, written runtime/node, in the kind, or in the group. Each
/// runtime that has such a node, with those alone and without the kinds it offers. What is no
/// pattern is said to be none.
pub fn matching(machine: &[Value], pattern: &str) -> Result<Vec<Value>, String> {
    let found =
        Regex::new(pattern).map_err(|error| format!("{pattern:?} is not a pattern that can be looked for: {error}"))?;
    let has = |home: &Value, node: &Value| {
        let name = format!("{}/{}", text(home, "runtime"), text(node, "name"));
        [name.as_str(), text(node, "kind"), text(node, "group")].into_iter().any(|said| found.is_match(said))
    };
    let narrowed = machine.iter().filter_map(|home| {
        let nodes: Vec<&Value> = list(home, "nodes").filter(|node| has(home, node)).collect();
        let mut home = (!nodes.is_empty()).then(|| home.clone())?;
        (home["factories"], home["nodes"]) = (json!([]), json!(nodes));
        Some(home)
    });
    Ok(narrowed.collect())
}

/// How fast samples pass through a port, by its name as runtime/node/port, as the tool writes
/// it: `120/s`, and with two decimals under one a second, `0.33/s`. A port whose next sample is
/// late says after it for how many whole seconds nothing came: `0.33/s (0 for 5 s)`. Nothing
/// for a port that has no rate yet.
pub fn rate(rates: &Value, port: &str) -> String {
    let Some(passing) = rates[port]["per_second"].as_f64() else { return String::new() };
    let decimals = if passing >= 10.0 || passing == 0.0 {
        0
    } else if passing >= 1.0 {
        1
    } else {
        2
    };
    match rates[port]["silent"].as_f64() {
        Some(silent) if silent >= 1.0 => format!("{passing:.decimals$}/s (0 for {} s)", silent as u64),
        _ => format!("{passing:.decimals$}/s"),
    }
}

/// A number inside what an output sends, as `triq fields` prints it.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Which part of what is sent it is in: the message, or its header.
    pub part: String,
    /// How it is stored.
    pub kind: String,
    /// The byte it begins at.
    pub at: u64,
    pub name: String,
}

/// What `triq fields` printed, as rows: which part of what is sent a number is in, how it is
/// stored, where it begins, and its name. None if what was printed is something else.
pub fn fields_of(printed: &[String]) -> Option<Vec<Field>> {
    let row = |line: &String| {
        let mut words = line.split_whitespace();
        let (part, kind) = (words.next().filter(|part| matches!(*part, "message" | "header"))?, words.next()?);
        let at = (words.next()? == "at" && words.next()? == "byte").then(|| words.next()?.parse().ok())??;
        let name = words.collect::<Vec<_>>().join(" ");
        (!name.is_empty()).then(|| Field { part: part.to_owned(), kind: kind.to_owned(), at, name })
    };
    let rows: Option<Vec<Field>> = printed.iter().map(row).collect();
    rows.filter(|rows| !rows.is_empty())
}

/// What the tool printed, as it is worth reading: without its own name in front of what went
/// wrong, and without all it can be told, which it prints after a command it does not know.
pub fn said(printed: &[String]) -> Vec<String> {
    let usage = printed.iter().position(|line| line == "usage:").unwrap_or(printed.len());
    printed[..usage].iter().map(|line| line.strip_prefix("triq: ").unwrap_or(line).to_owned()).collect()
}

/// How a node stands, in a word: a runtime says `Running`, `Paused`, or `Stopped` with why.
pub fn standing(node: &Value) -> String {
    node["state"].as_str().map_or("stopped".to_owned(), str::to_lowercase)
}

/// The cheat sheet: what each command of the tool is for, and which go together.
const SHEET: [(&str, &[(&str, &str)]); 7] = [
    (
        "Look",
        &[
            (
                "list",
                "Every runtime, the kinds of node it offers, and its nodes, each with its ports and how fast samples pass through them. With --filter, only the nodes a pattern is found in: in the name, written runtime/node, in the kind or in the group.",
            ),
            ("watch", "The list, kept up to date until something else is typed. It takes --filter as the list does."),
            (
                "json",
                "The same as JSON, as a program would read it: all of it, or with --kind what is of one kind, its nodes and the factory that makes them.",
            ),
            ("fields", "The numbers inside what an output sends, each by its name."),
        ],
    ),
    (
        "Make and remove",
        &[
            ("spawn", "Make a node of a kind that the runtime offers. Its settings are JSON, in quotes."),
            ("remove", "Take a node away."),
        ],
    ),
    (
        "Wire",
        &[
            ("connect", "Have an input hear an output. Both must carry the same message."),
            ("disconnect", "Cut that wire."),
        ],
    ),
    (
        "Change",
        &[
            ("change", "Change the settings named, and leave the others."),
            ("set", "Give a node all of its settings anew: one that is left out is its default again."),
            ("group", "Put a node in a group, or with no name in none."),
            ("pause", "Keep a node from running."),
            ("resume", "Let it run again."),
        ],
    ),
    ("Stop", &[("shutdown", "Ask a runtime to shut down, and its program with it.")]),
    (
        "Mend",
        &[(
            "mend",
            "Clear away what programs left unfinished as they ended: a service that one of them was making or removing, for which a runtime of that name does not start. What a running program holds is left as it is.",
        )],
    ),
    (
        "Programs",
        &[
            ("register", "Have the programs of a folder found from now on, with nothing on the PATH."),
            ("unregister", "Take a folder out of those again."),
        ],
    ),
];

/// A line to try for a command: made of the names on the machine where there are some, so that
/// it can be run as it is, and of names that say what goes where if there are none.
fn example(command: &str, machine: &[Value]) -> String {
    let named = |each: &Value, node: &Value| format!("{}/{}", text(each, "runtime"), text(node, "name"));
    let nodes: Vec<(String, &Value)> =
        machine.iter().flat_map(|each| list(each, "nodes").map(move |node| (named(each, node), node))).collect();
    let outputs: Vec<&Value> = nodes.iter().flat_map(|(_, node)| list(node, "outputs")).collect();
    let inputs: Vec<(String, &Value)> = nodes
        .iter()
        .flat_map(|(name, node)| {
            list(node, "inputs").map(move |input| (format!("{name}/{}", text(&input["port"], "name")), input))
        })
        .collect();
    let node = nodes.first().map_or("robot/filter", |(name, _)| name.as_str());
    let offers = machine.iter().find(|home| list(home, "factories").next().is_some());
    // A wire that could be made: an output, and an input that takes what it sends. And one that is there.
    let takes = |input: &Value, output: &Value| input["port"]["message"] == output["port"]["message"];
    let pair = outputs.iter().find_map(|output| {
        let input = inputs.iter().find(|(_, input)| takes(input, output))?;
        Some(format!("{} {}", text(output, "service"), input.0))
    });
    let wired = inputs
        .iter()
        .find_map(|(name, input)| Some(format!("{} {name}", text(list(input, "sources").next()?, "output"))));
    let setting = nodes.first().and_then(|(_, node)| node["params"].as_object()?.iter().next());
    let setting = setting.map_or(json!({ "alpha": 0.1 }), |(name, value)| json!({ name: value }));
    let or = |found: Option<String>| found.unwrap_or_else(|| "robot/imu/pose desk/viewer/pose".to_owned());
    match command {
        "json" => kinds(machine).first().map_or("json".to_owned(), |kind| format!("json --kind {kind}")),
        "fields" => format!("fields {}", outputs.first().map_or("robot/imu/pose", |output| text(output, "service"))),
        "spawn" => match offers {
            Some(home) => {
                let kind = text(list(home, "factories").next().expect("a factory"), "kind");
                format!("spawn {} {kind} {kind}1", text(home, "runtime"))
            }
            None => "spawn robot filter filter1 --params '{\"alpha\": 0.5}'".to_owned(),
        },
        "remove" | "pause" | "resume" => format!("{command} {node}"),
        "connect" => format!("connect {}", or(pair)),
        "disconnect" => format!("disconnect {}", or(wired.or(pair))),
        "change" | "set" => format!("{command} {node} '{setting}'"),
        "group" => format!("group {node} sensing"),
        "shutdown" => format!("shutdown {}", machine.first().map_or("robot", |home| text(home, "runtime"))),
        "register" | "unregister" => format!("{command} ~/robot/target/release"),
        _ => command.to_owned(),
    }
}

/// A command on the cheat sheet: what it takes as the tool says it, what it is for in a
/// sentence, and a line to try.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub command: String,
    pub takes: String,
    pub about: String,
    pub example: String,
}

/// The commands on the cheat sheet that go together, under what they are for.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub title: String,
    pub entries: Vec<Entry>,
}

/// The cheat sheet: the commands the tool has, by what they are for, each with what it takes,
/// a sentence, and a line to try. A program is listed with the commands that are about
/// programs, by its name; and a command of a newer tool, which this has no words for, is
/// listed last with the tool's own.
pub fn sheet(known: &[Known], machine: &[Value], programs: &[String]) -> Vec<Part> {
    let entry = |each: &Known, about: &str| Entry {
        command: each.command.clone(),
        takes: each.takes.clone(),
        about: about.to_owned(),
        example: example(&each.command, machine),
    };
    let words = |command: &str| SHEET.iter().flat_map(|(_, about)| about.iter()).find(|(of, _)| *of == command);
    let mut parts: Vec<Part> = SHEET
        .iter()
        .map(|(title, about)| {
            let said = |each: &&Known| about.iter().any(|(of, _)| *of == each.command);
            let entries = known.iter().filter(said).map(|each| entry(each, words(&each.command).expect("its words").1));
            Part { title: (*title).to_owned(), entries: entries.collect() }
        })
        .collect();
    if let Some(first) = programs.first() {
        let about = "A program is started by its name, as its button starts it, with what is typed after the name.";
        let program = Entry {
            command: "<program>".into(),
            takes: "[arguments]".into(),
            about: about.into(),
            example: first.clone(),
        };
        parts.iter_mut().find(|part| part.title == "Programs").expect("that part").entries.insert(0, program);
    }
    let more = known.iter().filter(|each| words(&each.command).is_none()).map(|each| entry(each, &each.about));
    parts.push(Part { title: "More".to_owned(), entries: more.collect() });
    parts.retain(|part| !part.entries.is_empty());
    parts
}

/// How it is shown, for what was chosen and whether the system is set light: dark or light as
/// chosen, as the system is when that was left to it, and dark when nothing was chosen.
pub fn shown(chosen: &str, system_light: bool) -> &'static str {
    if chosen == "light" || (chosen == "auto" && system_light) { "light" } else { "dark" }
}

/// What was pasted, as the lines to run one after another: without the empty ones, without
/// those that are a remark, which begin with #, and without the $ that a line copied from a
/// terminal may begin with.
pub fn batch(pasted: &str) -> Vec<String> {
    let line = |line: &str| {
        let line = line.trim();
        let copied = line.strip_prefix('$').filter(|rest| rest.starts_with(char::is_whitespace));
        copied.map_or(line, str::trim_start).to_owned()
    };
    pasted.lines().map(line).filter(|line| !line.is_empty() && !line.starts_with('#')).collect()
}

/// The folders that are registered, and the file that lists them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Registered {
    pub file: String,
    pub folders: Vec<String>,
}

/// The folders that are registered for programs to be looked for in, and the file that lists
/// them, read from what the tool says when asked what it can be told: it ends with them.
pub fn registered(usage: &str) -> Registered {
    let lines: Vec<&str> = usage.lines().collect();
    let file = |line: &&str| {
        let file =
            line.strip_prefix("folders registered in ").or_else(|| line.strip_prefix("no folder is registered in "))?;
        Some(file.strip_suffix(':').unwrap_or(file).to_owned())
    };
    let Some((at, file)) = lines.iter().enumerate().find_map(|(at, line)| Some((at, file(line)?))) else {
        return Registered::default();
    };
    let listed = lines[at + 1..].iter().filter(|line| line.starts_with("  "));
    Registered { file, folders: listed.map(|line| line.trim().to_owned()).collect() }
}

/// Whether one that was started is shown, for what was typed to find some and the family that
/// was chosen: it has every word typed in its program's name, in what it was started with, in
/// the name of the runtime it is, or in what it is doing; and is of that family, if one was
/// chosen.
pub fn shows(one: &Started, search: &str, of: Option<&str>) -> bool {
    let said =
        format!("{} {} {} {}", one.program, one.told.join(" "), one.runtime.as_deref().unwrap_or_default(), doing(one));
    of.is_none_or(|of| family(&one.program) == of) && found(search, &said)
}

/// The options a program says it takes, picked out of what it says: each word that begins with
/// two dashes, once, in the order they are first written in. Not the one that asks for this.
pub fn options(takes: &str) -> Vec<String> {
    let (mut named, mut rest): (Vec<String>, &str) = (Vec::new(), takes);
    while let Some(at) = rest.find("--") {
        let word = &rest[at + 2..];
        let long = word.find(|letter: char| !(letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-'));
        let name = &word[..long.unwrap_or(word.len())];
        // Two dashes that no small letter follows begin no option: the next is looked for a letter on.
        if !name.starts_with(|letter: char| letter.is_ascii_lowercase()) {
            rest = &rest[at + 1..];
            continue;
        }
        let option = format!("--{name}");
        if option != "--help" && !named.contains(&option) {
            named.push(option);
        }
        rest = &word[name.len()..];
    }
    named
}
