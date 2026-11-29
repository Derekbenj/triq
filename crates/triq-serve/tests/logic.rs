//! What the terminal works out from what it is told: `src/logic.rs`, which is the page's
//! `assets/logic.js` in Rust. These are the tests of `tests/logic.test.mjs`, one for one, so
//! that the two interfaces are held to the same answers.
use serde_json::{Value, json};
use triq_serve::logic::*;

/// A program that was started, as the state tells of it.
fn one(id: u64, program: &str, told: &str) -> Started {
    let told = told.split_whitespace().map(str::to_owned).collect();
    Started { id, program: program.to_owned(), told, pid: 100 + id as u32, seconds: 5, ..Started::default() }
}

fn runs_as(mut one: Started, runtime: &str, nodes: u64) -> Started {
    (one.runtime, one.nodes) = (Some(runtime.to_owned()), Some(nodes));
    one
}

fn ended(mut one: Started, how: &str, failed: bool) -> Started {
    (one.ended, one.failed) = (Some(how.to_owned()), failed);
    one
}

fn home(runtime: &str, started: Option<u64>) -> Home {
    Home { runtime: runtime.to_owned(), pid: 1, nodes: 0, started }
}

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|word| (*word).to_owned()).collect()
}

/// What the tool says it can be told, as far as the tests need it.
const USAGE: &str = "usage:
  triq list                                   runtimes, factories, nodes and connections
  triq spawn <runtime> <kind> <name> [--pool <pool>] [--params <json>]
  triq connect <runtime/node/output> <runtime/node/input>
  triq pause <runtime/node>
  triq shutdown <runtime>
  triq mend                                   clear away the services that programs left unfinished as they ended
  triq <program> [what it is told]            run triq-<program>, as triq workbench runs triq-workbench

programs here, each run as triq <its name>:
  workbench";

/// A machine of two runtimes.
fn machine() -> Vec<Value> {
    let carried = |name: &str| json!({ "name": name, "size": 8, "align": 8, "slice": false, "header": "" });
    let output = |runtime: &str, node: &str, port: &str, message: &str| json!({ "port": { "name": port, "message": carried(message) }, "service": format!("{runtime}/{node}/{port}"), "subscribers": 0, "sent": 0 });
    let input =
        |port: &str, message: &str| json!({ "port": { "name": port, "message": carried(message) }, "sources": [] });
    vec![
        json!({ "runtime": "desk", "pid": 2, "pools": [], "factories": [], "nodes": [
            { "name": "viewer", "kind": "", "state": "Paused", "inputs": [input("pose", "Pose"), input("count", "u64")], "outputs": [] },
        ] }),
        json!({ "runtime": "robot", "pid": 1, "pools": [{ "name": "dsp", "threads": 2 }], "factories": [{ "kind": "filter" }, { "kind": "fuser" }], "nodes": [
            { "name": "imu", "kind": "", "state": "Running", "inputs": [], "outputs": [output("robot", "imu", "pose", "Pose"), output("robot", "imu", "ticks", "u64")] },
            { "name": "smoother", "kind": "filter", "state": { "Stopped": "it panicked" }, "inputs": [input("raw", "Pose")], "outputs": [output("robot", "smoother", "smooth", "Pose")] },
        ] }),
    ]
}

