//! The page's own look at the machine, and the one thing it asks of a runtime: to shut down.
use std::time::{Duration, Instant};
use triq::prelude::*;
use triq_serve::feed::Feed;

/// Wait until `done` holds; false when three seconds pass first.
fn wait_for(mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    done()
}

#[test]
fn the_feed_sees_the_runtimes_of_the_machine_and_one_it_is_asked_to_shut_down_is_told_to() -> triq::Result {
    let name = format!("srv{}-feed", std::process::id());
    let runtime = Runtime::new(&name)?;
    let feed = Feed::start();
    let seen = |feed: &Feed| feed.machine().into_iter().find(|inventory| inventory.runtime == name);
    assert!(wait_for(|| seen(&feed).is_some()), "the runtime is seen");
    assert_eq!(seen(&feed).unwrap().pid, std::process::id());

    // What cannot be done is said, once, in words that say what was asked.
    assert_eq!(feed.said(), None);
    feed.shut_down("srv-nobody-is-called-this");
    let mut said = None;
    assert!(wait_for(|| {
        said = said.take().or_else(|| feed.said());
        said.is_some()
    }));
    let said = said.unwrap();
    assert!(said.contains("shut down srv-nobody-is-called-this") && feed.said().is_none(), "{said}");

    feed.shut_down(&name);
    assert!(wait_for(|| runtime.stopping()), "the runtime was asked to stop");
    Ok(())
}

#[derive(Ports)]
struct Bench {
    feed: Output<u64>,
    probe: Input<u64>,
}

#[test]
fn the_feed_says_how_fast_samples_pass_through_each_port() -> triq::Result {
    let name = format!("srv{}-rated", std::process::id());
    let runtime = Runtime::new(&name)?;
    let bench: Bench = runtime.attach("bench")?;
    runtime.connect("bench/feed", "bench/probe")?;
    let feed = Feed::start();
    let (sent, heard) = (format!("{name}/bench/feed"), format!("{name}/bench/probe"));
    let rate = |port: &String| feed.rates().get(port).map(|rate| rate.per_second);
    // One look at the machine says nothing of how fast. After two, a port that nothing passes
    // through has a rate of none a second.
    assert_eq!((rate(&sent), rate(&heard)), (None, None));
    assert!(wait_for(|| rate(&sent) == Some(0.0) && rate(&heard) == Some(0.0)), "{:?}", feed.rates());
    // Samples are sent, some two hundred a second, until the rates say so.
    let mut passing = || {
        bench.feed.send(7).expect("send");
        while bench.probe.recv().expect("recv").is_some() {}
        rate(&sent).is_some_and(|rate| rate > 20.0) && rate(&heard).is_some_and(|rate| rate > 20.0)
    };
    assert!(wait_for(&mut passing) || wait_for(&mut passing), "{:?}", feed.rates());
    Ok(())
}
