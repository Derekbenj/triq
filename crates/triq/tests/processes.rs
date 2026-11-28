//! Three separate programs: two that own nodes, and the `triq` command-line
//! tool as a third party that owns nothing and wires them together.
#[path = "support/helpers.rs"]
mod helpers;
use helpers::*;
use std::process::{Command, Stdio};
use std::time::Duration;
use triq::{Inventory, NodeInfo};

/// Run the command-line tool and return what it printed.
fn triq(args: &[&str]) -> Result<String, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_triq")).args(args).output().expect("run triq");
    if output.status.success() {
        Ok(String::from_utf8(output.stdout).unwrap())
    } else {
        Err(String::from_utf8(output.stderr).unwrap())
    }
}

fn inventory(runtime: &str) -> Option<Inventory> {
    let all: Vec<Inventory> = serde_json::from_str(&triq(&["json"]).ok()?).ok()?;
    all.into_iter().find(|inventory| inventory.runtime == runtime)
}

fn node(runtime: &str, name: &str) -> Option<NodeInfo> {
    inventory(runtime)?.nodes.into_iter().find(|node| node.name == name)
}

fn received(runtime: &str, name: &str) -> u64 {
    node(runtime, name).map_or(0, |node| node.inputs[0].sources.iter().map(|source| source.received).sum())
}

#[test]
fn the_tool_prints_what_is_of_one_kind_and_leaves_out_the_rest() {
    let (here, there) = (unique("kinds"), unique("others"));
    let (_first, _second) = (station(&here), station(&there));
    assert!(wait_for(|| inventory(&here).is_some() && inventory(&there).is_some()));
    for (runtime, kind, name) in [(&here, "counter", "one"), (&here, "counter", "two"), (&here, "logger", "log")] {
        triq(&["spawn", runtime, kind, name]).unwrap();
    }
    triq(&["spawn", &there, "logger", "log"]).unwrap();
    let of =
        |kind: &str| -> Vec<Inventory> { serde_json::from_str(&triq(&["json", "--kind", kind]).unwrap()).unwrap() };
    let had = |all: &[Inventory], runtime: &str| -> Option<(Vec<String>, Vec<String>)> {
        let found = all.iter().find(|inventory| inventory.runtime == runtime)?;
        let mut nodes: Vec<String> = found.nodes.iter().map(|node| node.name.clone()).collect();
        nodes.sort();
        Some((nodes, found.factories.iter().map(|factory| factory.kind.clone()).collect()))
    };
    // A runtime is printed with what it has of the kind: its nodes of it, and the factory that
    // makes them. What is the runtime's own stays as it was.
    let counters = of("counter");
    assert_eq!(had(&counters, &here), Some((vec!["one".into(), "two".into()], vec!["counter".into()])));
    let whole = inventory(&here).unwrap();
    let narrowed = counters.iter().find(|inventory| inventory.runtime == here).unwrap();
    assert_eq!((narrowed.pid, narrowed.pools.len()), (whole.pid, whole.pools.len()));
    // One that offers the kind and has no node of it is printed with the factory alone.
    assert_eq!(had(&counters, &there), Some((vec![], vec!["counter".into()])));
    assert_eq!(had(&of("logger"), &there), Some((vec!["log".into()], vec!["logger".into()])));
    // A runtime that has nothing of the kind is left out: here, every one.
    assert_eq!(triq(&["json", "--kind", &unique("no-such-kind")]).unwrap().trim(), "[]");
    // All of it is printed as before, and the kind is a word of its own.
    assert_eq!(
        had(&serde_json::from_str::<Vec<Inventory>>(&triq(&["json"]).unwrap()).unwrap(), &here).unwrap().0.len(),
        3
    );
    assert!(triq(&["json", "--kind"]).is_err() && triq(&["json", "counter"]).is_err());
    assert!(triq(&["help"]).unwrap().contains("triq json [--kind <kind>]"));
}