#[test]
fn a_program_is_of_the_family_its_name_begins_with_and_the_programs_are_listed_family_by_family() {
    assert_eq!(["algorithm-stereo-depth", "workbench", "stack-quadcopter"].map(family), ["algorithm", "", "stack"]);
    let programs = words(&["algorithm-sensors", "algorithm-stereo-depth", "bench", "stack-quadcopter", "workbench"]);
    let listed = |search: &str, of: Option<&str>| -> Vec<(String, Vec<String>)> {
        families(&programs, search, of).into_iter().map(|each| (each.family, each.programs)).collect()
    };
    let of = |family: &str, programs: &[&str]| (family.to_owned(), words(programs));
    assert_eq!(
        listed("", None),
        [
            of("", &["bench", "workbench"]),
            of("algorithm", &["algorithm-sensors", "algorithm-stereo-depth"]),
            of("stack", &["stack-quadcopter"])
        ]
    );
    // Searched, a family with nothing found in it is not listed.
    assert_eq!(listed("STEREO alg", None), [of("algorithm", &["algorithm-stereo-depth"])]);
    assert_eq!(listed("nothing called this", None), []);
    // One family can be chosen, also that of the programs that have none; the search is within it.
    assert_eq!(listed("", Some("algorithm")), [of("algorithm", &["algorithm-sensors", "algorithm-stereo-depth"])]);
    assert_eq!(listed("", Some("")), [of("", &["bench", "workbench"])]);
    assert_eq!(listed("work", Some("")), [of("", &["workbench"])]);
    assert_eq!(listed("sensors", Some("stack")), []);
    assert!(found("", "anything") && found("quad  STACK", "stack-quadcopter") && !found("quad x", "stack-quadcopter"));
}

#[test]
fn of_a_program_those_that_run_are_counted_and_what_it_was_told_before_is_offered_again() {
    let started = [
        one(1, "bevy", "bevy --fps 120"),
        ended(one(2, "bevy", ""), "stopped", false),
        one(3, "xbox", ""),
        one(4, "bevy", "bevy --fps 120"),
        one(5, "bevy", "two --headless"),
    ];
    assert_eq!(running(&started, "bevy").iter().map(|each| each.id).collect::<Vec<_>>(), [1, 4, 5]);
    assert!(running(&started, "workbench").is_empty());
    // The newest first, each once, and not the times it was told nothing.
    assert_eq!(earlier(&started, "bevy"), ["two --headless", "bevy --fps 120"]);
}

#[test]
fn one_more_of_a_program_that_is_a_runtime_is_told_a_name_that_no_runtime_has() {
    // Nothing of it runs: it is told nothing, and takes the name it takes.
    assert_eq!(another("stack-quadcopter", &[], &[], false), "");
    assert_eq!(another("stack-quadcopter", &[ended(one(1, "stack-quadcopter", ""), "ended", false)], &[], false), "");
    // One runs as a runtime, told nothing: the next is told the name with a number.
    let first = runs_as(one(1, "stack-quadcopter", ""), "quadcopter", 1);
    assert_eq!(
        another("stack-quadcopter", std::slice::from_ref(&first), &[home("quadcopter", Some(1))], false),
        "quadcopter2"
    );
    // A name that is taken, by whatever started it, is passed over; what else the last was told is kept.
    let second = runs_as(one(2, "stack-quadcopter", "quadcopter2 --speed 5"), "quadcopter2", 1);
    let machine = [home("quadcopter", Some(1)), home("quadcopter2", Some(2)), home("quadcopter3", None)];
    let both = [first.clone(), second.clone()];
    assert_eq!(another("stack-quadcopter", &both, &machine, false), "quadcopter4 --speed 5");
    // What it was told that is no name stays where it is, behind the name.
    let fast = runs_as(one(3, "physics-rapier", "--speed 2"), "physics", 1);
    assert_eq!(
        another("physics-rapier", std::slice::from_ref(&fast), &[home("physics", Some(3))], false),
        "physics2 --speed 2"
    );
    // The name it began with is free again: that one.
    assert_eq!(
        another("stack-quadcopter", std::slice::from_ref(&second), &[home("quadcopter2", Some(2))], false),
        "quadcopter --speed 5"
    );
    // One that is no runtime needs no name: the next is told what the last was.
    assert_eq!(another("workbench", &[one(4, "workbench", "")], &[], false), "");
    assert_eq!(another("talker", &[one(5, "talker", "loud --twice")], &[], false), "loud --twice");
    // A program that says it takes its runtime's name after --runtime is told it so, in front,
    // and a name that stood alone before gives its place to it.
    assert_eq!(another("stack-quadcopter", &[first], &[home("quadcopter", Some(1))], true), "--runtime quadcopter2");
    assert_eq!(another("stack-quadcopter", &both, &machine, true), "--runtime quadcopter4 --speed 5");
    assert_eq!(another("physics-rapier", &[fast], &[home("physics", Some(3))], true), "--runtime physics2 --speed 2");
    // One that was told its name after --runtime has the next one's there, where it was.
    let said = runs_as(one(6, "simulator-bevy", "--headless --runtime bevy --fps 30"), "bevy", 1);
    for option in [false, true] {
        let next = another("simulator-bevy", std::slice::from_ref(&said), &[home("bevy", Some(6))], option);
        assert_eq!(next, "--headless --runtime bevy2 --fps 30");
    }
}

