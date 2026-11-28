//! What the page knows of the machine, and the one thing it asks of a runtime, both off the
//! thread that answers the browser.
//!
//! One thread looks at the machine: whenever a runtime says it changed, and twice a second
//! besides, since a runtime that is killed says nothing. From one look to another it works out
//! how fast samples pass through each port. Another asks a runtime to shut down
//! when the page wants that, one at a time, so that a runtime slow to answer holds up neither
//! the answering nor the looking.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use triq::{Inventory, Remote, Watch};

/// How fast samples pass through each port, by `runtime/node/port`.
pub type Rates = BTreeMap<String, f64>;
/// How long the rates are counted over, at the least. Over less they are rough, and a change
/// that is announced just after a look at the machine leaves next to nothing to count.
const RATED: Duration = Duration::from_millis(500);

/// The machine as it was last seen, and the way to ask a runtime of it to shut down.
pub struct Feed {
    machine: Arc<Mutex<Vec<Inventory>>>,
    rates: Arc<Mutex<Rates>>,
    /// What went wrong last: a runtime that could not be asked, or the looking itself.
    said: Arc<Mutex<Option<String>>>,
    /// The names of the runtimes to shut down. None only while it is being dropped.
    asks: Option<Sender<String>>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Feed {
    pub fn start() -> Self {
        let (machine, said) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(None)));
        let (rates, stop) = (Arc::new(Mutex::new(Rates::new())), Arc::new(AtomicBool::new(false)));
        let looking = std::thread::spawn({
            let (machine, rates, said, stop) = (machine.clone(), rates.clone(), said.clone(), stop.clone());
            move || {
                let watch = Watch::new();
                // The look at the machine that the rates are counted from, with when it was.
                let mut earlier = None::<(Instant, Vec<Inventory>)>;
                while !stop.load(Ordering::Acquire) {
                    match triq::discover() {
                        Ok(mut found) => {
                            found.sort_by(|a, b| a.runtime.cmp(&b.runtime));
                            if earlier.as_ref().is_none_or(|(at, _)| at.elapsed() >= RATED) {
                                if let Some((_, before)) = &earlier {
                                    *rates.lock().unwrap() = triq::rates(before, &found);
                                }
                                earlier = Some((Instant::now(), found.clone()));
                            }
                            *machine.lock().unwrap() = found;
                        }
                        Err(error) => *said.lock().unwrap() = Some(format!("could not look at the machine: {error}")),
                    }
                    let waited = watch.as_ref().map(|watch| watch.wait(Duration::from_millis(500)));
                    if !matches!(waited, Ok(Ok(_))) {
                        std::thread::sleep(Duration::from_millis(500));
                    }
                }
                triq::release();
            }
        });
        let (asks, asked) = mpsc::channel::<String>();
        let asking = std::thread::spawn({
            let said = said.clone();
            move || {
                for runtime in asked {
                    if let Err(error) = Remote::open(&runtime).and_then(|remote| remote.shutdown()) {
                        *said.lock().unwrap() = Some(format!("could not shut down {runtime}: {error}"));
                    }
                }
                triq::release();
            }
        });
        Self { machine, rates, said, asks: Some(asks), stop, threads: vec![looking, asking] }
    }

    /// Every runtime on the machine, in the order of their names, as last seen.
    pub fn machine(&self) -> Vec<Inventory> {
        self.machine.lock().unwrap().clone()
    }

    /// How fast samples pass through each port, counted from one look at the machine to
    /// another, half a second or more after it. A port that nothing passes through has a rate
    /// of zero, and one that was not there at the look before has none yet.
    pub fn rates(&self) -> Rates {
        self.rates.lock().unwrap().clone()
    }

    /// Ask a runtime to shut down. If it cannot be asked, that is said.
    pub fn shut_down(&self, runtime: &str) {
        if let Some(asks) = &self.asks {
            let _ = asks.send(runtime.to_owned());
        }
    }

    /// What went wrong since this was last asked, if anything did.
    pub fn said(&self) -> Option<String> {
        self.said.lock().unwrap().take()
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.asks = None;
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}
