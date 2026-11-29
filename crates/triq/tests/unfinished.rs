//! A service that a program was removing or making as it ended, and what triq makes of it.
//!
//! iceoryx2 removes a service in steps, when the last program lets go of it: it marks the
//! service as going, forgets that the program had it, removes what the service keeps while it
//! runs, and last the file that describes it. A program that ends between two of these leaves
//! a service that no program holds, and that none can open or make again. triq clears such a
//! one away and makes it anew.
//!
//! It makes a service in steps as well, and the first is the file that is to describe it, with
//! nothing in it yet. A program that ends then leaves a file that iceoryx2 takes for a service
//! that will be finished yet. That one triq clears away when it is asked to mend the machine.
//!
//! The program that ends in the middle is this test, run again: it uses a runtime, lets it go,
//! and ends at the step it was told, which it knows by what iceoryx2 logs as it goes.
#[path = "support/helpers.rs"]
mod helpers;
use helpers::*;
use iceoryx2::prelude::{CallbackProgression, Config, LogLevel, NodeBuilder, Service, ServiceName, set_logger};
use iceoryx2::service::internal::ServiceInternal;
use iceoryx2::service::messaging_pattern::MessagingPattern;
use iceoryx2::service::service_hash::ServiceHash;
use std::fmt::Arguments;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use triq::Remote;
use triq::prelude::*;

type Svc = iceoryx2::service::ipc_threadsafe::Service;

/// One test asks what is left on the machine, and another has all of it cleared away: so they
/// take turns.
fn turn() -> MutexGuard<'static, ()> {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Ports)]
struct Through {
    input: Input<u64>,
    output: Output<u64>,
}

#[derive(Ports)]
struct Bench {
    feed: Output<u64>,
    probe: Input<u64>,
}

/// Passes on what it hears.
struct Forward;

impl Node for Forward {
    type Ports = Through;
    type Params = ();
    fn new(_: ()) -> triq::Result<Self> {
        Ok(Self)
    }
    fn run(&mut self, ports: &mut Through) -> triq::Result {
        while let Some(value) = ports.input.recv()? {
            ports.output.send(*value)?;
        }
        Ok(())
    }
}

/// A runtime of that name is started, with a pool and a node in it; a number is passed through
/// the node; the runtime is asked from outside what it holds; and all of it is let go of.
fn used(name: &str) -> triq::Result {
    let runtime = Runtime::builder(name).pool("main", 1).start()?;
    runtime.spawn::<Forward>("imu", Placement::pool("main"), ())?;
    let bench: Bench = runtime.attach("bench")?;
    runtime.connect("bench/feed", "imu/input")?;
    runtime.connect("imu/output", "bench/probe")?;
    bench.feed.send(7)?;
    assert_eq!(collect(&bench.probe, 1), [7]);
    assert_eq!(Remote::open(name)?.inventory()?.runtime, name);
    triq::release();
    Ok(())
}

/// The services there are of a runtime, each with how many programs hold it.
fn services(runtime: &str) -> Vec<(String, usize)> {
    let mut services = Vec::new();
    Svc::list(Config::global_config(), |service| {
        let name = service.static_details.name().as_str();
        if name.starts_with(&format!("{runtime}/")) {
            services.push((name.to_owned(), service.dynamic_details.map_or(0, |held| held.nodes.len())));
        }
        CallbackProgression::Continue
    })
    .expect("list the services");
    services
}

/// Clear away what is left of a runtime's services, so that a test that fails leaves the
/// machine as it found it: as triq does it, by asking iceoryx2 to take a program out of each.
fn tidy(runtime: &str) {
    let node = NodeBuilder::new().create::<Svc>().expect("a node");
    let _ = Svc::list(Config::global_config(), |service| {
        if service.static_details.name().as_str().starts_with(&format!("{runtime}/")) {
            let _ = Svc::__internal_remove_node_from_service(
                node.id(),
                service.static_details.service_hash(),
                node.config(),
            );
        }
        CallbackProgression::Continue
    });
}

/// The steps in which iceoryx2 removes a service, as it logs them. Each is words that are all
/// in one thing it logs, with `|` between them. The first is followed by the service's name.
const GOING: &str = "close and remove service: ";
const FORGOTTEN: &str = "File::remove|.service_tag\"";
const EMPTIED: &str = "SharedMemory::remove|.dynamic\"";
/// And the first step in which it makes one: the file that is to describe the service is
/// there, with nothing in it. What it logs then begins with what the file is called after.
const BEGUN: &str = ".service\"|created";