#[test]
fn an_option_that_is_chosen_goes_to_the_end_of_what_is_typed_once() {
    assert_eq!(added("", "--fps"), "--fps ");
    assert_eq!(added("--runtime bevy2", "--headless"), "--runtime bevy2 --headless ");
    assert_eq!(added("bevy2  ", "--fps"), "bevy2 --fps ");
    // One that is there already is not put there again.
    assert_eq!(added("--runtime bevy2 --fps 30", "--runtime"), "--runtime bevy2 --fps 30");
    assert_eq!(added("--fps", "--fps"), "--fps");
}

#[test]
fn one_that_ended_because_its_name_was_taken_is_known_by_what_triq_said_and_is_offered_a_free_one() {
    // As triq says it, and as a program that returns the error from its main prints it.
    let mut plain = ended(one(1, "algorithm-sensors", ""), "ended with status 1", true);
    plain.printed = words(&["a runtime named \"sensors\" is already running"]);
    let mut quoted = plain.clone();
    quoted.printed = words(&[
        "starting",
        "Error: Name(\"a runtime named \\\"sensors\\\" is already running (ExceedsMaxSupportedServers)\")",
    ]);
    assert_eq!([clash(&plain), clash(&quoted)], [Some("sensors".to_owned()), Some("sensors".to_owned())]);
    // One that failed for another reason, and one that runs, found no name taken.
    let other = Started { printed: words(&["Error: no controller"]), ..plain.clone() };
    let runs = Started { ended: None, failed: false, ..plain.clone() };
    assert_eq!([clash(&other), clash(&runs)], [None, None]);
    // The name with the first number that leaves it free; and where it goes in what a program is told.
    assert_eq!(free("sensors", &[home("sensors", None), home("sensors2", None)]), "sensors3");
    assert_eq!(free("sensors7", &[]), "sensors");
    let told = |all: &[&str]| words(all);
    assert_eq!(named(&[], "a", false), "a");
    assert_eq!(named(&told(&["--fps", "60"]), "a", false), "a --fps 60");
    assert_eq!(named(&told(&["old", "--fps", "60"]), "a", false), "a --fps 60");
    // After --runtime, for a program that says it takes its name so, or was told it so before.
    assert_eq!(named(&[], "a", true), "--runtime a");
    assert_eq!(named(&told(&["old", "--fps", "60"]), "a", true), "--runtime a --fps 60");
    assert_eq!(named(&told(&["--fps", "60", "--runtime", "old"]), "a", false), "--fps 60 --runtime a");
}

#[test]
fn what_one_that_was_started_is_doing_is_said_in_words_and_for_how_long() {
    assert_eq!(doing(&one(1, "x", "")), "running");
    assert_eq!(doing(&runs_as(one(1, "x", ""), "quadcopter", 16)), "running as quadcopter, 16 nodes");
    assert_eq!(doing(&runs_as(one(1, "x", ""), "bevy", 1)), "running as bevy, 1 node");
    assert_eq!(doing(&Started { stopping: true, ..runs_as(one(1, "x", ""), "bevy", 1) }), "stopping");
    assert_eq!(doing(&ended(one(1, "x", ""), "ended with status 3", true)), "ended with status 3");
    assert_eq!([0, 59, 60, 3599, 3600, 7500].map(age), ["0 s", "59 s", "1 min", "59 min", "1 h", "2 h 5 min"]);
}