#[test]
fn a_third_program_wires_two_others_and_a_crash_takes_its_wiring_with_it() {
    let (left, right) = (unique("left"), unique("right"));
    let mut producer = station(&left);
    let _consumer = station(&right);
    assert!(
        wait_for(|| inventory(&left).is_some() && inventory(&right).is_some()),
        "both programs announce themselves"
    );
    assert_eq!(inventory(&left).unwrap().factories.len(), 4);
    assert_ne!(inventory(&left).unwrap().pid, inventory(&right).unwrap().pid);

    // Spawn a source in one program and a chain of two nodes in the other, then wire across.
    triq(&["spawn", &left, "counter", "ticks", "--params", r#"{"period_ms":2}"#]).unwrap();
    triq(&["spawn", &right, "doubler", "twice", "--pool", "work"]).unwrap();
    triq(&["spawn", &right, "logger", "log"]).unwrap();
    triq(&["connect", &format!("{left}/ticks/output"), &format!("{right}/twice/input")]).unwrap();
    triq(&["connect", &format!("{right}/twice/output"), &format!("{right}/log/input")]).unwrap();
    assert!(wait_for(|| received(&right, "log") > 50), "data flows through both programs");
    let link = node(&right, "twice").unwrap().inputs[0].sources[0].clone();
    assert_eq!((link.output.as_str(), link.connected, link.lost), (format!("{left}/ticks/output").as_str(), true, 0));

    let listing = triq(&["list"]).unwrap();
    for expected in [left.as_str(), "counter", "ticks", "twice", "pool work", &format!("<- {left}/ticks/output")] {
        assert!(listing.contains(expected), "`triq list` shows {expected:?}:\n{listing}");
    }

    // What an output carries is there for the asking, for a program that does not have its type.
    let fields = triq(&["fields", &format!("{left}/ticks/output")]).unwrap();
    assert!(fields.contains("value") && fields.contains("U64"), "`triq fields` lists the numbers:\n{fields}");

    // The producing program crashes. What the consumer was connected to is gone, and the
    // consumer lets go of it.
    producer.0.kill().unwrap();
    producer.0.wait().unwrap();
    assert!(wait_for(|| inventory(&left).is_none()));
    assert!(wait_for(|| node(&right, "twice").unwrap().inputs[0].sources.is_empty()), "the connection is gone");

    // It comes back under the same name, with a node of the same name. That is another node:
    // nothing hears it until it is connected.
    let _producer = station(&left);
    assert!(wait_for(|| inventory(&left).is_some()));
    triq(&["spawn", &left, "counter", "ticks", "--params", r#"{"period_ms":2}"#]).unwrap();
    let before = received(&right, "log");
    std::thread::sleep(std::time::Duration::from_millis(600));
    assert_eq!((received(&right, "log"), node(&left, "ticks").unwrap().outputs[0].subscribers), (before, 0));
    triq(&["connect", &format!("{left}/ticks/output"), &format!("{right}/twice/input")]).unwrap();
    assert!(wait_for(|| received(&right, "log") > before + 50), "connected again, data flows again");

    // Requests the owner refuses come back as errors.
    assert!(triq(&["spawn", &left, "nope", "x"]).unwrap_err().contains("unknown"));
    assert!(triq(&["connect", &format!("{left}/ticks/output"), &format!("{right}/ghost/input")]).is_err());
    // So does a connection to an output that is not there: nothing waits for it to appear.
    let refused = triq(&["connect", &format!("{left}/tiks/output"), &format!("{right}/twice/input")]).unwrap_err();
    assert!(refused.contains("unknown output") && refused.contains("tiks"), "{refused}");

    triq(&["set", &format!("{left}/ticks"), r#"{"period_ms":50}"#]).unwrap();
    assert_eq!(node(&left, "ticks").unwrap().params["period_ms"], 50);
    // `change` names the settings to change, and leaves the rest: none is named here, and the
    // period stays what it was set to, where `set` with nothing would put it back to its default.
    triq(&["change", &format!("{left}/ticks"), "{}"]).unwrap();
    assert_eq!(node(&left, "ticks").unwrap().params["period_ms"], 50);
    triq(&["change", &format!("{left}/ticks"), r#"{"period_ms":20}"#]).unwrap();
    assert_eq!(node(&left, "ticks").unwrap().params["period_ms"], 20);
    assert!(triq(&["change", &format!("{left}/ticks"), r#"{"period_ms":"fast"}"#]).is_err());

    // A node is put in a group, and taken out of it again.
    triq(&["group", &format!("{left}/ticks"), "sources/slow"]).unwrap();
    assert_eq!(node(&left, "ticks").unwrap().group, "sources/slow");
    assert!(triq(&["list"]).unwrap().contains("in group sources/slow"));
    triq(&["group", &format!("{left}/ticks")]).unwrap();
    assert_eq!(node(&left, "ticks").unwrap().group, "");
    // The program offers its three kinds of node as one more kind: wired together, and in a group.
    assert!(
        triq(&["list"]).unwrap().contains("factory chain: a group of ticks (counter), twice (doubler), log (logger)")
    );
    triq(&["spawn", &right, "chain", "first"]).unwrap();
    assert_eq!(node(&right, "first.twice").unwrap().group, "first");
    assert!(wait_for(|| received(&right, "first.log") > 0), "data flows through the group");
    triq(&["remove", &format!("{right}/log")]).unwrap();
    assert!(node(&right, "log").is_none());
    triq(&["shutdown", &right]).unwrap();
    assert!(wait_for(|| inventory(&right).is_none()), "a shutdown request ends the program");
}

#[test]
fn the_tool_lists_the_nodes_a_pattern_is_found_in_and_nothing_else() {
    let (here, there) = (unique("found"), unique("elsewhere"));
    let (_first, _second) = (station(&here), station(&there));
    assert!(wait_for(|| inventory(&here).is_some() && inventory(&there).is_some()));
    for (runtime, kind, name) in [(&here, "counter", "ticks"), (&here, "doubler", "twice"), (&here, "logger", "log")] {
        triq(&["spawn", runtime, kind, name]).unwrap();
    }
    triq(&["spawn", &there, "logger", "log"]).unwrap();
    triq(&["group", &format!("{here}/log"), "sinks"]).unwrap();
    let list = |pattern: &str| triq(&["list", "--filter", pattern]).unwrap();
    // The nodes of the two runtimes that are listed for a pattern, each as `runtime/node`:
    // other tests have runtimes on the machine too, and theirs are left out here.
    let found = |pattern: &str| -> Vec<String> {
        let (listing, mut runtime, mut nodes) = (list(pattern), String::new(), Vec::new());
        for line in listing.lines() {
            match line.strip_prefix("  node ") {
                Some(node) => nodes.push(format!("{runtime}/{}", node.split(':').next().unwrap())),
                None if !line.starts_with(' ') => runtime = line.split(' ').next().unwrap().to_owned(),
                None => {}
            }
        }
        nodes.retain(|node| node.starts_with(&here) || node.starts_with(&there));
        nodes
    };
    let of = |runtime: &str, nodes: &[&str]| nodes.iter().map(|node| format!("{runtime}/{node}")).collect::<Vec<_>>();

    // A node is listed when the pattern is found in its name, written `runtime/node`.
    assert_eq!(found(&format!("{here}/t")), of(&here, &["ticks", "twice"]));
    // The pattern is a regular expression: one of several, the start, the end.
    assert_eq!(found(&format!("{here}/(ticks|log)$")), of(&here, &["log", "ticks"]));
    assert_eq!(found(&format!("^{there}/")), of(&there, &["log"]));
    // Or when it is found in its kind, or in its group.
    assert_eq!(found("^doubler$"), of(&here, &["twice"]));
    assert_eq!(found("^sinks$"), of(&here, &["log"]));

    // A node is listed as it is without a pattern, under its runtime and the runtime's pools.
    // The kinds that the runtime offers are left out, and so is a runtime with no such node.
    let narrowed = list(&format!("{here}/ticks"));
    let whole = triq(&["list"]).unwrap();
    let lines: Vec<&str> = narrowed.lines().collect();
    assert_eq!(lines.len(), 4, "{narrowed}");
    assert!(lines[0].starts_with(&format!("{here} (pid ")) && lines[1].starts_with("  pool work: "), "{narrowed}");
    assert!(lines[2].starts_with("  node ticks: counter, own thread, running, "), "{narrowed}");
    assert!(lines[3].starts_with("    out output: u64 -> 0 inputs"), "{narrowed}");
    assert!(whole.contains("  factory counter: ") && !narrowed.contains("factory"), "{narrowed}");
    assert!(!narrowed.contains(&there) && !narrowed.contains("node twice"), "{narrowed}");
    assert_eq!(list(&unique("no-such-node")), "");

    // What is no pattern is refused, and so is the word with nothing after it.
    let refused = triq(&["list", "--filter", "tick("]).unwrap_err();
    assert!(refused.contains("tick(") && refused.contains("pattern"), "{refused}");
    assert!(triq(&["list", "--filter"]).is_err() && triq(&["list", "ticks"]).is_err());
    let help = triq(&["help"]).unwrap();
    assert!(help.contains("triq list [--filter <pattern>]") && help.contains("triq watch [--filter <pattern>]"));
}

#[test]
fn the_tool_watching_says_how_fast_samples_pass_through_each_port() {
    let here = unique("rated");
    let _station = station(&here);
    assert!(wait_for(|| inventory(&here).is_some()));
    triq(&["spawn", &here, "counter", "ticks", "--params", r#"{"period_ms":2}"#]).unwrap();
    triq(&["spawn", &here, "logger", "log"]).unwrap();
    triq(&["spawn", &here, "doubler", "twice"]).unwrap();
    triq(&["connect", &format!("{here}/ticks/output"), &format!("{here}/log/input")]).unwrap();
    assert!(wait_for(|| received(&here, "log") > 0));

    // It is watched for long enough to be looked at more than once, and what it drew is read.
    let told = ["watch", "--filter", &format!("^{here}/(ticks|log)$")];
    let mut watching = Command::new(env!("CARGO_BIN_EXE_triq")).args(told).stdout(Stdio::piped()).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(2600));
    watching.kill().unwrap();
    let drawn = String::from_utf8(watching.wait_with_output().unwrap().stdout).unwrap();
    // Each time, the terminal is cleared and the list is drawn from its top.
    let drawings: Vec<&str> = drawn.split("\x1b[2J\x1b[H").filter(|drawing| !drawing.is_empty()).collect();
    assert!(drawings.len() >= 2, "{drawn}");
    for drawing in &drawings {
        assert!(drawing.contains("node ticks") && drawing.contains("node log"), "{drawing}");
        assert!(!drawing.contains("node twice") && !drawing.contains("factory"), "only what the pattern is in");
    }
    // One look at the machine says nothing of how fast: from the second on, each port has its
    // rate, after what it carries.
    let rate = |drawing: &str, port: &str| -> Option<f64> {
        let line = drawing.lines().find(|line| line.trim_start().starts_with(port))?;
        let rate = line.split([' ', ',']).find_map(|word| word.strip_suffix("/s"))?;
        Some(rate.parse().unwrap_or_else(|_| panic!("{rate:?} is a number")))
    };
    assert_eq!((rate(drawings[0], "out output: u64"), rate(drawings[0], "in  input: u64")), (None, None));
    let last = drawings.last().unwrap();
    let (sent, heard) = (rate(last, "out output: u64").expect(last), rate(last, "in  input: u64").expect(last));
    // The counter sends every two milliseconds, or as near to that as a busy machine lets it.
    assert!((50.0..=600.0).contains(&sent) && (50.0..=600.0).contains(&heard), "{sent}/s sent, {heard}/s heard");
    assert!(last.contains(&format!("    out output: u64 -> 1 input, {sent}/s, ")), "{last}");
    // What is listed once is as it was: no rates.
    assert_eq!(rate(&triq(&["list"]).unwrap(), "out output: u64"), None);
}
