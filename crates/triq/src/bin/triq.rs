//! `triq`: look at the runtimes on this machine and rewire them.
//!
//! The tool owns no nodes. Every change is a request to the runtime that
//! owns the node concerned.
//!
//! It is also the way to the other programs of triq. `triq <program>` runs
//! the program called `triq-<program>` that is beside the tool, or on the
//! PATH: `triq workbench` is `triq-workbench`.
use regex_lite::Regex;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::process::{Command, ExitCode};
use std::time::Duration;
use triq::{Error, Inventory, NodeInfo, NodeState, Placement, PortSpec, Remote, Watch};

const USAGE: &str = "\
usage:
  triq list [--filter <pattern>]              runtimes, factories, nodes and connections, or the nodes a pattern is found in
  triq json [--kind <kind>]                   the same, as JSON: all of it, or what is of one kind
  triq watch [--filter <pattern>]             the list, redrawn whenever something changes, with how fast each port passes samples
  triq spawn <runtime> <kind> <name> [--pool <pool>] [--params <json>]
  triq connect <runtime/node/output> <runtime/node/input>
  triq disconnect <runtime/node/output> <runtime/node/input>
  triq fields <runtime/node/output>           the numbers inside what an output sends
  triq set <runtime/node> <json>              give a node new parameters, in place of all it has
  triq change <runtime/node> <json>           change the parameters named, and leave the rest
  triq group <runtime/node> [<group>]         put a node in a group, or in none
  triq pause <runtime/node>
  triq resume <runtime/node>
  triq remove <runtime/node>
  triq shutdown <runtime>
  triq mend                                   clear away the services that programs left unfinished as they ended
  triq <program> [what it is told]            run triq-<program>, as triq workbench runs triq-workbench
  triq register <folder>                      find the programs of a folder from now on
  triq unregister <folder>

a pattern is a regular expression, looked for in each node's name as runtime/node, in its kind and in its
group: 'alpha|bravo' is every node that has alpha or bravo in one of those";

/// How fast samples pass through each port, by `runtime/node/port`.
type Passing = BTreeMap<String, f64>;