#[test]
fn the_runtimes_that_were_started_elsewhere_are_those_no_program_started_here_is() {
    let all = [home("quadcopter", Some(1)), home("bevy", None), home("xbox", None)];
    assert_eq!(others(&all).iter().map(|each| each.runtime.as_str()).collect::<Vec<_>>(), ["bevy", "xbox"]);
}

#[test]
fn what_the_tool_can_be_told_is_read_from_what_it_says_and_said_back_for_the_command_being_typed() {
    let known = commands(USAGE);
    assert_eq!(
        known.iter().map(|each| each.command.as_str()).collect::<Vec<_>>(),
        ["list", "spawn", "connect", "pause", "shutdown", "mend"]
    );
    assert_eq!((known[0].takes.as_str(), known[0].about.as_str()), ("", "runtimes, factories, nodes and connections"));
    assert_eq!(known[1].takes, "<runtime> <kind> <name> [--pool <pool>] [--params <json>]");
    let hinted = |line: &str| hint(line, &known);
    assert_eq!(
        hinted("triq connect robot/imu").as_deref(),
        Some("triq connect <runtime/node/output> <runtime/node/input>")
    );
    assert_eq!(hinted("list").as_deref(), Some("triq list: runtimes, factories, nodes and connections"));
    // While its name is still being typed, the one command it can become; with several, or none, nothing.
    assert_eq!(hinted("sp").as_deref(), Some("triq spawn <runtime> <kind> <name> [--pool <pool>] [--params <json>]"));
    assert_eq!([hinted("s"), hinted("workbench"), hinted("")], [None, None, None]);
}

#[test]
fn what_is_being_typed_is_offered_its_ending_a_command_a_program_or_a_name_from_the_machine() {
    let known: Vec<String> = commands(USAGE).into_iter().map(|each| each.command).collect();
    let (programs, machine) = (words(&["workbench", "stack-quadcopter"]), machine());
    let offer = |line: &str| offers(line, &known, &programs, &machine);
    assert_eq!(offer("s"), ["spawn", "shutdown", "stack-quadcopter"]);
    assert_eq!(offer("triq pa"), ["pause"]);
    assert_eq!(offer("shutdown "), ["desk", "robot"]);
    assert_eq!(offer("pause robot/"), ["robot/imu", "robot/smoother"]);
    // A kind of the runtime that was named, and then its pools after the word that takes one.
    assert_eq!(offer("spawn robot f"), ["filter", "fuser"]);
    assert_eq!(offer("spawn robot filter f2 --pool "), ["dsp"]);
    assert_eq!(offer("spawn robot filter f2 -"), ["--pool", "--params"]);
    // An output to wire from, and then only the inputs that take what it sends.
    assert_eq!(offer("connect robot/imu"), ["robot/imu/pose", "robot/imu/ticks"]);
    assert_eq!(offer("connect robot/imu/pose "), ["desk/viewer/pose", "robot/smoother/raw"]);
    assert_eq!(offer("connect robot/imu/ticks "), ["desk/viewer/count"]);
    // Nothing is offered that is typed already, or after a program's name.
    assert!(
        offer("shutdown robot").is_empty() && offer("workbench ").is_empty() && offer("pause robot/imu ").is_empty()
    );
    // An offer taken stands in the place of what was being typed, with room for the next word.
    assert_eq!(completed("triq connect robot/imu", "robot/imu/pose"), "triq connect robot/imu/pose ");
    assert_eq!(completed("sp", "spawn"), "spawn ");
}