/// What the program that is run again is told: the runtime to use, and the steps to end at.
const NAMED: &str = "TRIQ_TEST_UNFINISHED_RUNTIME";
const ENDS: &str = "TRIQ_TEST_UNFINISHED_ENDS";
/// What it ends with when it has ended in the middle.
const ENDED: i32 = 7;

/// Ends the program when iceoryx2 has logged each of the steps, in turn.
struct Ends {
    steps: Vec<String>,
    logged: AtomicUsize,
}

impl iceoryx2_log::Log for Ends {
    fn log(&self, _: LogLevel, origin: Arguments, message: Arguments) {
        let said = format!("{origin} {message}");
        let logged = self.logged.load(Ordering::Acquire);
        if self.steps[logged].split('|').all(|word| said.contains(word)) {
            if logged + 1 == self.steps.len() {
                // As a program that is killed ends: at once, and letting go of nothing.
                std::process::exit(ENDED);
            }
            let _ = self.logged.compare_exchange(logged, logged + 1, Ordering::AcqRel, Ordering::Acquire);
        }
    }
}

/// This test run again, as a program that uses a runtime of that name and ends in the middle:
/// when iceoryx2 has logged each of the steps, in turn. What it ended with.
fn ended(name: &str, steps: &[String]) -> Option<i32> {
    let itself = std::env::current_exe().expect("this program");
    let ended = Command::new(itself)
        .args(["--exact", "a_service_that_a_program_was_removing_as_it_ended_is_made_anew"])
        .envs([(NAMED, name), (ENDS, &steps.join("\n")), ("IOX2_LOG_LEVEL", "trace")])
        .output()
        .expect("run this test again");
    ended.status.code()
}

#[test]
fn a_service_that_a_program_was_removing_as_it_ended_is_made_anew() {
    // Run again, this is the program that ends in the middle.
    if let (Ok(name), Ok(steps)) = (std::env::var(NAMED), std::env::var(ENDS)) {
        let ends = Ends { steps: steps.lines().map(str::to_owned).collect(), logged: AtomicUsize::new(0) };
        assert!(set_logger(Box::leak(Box::new(ends))), "nothing was logged yet");
        used(&name).expect("a runtime to use");
        return;
    }
    let _turn = turn();

    // Every service a runtime makes, by the end of its name: the wake-ups of a pool, the two
    // it is asked through, and the two of an output. Of two with one name, the one that is
    // removed first and the one that is removed second.
    let services = [("_executor/main-0", 1), ("_control", 1), ("_control", 2), ("imu/output", 1), ("imu/output", 2)];
    // And the two places to end at: with the service marked as going and nothing of it removed
    // yet, and with only the file that describes it left.
    let cases = services.iter().flat_map(|service| [FORGOTTEN, EMPTIED].map(|step| (service, step)));
    std::thread::scope(|scope| {
        for ((service, nth), step) in cases {
            scope.spawn(move || {
                let name = unique("unfinished");
                let mut steps = vec![format!("{GOING}{name}/{service} ("); *nth];
                steps.push(step.to_owned());
                let case = format!("{service}, removed as number {nth} of its name, ended at `{step}`");
                assert_eq!(ended(&name, &steps), Some(ENDED), "{case}: the program did not end in the middle");
                assert!(!left_of(&name).is_empty(), "{case}: something of the service is left");

                // A runtime of that name starts, and all of it works. Let go of again, nothing
                // is left of it: neither of what was made anew nor of what was there before.
                let (worked, left) = (used(&name), left_of(&name));
                tidy(&name);
                worked.unwrap_or_else(|error| panic!("{case}: {error}"));
                assert_eq!(left, [], "{case}");
            });
        }
    });
}

/// [`services`], where a variable has that name.
fn left_of(runtime: &str) -> Vec<(String, usize)> {
    services(runtime)
}

#[test]
fn what_clears_a_service_away_leaves_one_that_a_program_holds() -> triq::Result {
    // triq asks iceoryx2 to take its own program out of a service it could not open. iceoryx2
    // then looks whether any program is left in the service, and removes it if none is. That
    // it leaves a service alone that some program holds is what makes the asking harmless,
    // whatever became of the service since it was refused.
    let name = unique("held");
    let runtime = Runtime::builder(&name).pool("main", 1).start()?;
    let before = services(&name);
    assert!(before.iter().all(|(_, held)| *held == 1) && before.len() == 3, "{before:?}");

    let other = NodeBuilder::new().create::<Svc>()?;
    for (service, pattern) in [
        ("_executor/main-0", MessagingPattern::Event),
        ("_control", MessagingPattern::Event),
        ("_control", MessagingPattern::RequestResponse),
    ] {
        let service = ServiceName::new(&format!("{name}/{service}"))?;
        let hash = ServiceHash::new::<<Svc as Service>::ServiceNameHasher>(&service, pattern);
        Svc::__internal_remove_node_from_service(other.id(), &hash, other.config())?;
    }
    assert_eq!(services(&name), before);
    assert_eq!(Remote::open(&name)?.inventory()?.runtime, name);
    triq::release();
    drop(runtime);
    Ok(())
}