/// What the tool does itself. A program is never run in the place of one of these.
const COMMANDS: [&str; 17] = [
    "list",
    "json",
    "watch",
    "spawn",
    "connect",
    "disconnect",
    "fields",
    "set",
    "change",
    "group",
    "pause",
    "resume",
    "remove",
    "shutdown",
    "mend",
    "register",
    "unregister",
];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = run(&args);
    // What this thread opened is closed, so that the tool leaves nothing of itself behind.
    triq::release();
    match done {
        Ok(ended) => ended,
        Err(error) => {
            eprintln!("triq: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[&str]) -> triq::Result<ExitCode> {
    match args {
        // Asked for nothing, or for what it can be told: that is said, and nothing has gone wrong.
        [] | ["help" | "--help" | "-h"] => println!("{}", usage()),
        ["list", only @ ..] => {
            let machine = machine(pattern(only)?.as_ref())?;
            machine.iter().for_each(|inventory| print!("{}", describe(inventory, &Passing::new())));
        }
        ["json"] => println!("{}", serde_json::to_string_pretty(&triq::discover()?)?),
        ["json", "--kind", kind] => println!("{}", serde_json::to_string_pretty(&of_kind(triq::discover()?, kind))?),
        ["watch", only @ ..] => watch(pattern(only)?.as_ref())?,
        ["spawn", runtime, kind, name, options @ ..] => {
            let (placement, params) = spawn_options(options)?;
            Remote::open(runtime)?.spawn(kind, name, placement, params)?;
        }
        ["connect", from, to] => triq::connect(from, to)?,
        ["disconnect", from, to] => triq::disconnect(from, to)?,
        ["fields", output] => fields(output)?,
        ["set", node, params] => on(node, |remote, node| remote.set_params(node, serde_json::from_str(params)?))?,
        ["change", node, changes] => {
            on(node, |remote, node| remote.change_params(node, serde_json::from_str(changes)?))?
        }
        ["group", node, group] => on(node, |remote, node| remote.set_group(node, group))?,
        ["group", node] => on(node, |remote, node| remote.set_group(node, ""))?,
        ["pause", node] => on(node, Remote::pause)?,
        ["resume", node] => on(node, Remote::resume)?,
        ["remove", node] => on(node, Remote::remove)?,
        ["shutdown", runtime] => Remote::open(runtime)?.shutdown()?,
        ["mend"] => {
            let cleared = triq::mend()?;
            for service in &cleared {
                println!("cleared {service}");
            }
            if cleared.is_empty() {
                println!("nothing was left unfinished");
            }
        }
        ["register", folder] => {
            let cannot = |error| Error::Other(format!("could not register {folder}: {error}"));
            let whole = triq::register(std::path::Path::new(folder)).map_err(cannot)?;
            println!("registered {}: its programs are run by name from now on", whole.display());
        }
        ["unregister", folder] => {
            if !triq::unregister(std::path::Path::new(folder))? {
                return Err(Error::Other(format!("{folder} was not registered")));
            }
        }
        [program, told @ ..] if !COMMANDS.contains(program) => return hand_over(program, told),
        _ => return Err(Error::Other(usage())),
    }
    Ok(ExitCode::SUCCESS)
}

/// Run the program `triq-<name>`, told what the tool was told after its name, and end as it ends.
fn hand_over(name: &str, told: &[&str]) -> triq::Result<ExitCode> {
    let Some(program) = triq::program(name) else {
        let neither = format!(
            "no command `{name}`, and no program triq-{name} beside triq, in a folder that was registered, or on the PATH"
        );
        return Err(Error::Other(format!("{neither}\n{}", usage())));
    };
    let ended = Command::new(program).args(told).status()?;
    // One that a signal ended has no status of its own.
    Ok(ended.code().map_or(ExitCode::FAILURE, |status| ExitCode::from(status as u8)))
}

/// What the tool can be told, and the programs of triq it has found, by the names it runs them by.
fn usage() -> String {
    // Each on a line of its own, as the commands are.
    let programs: Vec<String> = triq::programs().into_iter().map(|(name, _)| format!("\n  {name}")).collect();
    let found = if programs.is_empty() {
        " none".to_owned()
    } else {
        format!(", each run as triq <its name>:{}", programs.concat())
    };
    // Where they are looked for, with the file that lists the folders registered.
    let folders: Vec<String> = triq::registered().iter().map(|folder| format!("\n  {}", folder.display())).collect();
    let file = triq::registry().map_or(String::new(), |file| format!(" in {}", file.display()));
    let registered = match folders.is_empty() {
        true => format!("no folder is registered{file}"),
        false => format!("folders registered{file}:{}", folders.concat()),
    };
    let looked = "looked for beside triq, in the folders registered, and on the PATH";
    format!("{USAGE}\n\nprograms here{found}\n\n{looked}\n{registered}")
}

/// What the runtimes have of one kind: each with its nodes of that kind and the factory that
/// makes them, and without its others. A runtime that has nothing of the kind is left out.
fn of_kind(machine: Vec<Inventory>, kind: &str) -> Vec<Inventory> {
    let narrowed = machine.into_iter().map(|mut inventory| {
        inventory.factories.retain(|factory| factory.kind == kind);
        inventory.nodes.retain(|node| node.kind == kind);
        inventory
    });
    narrowed.filter(|inventory| !(inventory.factories.is_empty() && inventory.nodes.is_empty())).collect()
}

/// The pattern that a list is narrowed by, if it is: what is told after `--filter`.
fn pattern(told: &[&str]) -> triq::Result<Option<Regex>> {
    match told {
        [] => Ok(None),
        ["--filter", pattern] => Regex::new(pattern)
            .map(Some)
            .map_err(|error| Error::Other(format!("{pattern:?} is not a pattern that can be looked for: {error}"))),
        _ => Err(Error::Other(usage())),
    }
}

/// The nodes that a pattern is found in: in the name, written `runtime/node`, in the kind, or
/// in the group. Each runtime that has such a node, with those alone and without the kinds it
/// offers. A runtime that has none is left out.
fn matching(machine: Vec<Inventory>, pattern: &Regex) -> Vec<Inventory> {
    let narrowed = machine.into_iter().map(|mut inventory| {
        inventory.factories.clear();
        inventory.nodes.retain(|node| {
            let name = format!("{}/{}", inventory.runtime, node.name);
            [&name, &node.kind, &node.group].into_iter().any(|said| pattern.is_match(said))
        });
        inventory
    });
    narrowed.filter(|inventory| !inventory.nodes.is_empty()).collect()
}

/// What the runtimes report: all of it, or the nodes that a pattern is found in.
fn machine(only: Option<&Regex>) -> triq::Result<Vec<Inventory>> {
    let all = triq::discover()?;
    Ok(match only {
        Some(pattern) => matching(all, pattern),
        None => all,
    })
}

/// Redraw the list when a runtime says it changed, and once a second for the counters. From
/// the second look at the machine on, each port has how fast samples pass through it, counted
/// over the last few seconds.
fn watch(only: Option<&Regex>) -> triq::Result {
    let (watch, mut rates) = (Watch::new()?, triq::Rates::default());
    loop {
        let machine = machine(only)?;
        let passing = rates.take(&machine);
        let listing: String = machine.iter().map(|inventory| describe(inventory, &passing)).collect();
        // Clear the terminal and start at the top.
        print!("\x1b[2J\x1b[H{listing}");
        std::io::stdout().flush()?;
        watch.wait(Duration::from_secs(1))?;
    }
}

/// The numbers inside the messages of an output and inside its header: how
/// each is stored, where it begins, and what it is called.
fn fields(output: &str) -> triq::Result {
    let [runtime, node, port] = output.split('/').collect::<Vec<_>>()[..] else {
        return Err(Error::Name(format!("{output:?} is not `runtime/node/output`")));
    };
    let layout = Remote::open(runtime)?.layout(node, port)?;
    for (part, fields) in [("message", layout.payload), ("header", layout.header)] {
        for field in fields {
            println!("{part:8} {:5} at byte {:<4} {}", format!("{:?}", field.kind), field.at, field.name);
        }
    }
    Ok(())
}

/// Apply a request to `runtime/node`.
fn on(name: &str, request: impl FnOnce(&Remote, &str) -> triq::Result) -> triq::Result {
    let (runtime, node) = name.split_once('/').ok_or_else(|| Error::Name(format!("{name:?} is not `runtime/node`")))?;
    request(&Remote::open(runtime)?, node)
}

fn spawn_options(options: &[&str]) -> triq::Result<(Placement, Value)> {
    let (mut placement, mut params) = (Placement::Dedicated, Value::Null);
    for pair in options.chunks(2) {
        match pair {
            ["--pool", pool] => placement = Placement::pool(pool),
            ["--params", json] => params = serde_json::from_str(json)?,
            _ => return Err(Error::Other(USAGE.into())),
        }
    }
    Ok((placement, params))
}

fn describe(inventory: &Inventory, rates: &Passing) -> String {
    let mut text = format!("{} (pid {})\n", inventory.runtime, inventory.pid);
    for pool in &inventory.pools {
        let kind = match (pool.shared, pool.polling) {
            (true, _) => ", shared",
            (_, true) => ", polling",
            _ => "",
        };
        _ = writeln!(text, "  pool {}: {} threads{kind}", pool.name, pool.threads);
    }
    for factory in &inventory.factories {
        // A kind that creates a group lists its nodes, each with its own kind.
        if let Some(group) = &factory.group {
            let nodes: Vec<String> = group.nodes.iter().map(|node| format!("{} ({})", node.name, node.kind)).collect();
            _ = writeln!(text, "  factory {}: a group of {}", factory.kind, nodes.join(", "));
            continue;
        }
        let ports: Vec<String> = factory.ports.iter().map(port).collect();
        let local = if factory.local { ", run by the application" } else { "" };
        _ = writeln!(text, "  factory {}: {}; params {}{local}", factory.kind, ports.join(", "), factory.params);
    }
    for node in &inventory.nodes {
        text.push_str(&describe_node(&inventory.runtime, node, rates));
    }
    text
}

fn describe_node(runtime: &str, node: &NodeInfo, rates: &Passing) -> String {
    let placement = match &node.placement {
        None => "run by the application".to_owned(),
        Some(Placement::Dedicated) => "own thread".to_owned(),
        Some(Placement::Pool(pool)) => format!("pool {pool}"),
    };
    let state = match &node.state {
        NodeState::Running => "running".to_owned(),
        NodeState::Paused => "paused".to_owned(),
        NodeState::Stopped(panic) => format!("stopped by a panic: {panic}"),
    };
    let kind = if node.kind.is_empty() { String::new() } else { format!("{}, ", node.kind) };
    let mut text = format!("  node {}: {kind}{placement}, {state}, {} runs", node.name, node.runs);
    if !node.group.is_empty() {
        _ = write!(text, ", in group {}", node.group);
    }
    if let Some(error) = &node.last_error {
        _ = write!(text, ", {} errors, last: {error}", node.errors);
    }
    text.push('\n');
    for input in &node.inputs {
        let name = format!("{runtime}/{}/{}", node.name, input.port.name);
        _ = writeln!(text, "    {}{}", port(&input.port), rate(rates, &name));
        for source in &input.sources {
            _ = writeln!(
                text,
                "      <- {} ({} received, {} lost, {} us latency, {} us longest gap)",
                source.output, source.received, source.lost, source.latency_us, source.gap_us
            );
        }
    }
    for output in &node.outputs {
        let inputs = if output.subscribers == 1 { "input" } else { "inputs" };
        _ = writeln!(
            text,
            "    {} -> {} {inputs}{}, {} sent, {} undelivered",
            port(&output.port),
            output.subscribers,
            rate(rates, &output.service),
            output.sent,
            output.undelivered
        );
    }
    text
}

fn port(spec: &PortSpec) -> String {
    let direction = match spec.direction {
        triq::Direction::Input => "in ",
        triq::Direction::Output => "out",
    };
    format!("{direction} {}: {}", spec.name, spec.message)
}

/// How fast samples pass through a port, to be written after what is said of it: `, 120/s`.
/// Nothing for a port whose rate is not known: after one look at the machine, and when the
/// port is new.
fn rate(rates: &Passing, port: &str) -> String {
    match rates.get(port) {
        Some(rate) if *rate >= 10.0 || *rate == 0.0 => format!(", {rate:.0}/s"),
        Some(rate) => format!(", {rate:.1}/s"),
        None => String::new(),
    }
}