#[test]
fn of_the_machine_as_json_what_is_of_one_kind_is_its_nodes_and_the_factory_that_makes_them() {
    let machine = machine();
    let robot = &machine[1];
    // As the tool prints it for `json --kind`: a runtime with what it has of the kind, and no
    // runtime that has nothing of it.
    let mut filters = robot.clone();
    (filters["factories"], filters["nodes"]) = (json!([{ "kind": "filter" }]), json!([robot["nodes"][1]]));
    assert_eq!(of_kind(&machine, "filter"), [filters]);
    let mut fusers = robot.clone();
    (fusers["factories"], fusers["nodes"]) = (json!([{ "kind": "fuser" }]), json!([]));
    assert_eq!(of_kind(&machine, "fuser"), [fusers]);
    assert!(of_kind(&machine, "no such kind").is_empty());
    // The line that asks for one kind names it; `json` alone is all of it, and any other line
    // is the tool's to read.
    assert_eq!(
        ["json --kind filter", "json   --kind  fuser"].map(kind_in),
        [Some("filter".to_owned()), Some("fuser".to_owned())]
    );
    assert_eq!(
        ["json", "json --kind", "json --kind a b", "json filter", "list --kind filter"].map(kind_in),
        [None, None, None, None, None]
    );
    // The word is offered after the command, and then the kinds there are on the machine.
    let offer = |line: &str| offers(line, &words(&["json"]), &[], &machine);
    assert_eq!(offer("json "), ["--kind"]);
    assert_eq!(offer("json --kind "), ["filter", "fuser"]);
    assert_eq!(offer("json --kind fu"), ["fuser"]);
    assert!(offer("json --kind filter ").is_empty());
    // The line to try is of a kind that is there, or all of it where there is none.
    let json = [Known { command: "json".into(), takes: "[--kind <kind>]".into(), about: String::new() }];
    let tried = |machine: &[Value]| sheet(&json, machine, &[])[0].entries[0].example.clone();
    assert_eq!([tried(&machine), tried(&[])], ["json --kind filter", "json"]);
}

#[test]
fn a_list_is_narrowed_to_the_nodes_a_pattern_is_found_in_and_a_port_has_how_fast_samples_pass_through_it() {
    let machine = machine();
    let (desk, robot) = (&machine[0], &machine[1]);
    // As the tool prints it for `list --filter`: a runtime with the nodes the pattern is found
    // in, and without the kinds it offers.
    let only = |home: &Value, nodes: &[&Value]| {
        let mut home = home.clone();
        (home["factories"], home["nodes"]) = (json!([]), json!(nodes));
        home
    };
    let found = |machine: &[Value], pattern: &str| matching(machine, pattern).expect("a pattern");
    // The pattern is looked for in a node's name, written runtime/node, and in its kind.
    assert_eq!(found(&machine, "robot/s"), [only(robot, &[&robot["nodes"][1]])]);
    assert_eq!(found(&machine, "^filter$"), [only(robot, &[&robot["nodes"][1]])]);
    // It is a regular expression: one of several, and where a name begins or ends.
    let (viewer, imu) = (only(desk, &[&desk["nodes"][0]]), only(robot, &[&robot["nodes"][0]]));
    assert_eq!(found(&machine, "imu|viewer"), [viewer.clone(), imu]);
    assert_eq!(found(&machine, "^(desk|robot)/.*e.$"), [viewer, only(robot, &[&robot["nodes"][1]])]);
    assert!(found(&machine, "no such node").is_empty());
    // And in the group a node is in, if it is in one.
    let mut grouped = robot.clone();
    grouped["nodes"][0]["group"] = json!("sensing/inertial");
    assert_eq!(found(&[grouped.clone()], "^sensing"), [only(&grouped, &[&grouped["nodes"][0]])]);
    // What is no pattern is refused, in words that name it.
    let refused = matching(&machine, "imu(").expect_err("no pattern");
    assert!(refused.starts_with("\"imu(\" is not a pattern that can be looked for: "), "{refused}");
    // The line that narrows a list names the pattern, in the quotes a terminal needs around
    // some or without.
    assert_eq!(
        ["list --filter imu", "watch  --filter  alpha|bravo", "watch --filter 'alpha|bravo'", "list --filter \"a b\""]
            .map(filter_in),
        ["imu", "alpha|bravo", "alpha|bravo", "a b"].map(|pattern| Some(pattern.to_owned()))
    );
    // `list` and `watch` alone are all of it, and any other line is the tool's to read.
    assert_eq!(
        ["list", "watch", "list --filter", "list --filter a b", "list imu", "json --filter imu"].map(filter_in),
        [None, None, None, None, None, None]
    );
    // The word is offered after either command, and nothing after it: a pattern is anything.
    let offer = |line: &str| offers(line, &words(&["list", "watch"]), &[], &machine);
    assert_eq!([offer("list "), offer("watch --f")], [["--filter"], ["--filter"]]);
    assert!(offer("watch --filter ").is_empty() && offer("list --filter imu ").is_empty());
    // How fast samples pass through a port is written as the tool writes it: nothing for a
    // port that has no rate yet, and two decimals under one a second.
    let passing = |per_second: f64| json!({ "per_second": per_second, "silent": null });
    let mut rates = json!({ "robot/imu/pose": passing(400.2), "robot/imu/ticks": passing(59.94), "robot/smoother/raw": passing(9.94), "robot/smoother/smooth": passing(1.0), "desk/viewer/pose": passing(0.0), "desk/slow/in": passing(1.0 / 3.0) });
    let ports = [
        "robot/imu/pose",
        "robot/imu/ticks",
        "robot/smoother/raw",
        "robot/smoother/smooth",
        "desk/viewer/pose",
        "desk/slow/in",
    ];
    assert_eq!(ports.map(|port| rate(&rates, port)), ["400/s", "60/s", "9.9/s", "1.0/s", "0/s", "0.33/s"]);
    assert_eq!(rate(&rates, "desk/viewer/count"), "");
    // A port whose next sample is late says for how many whole seconds nothing came, from the first on.
    rates["desk/slow/in"]["silent"] = json!(5.2);
    rates["robot/smoother/smooth"]["silent"] = json!(0.7);
    assert_eq!(
        ["desk/slow/in", "robot/smoother/smooth"].map(|port| rate(&rates, port)),
        ["0.33/s (0 for 5 s)", "1.0/s"]
    );
}