#[test]
fn what_programs_left_unfinished_is_cleared_away_when_triq_is_asked_to_mend() -> triq::Result {
    let _turn = turn();
    // A runtime that runs all the while.
    let held = unique("held");
    let runtime = Runtime::builder(&held).pool("main", 1).start()?;
    let before = services(&held);

    // Every service a runtime makes, by the end of its name and its kind.
    let made = [
        ("_executor/main-0", MessagingPattern::Event),
        ("_control", MessagingPattern::RequestResponse),
        ("_control", MessagingPattern::Event),
        ("imu/output", MessagingPattern::Event),
        ("imu/output", MessagingPattern::PublishSubscribe),
    ];
    // A program that ends while it makes one leaves the file that was to describe the service.
    let making = |service: &str, kind: MessagingPattern| {
        let name = unique("making");
        let service = ServiceName::new(&format!("{name}/{service}")).expect("a name");
        let hash = ServiceHash::new::<<Svc as Service>::ServiceNameHasher>(&service, kind);
        let file = format!("{}.service", hash.as_str());
        let steps = [format!("{}{BEGUN}", hash.as_str())];
        assert_eq!(ended(&name, &steps), Some(ENDED), "{service}: the program did not end in the middle");
        (name, file)
    };
    let (unmade, unremoved) = std::thread::scope(|scope| {
        let unmade = made.map(|(service, kind)| {
            scope.spawn(move || {
                let (name, file) = making(service, kind);
                // triq does not get past that by itself. No runtime of that name starts, and it
                // is told what does clear the service away.
                let refused = used(&name).expect_err("a runtime started").to_string();
                assert!(refused.contains("HangsInCreation") && refused.contains("triq mend"), "{service}: {refused}");
                (name, file)
            })
        });
        // And two programs that ended while removing a service, of runtimes that nobody starts again.
        let unremoved = [FORGOTTEN, EMPTIED].map(|step| {
            scope.spawn(move || {
                let name = unique("removing");
                let steps = [format!("{GOING}{name}/imu/output ("), step.to_owned()];
                assert_eq!(ended(&name, &steps), Some(ENDED), "{step}: the program did not end in the middle");
                assert!(!left_of(&name).is_empty(), "{step}: something of the service is left");
                name
            })
        });
        (
            unmade.map(|thread| thread.join().expect("a thread")),
            unremoved.map(|thread| thread.join().expect("a thread")),
        )
    });

    // Asked to mend the machine, triq clears all of them away, and says which: a service by its
    // name, and one that was still being made, which has none yet, by its file.
    let cleared = triq::mend()?;
    for (name, file) in &unmade {
        let said = cleared.iter().find(|said| said.ends_with(file));
        assert!(said.is_some_and(|file| !Path::new(file).exists()), "{name}: {cleared:?}");
        // A runtime of that name starts now, and all of it works. Let go of again, nothing is left of it.
        used(name)?;
        assert_eq!(left_of(name), [], "{name}");
    }
    for name in &unremoved {
        assert!(cleared.contains(&format!("{name}/imu/output")), "{name}: {cleared:?}");
        assert_eq!(left_of(name), [], "{name}");
    }
    // What a program holds is left as it is. And with nothing unfinished, nothing is cleared away.
    assert_eq!(services(&held), before);
    assert_eq!(Remote::open(&held)?.inventory()?.runtime, held);
    assert_eq!(triq::mend()?, Vec::<String>::new());

    // The tool does the same when it is told to, and prints what it cleared away.
    let (name, file) = making("_control", MessagingPattern::RequestResponse);
    let mend = || {
        let told = Command::new(env!("CARGO_BIN_EXE_triq")).arg("mend").output().expect("run the tool");
        assert!(told.status.success(), "{}", String::from_utf8_lossy(&told.stderr));
        String::from_utf8_lossy(&told.stdout).into_owned()
    };
    let printed = mend();
    assert!(printed.lines().any(|line| line.starts_with("cleared ") && line.ends_with(&file)), "{printed}");
    assert_eq!(mend(), "nothing was left unfinished\n");
    used(&name)?;
    triq::release();
    drop(runtime);
    Ok(())
}