#[test]
fn what_the_tool_printed_is_read_as_what_it_is() {
    let printed = words(&[
        "message  F64   at byte 0    translation[0]",
        "message  F64   at byte 8    translation[1]",
        "header   U32   at byte 0    width",
    ]);
    let rows = fields_of(&printed).expect("the rows of a table");
    let row = |row: &Field| (row.part.clone(), row.kind.clone(), row.at, row.name.clone());
    let of = |part: &str, kind: &str, at: u64, name: &str| (part.to_owned(), kind.to_owned(), at, name.to_owned());
    assert_eq!(
        rows.iter().map(row).collect::<Vec<_>>(),
        [
            of("message", "F64", 0, "translation[0]"),
            of("message", "F64", 8, "translation[1]"),
            of("header", "U32", 0, "width")
        ]
    );
    assert!(
        fields_of(&words(&["triq: \"robot/imu\" is not `runtime/node/output`"])).is_none() && fields_of(&[]).is_none()
    );
    // What went wrong is the tool's first words, without its name; what it can be told, printed
    // after, is left out.
    let wrong = words(&["triq: no command `lst`, and no program triq-lst beside triq", "usage:", "  triq list"]);
    assert_eq!(said(&wrong), ["no command `lst`, and no program triq-lst beside triq"]);
    let done = words(&["registered /robot/target: its programs are run by name from now on"]);
    assert_eq!(said(&done), done);
    // How a node stands, in a word.
    let machine = machine();
    let nodes = machine.iter().flat_map(|home| home["nodes"].as_array().unwrap());
    assert_eq!(nodes.map(standing).collect::<Vec<_>>(), ["paused", "running", "stopped"]);
}

#[test]
fn the_cheat_sheet_has_the_commands_the_tool_has_by_what_they_are_for_each_with_a_line_to_try() {
    let mut known = commands(USAGE);
    known.push(Known {
        command: "frobnicate".into(),
        takes: "<thing>".into(),
        about: "a command of a newer tool".into(),
    });
    let parts = sheet(&known, &machine(), &words(&["workbench", "stack-quadcopter"]));
    assert_eq!(
        parts.iter().map(|part| part.title.as_str()).collect::<Vec<_>>(),
        ["Look", "Make and remove", "Wire", "Change", "Stop", "Mend", "Programs", "More"]
    );
    let entry = |parts: &[Part], command: &str| {
        parts.iter().flat_map(|part| &part.entries).find(|each| each.command == command).cloned()
    };
    // What a command takes is what the tool says; what it is for is said in a sentence.
    assert_eq!(entry(&parts, "spawn").unwrap().takes, "<runtime> <kind> <name> [--pool <pool>] [--params <json>]");
    assert!(entry(&parts, "connect").unwrap().about.len() > 20);
    assert!(entry(&parts, "mend").unwrap().about.starts_with("Clear away what programs left unfinished"));
    // The lines to try are made of the names on the machine, so that they can be run as they are.
    let tried = |parts: &[Part], command: &str| entry(parts, command).unwrap().example;
    assert_eq!(tried(&parts, "list"), "list");
    assert_eq!(tried(&parts, "spawn"), "spawn robot filter filter1");
    assert_eq!(tried(&parts, "connect"), "connect robot/imu/pose desk/viewer/pose");
    assert_eq!(tried(&parts, "pause"), "pause desk/viewer");
    assert_eq!(tried(&parts, "shutdown"), "shutdown desk");
    assert_eq!(tried(&parts, "mend"), "mend");
    // A program is started by its name; and a command this has no words for is listed with the tool's own.
    let program = entry(&parts, "<program>").unwrap();
    assert_eq!((program.takes.as_str(), program.example.as_str()), ("[arguments]", "workbench"));
    let newer = entry(&parts, "frobnicate").unwrap();
    assert_eq!(
        (newer.takes.as_str(), newer.about.as_str(), newer.example.as_str()),
        ("<thing>", "a command of a newer tool", "frobnicate")
    );
    // A command the tool does not have is not on the sheet.
    assert!(entry(&parts, "group").is_none());
    // With nothing running, the lines to try are of names that say what goes where.
    let bare = sheet(&known, &[], &[]);
    assert_eq!(
        ["connect", "pause", "spawn"].map(|command| tried(&bare, command)),
        [
            "connect robot/imu/pose desk/viewer/pose",
            "pause robot/filter",
            "spawn robot filter filter1 --params '{\"alpha\": 0.5}'"
        ]
    );
    assert!(!bare.iter().any(|part| part.title == "Programs" && part.entries.is_empty()));
}

#[test]
fn it_is_shown_dark_or_light_as_was_chosen_or_as_the_system_is() {
    // Nothing chosen, or something this does not know, is dark.
    assert_eq!([shown("", true), shown("sepia", true)], ["dark", "dark"]);
    assert_eq!([shown("dark", true), shown("light", false)], ["dark", "light"]);
    // Left to the system, it is as the system is, and changes with it.
    assert_eq!([shown("auto", true), shown("auto", false)], ["light", "dark"]);
}

#[test]
fn what_is_pasted_is_the_lines_to_run_one_after_another() {
    let pasted = "# a world with one body in it
physics-rapier
  triq spawn physics multirotor quad --params '{\"position\": [0, 0, -1]}'

$ triq pause physics/quad\r
   # and nothing more
";
    assert_eq!(
        batch(pasted),
        [
            "physics-rapier",
            "triq spawn physics multirotor quad --params '{\"position\": [0, 0, -1]}'",
            "triq pause physics/quad"
        ]
    );
    // A single line is a single line, with whatever ends it; and nothing is nothing.
    assert_eq!(batch("list\n"), ["list"]);
    assert!(batch("  \n\n").is_empty());
}

#[test]
fn the_folders_that_are_registered_are_read_from_what_the_tool_says() {
    let some = format!(
        "{USAGE}\n\nlooked for beside triq, in the folders registered, and on the PATH\nfolders registered in /Users/someone/.config/triq/folders:\n  /Users/someone/robot/target/release\n  /opt/my robots/bin\n"
    );
    let read = registered(&some);
    assert_eq!(read.file, "/Users/someone/.config/triq/folders");
    assert_eq!(read.folders, ["/Users/someone/robot/target/release", "/opt/my robots/bin"]);
    let none = format!(
        "{USAGE}\n\nlooked for beside triq, in the folders registered, and on the PATH\nno folder is registered in /home/someone/.config/triq/folders\n"
    );
    let read = registered(&none);
    assert!(read.file == "/home/someone/.config/triq/folders" && read.folders.is_empty());
    // A tool that says nothing of folders has none to show.
    let read = registered(USAGE);
    assert!(read.file.is_empty() && read.folders.is_empty());
}

#[test]
fn what_a_program_was_told_is_written_as_a_line_that_tells_it_the_same_again() {
    // A word with nothing in it that would end it is as it is; one with a space is in quotes;
    // one that has such a quote itself has a backslash before what would end it.
    assert_eq!(
        line(&words(&["quad", "--params", "{\"position\": [0, 0, -1]}"])),
        "quad --params '{\"position\": [0, 0, -1]}'"
    );
    assert_eq!(line(&words(&["it's", "", "a b"])), "it\\'s '' 'a b'");
    assert_eq!(line(&[]), "");
    // So one more of a program, and what it was told before, are told the words whole.
    let spawned =
        Started { told: words(&["--gravity", "0 0 9.81"]), ..runs_as(one(1, "physics-rapier", ""), "physics", 1) };
    assert_eq!(
        another("physics-rapier", std::slice::from_ref(&spawned), &[home("physics", Some(1))], false),
        "physics2 --gravity '0 0 9.81'"
    );
    assert_eq!(earlier(&[spawned], "physics-rapier"), ["--gravity '0 0 9.81'"]);
    assert_eq!(named(&words(&["old name", "a b"]), "new", false), "new 'a b'");
}

#[test]
fn of_what_was_started_what_is_shown_is_what_has_the_words_that_were_typed_of_the_family_that_was_chosen() {
    let quad = runs_as(one(1, "stack-quadcopter", "quadcopter2 --speed 5"), "quadcopter2", 16);
    let bevy = ended(one(2, "simulator-bevy", "--headless"), "stopped", false);
    let bench = ended(one(3, "bench", "hop"), "ended with status 1", true);
    let all = [quad, bevy, bench];
    let which = |search: &str, of: Option<&str>| -> Vec<u64> {
        all.iter().filter(|each| shows(each, search, of)).map(|each| each.id).collect()
    };
    assert_eq!(which("", None), [1, 2, 3]);
    // By the program's name, what it was started with, or the runtime it is.
    assert_eq!(
        [which("QUAD", None), which("headless", None), which("quadcopter2 stack", None)],
        [vec![1], vec![2], vec![1]]
    );
    // By what it is doing: so that those that run, or those that have ended, are had alone.
    assert_eq!([which("running", None), which("ended", None), which("stopped", None)], [vec![1], vec![3], vec![2]]);
    // By its family, and what was typed within that.
    assert_eq!(
        [
            which("", Some("simulator")),
            which("", Some("")),
            which("hop", Some("stack")),
            which("nothing like it", None)
        ],
        [vec![2], vec![3], vec![], vec![]]
    );
}

#[test]
fn the_options_a_program_says_it_takes_are_picked_out_of_what_it_says() {
    let said = "usage: triq-stack-quadcopter [runtime name] [--speed <times>] [--lock-step]
  runtime name      what its runtime is called
  --speed <times>   the world at so many times the wall clock's pace
  --lock-step       the world waits for every answer
  --help            this";
    // Each once, in the order they are first written in; and not the one that asks for this.
    assert_eq!(options(said), ["--speed", "--lock-step"]);
    assert!(options("usage: triq-workbench\n  it takes nothing").is_empty());
}
