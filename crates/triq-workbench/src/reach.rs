//! The workbench within reach of a `triq` command.
//!
//! The workbench looks at runtimes, and with this it is one: called `workbench`, with one node,
//! `recorder`, whose settings are what the recorder's button and what is beside it say. So the
//! tool that changes any node's settings changes these: `triq change workbench/recorder
//! '{"recording": true}'` presses the button, from a script or from another machine's shell.
use crate::charts::Charts;
use crate::recording::Recorder;
use triq::LocalNodes;
use triq::prelude::*;

/// The kind of the recorder's node, and what the node is called.
const RECORDER: &str = "recorder";

/// What the recorder sends: how many messages the recording that is on has written by now.
/// A script that began a recording sees there that it goes on; and a node is there for as
/// long as it has a port.
#[derive(Ports)]
pub struct RecorderPorts {
    pub written: Output<u64>,
}

pub struct Reach {
    runtime: Runtime,
    nodes: LocalNodes<RecorderPorts, Recorder>,
    /// The recorder's settings as the node and the button last agreed on them.
    agreed: Recorder,
    /// How many messages it last said were written.
    said: Option<u64>,
}

impl Reach {
    /// The workbench's runtime, under its own name: `workbench`, or with a number after it
    /// where another workbench on the machine has that.
    pub fn open() -> triq::Result<Self> {
        Self::open_as("workbench")
    }

    /// The same under another name, or that name with the first number that leaves it free.
    pub fn open_as(name: &str) -> triq::Result<Self> {
        let names = std::iter::once(name.to_owned()).chain((2..10).map(|number| format!("{name}{number}")));
        let mut refused = None;
        for name in names {
            match Runtime::new(&name) {
                Ok(runtime) => {
                    let nodes = runtime.local_nodes(RECORDER)?;
                    return Ok(Self { runtime, nodes, agreed: Recorder::default(), said: None });
                }
                Err(error) => refused = Some(error),
            }
        }
        Err(refused.expect("a name that was tried"))
    }

    pub fn name(&self) -> &str {
        self.runtime.name()
    }

    /// Put the node and the button in step. What a command changed in the node's settings
    /// since they last agreed is told to the recorder; what the button changed is told to the
    /// node, which reports it from then on. `written` is how many messages the recording that
    /// is on has written, which the node sends when it has changed. Call it with every frame.
    pub fn sync(&mut self, charts: &mut Charts, written: Option<u64>) {
        self.nodes.serve();
        // There is one recorder: another of its kind is let go of, which ends it.
        self.nodes.nodes.retain(|name, _| name == RECORDER);
        let shown = charts.recorder();
        let Some(node) = self.nodes.nodes.get(RECORDER) else {
            // It is made as the workbench starts, and again if it was removed, as the button stands.
            let settings = serde_json::to_value(&shown).unwrap_or_default();
            if let Err(error) = self.runtime.spawn_kind(RECORDER, RECORDER, Placement::Dedicated, settings) {
                eprintln!("triq-workbench: its recorder could not be made a node: {error}");
            }
            self.agreed = shown;
            return;
        };
        if let Some(count) = written.filter(|_| written != self.said) {
            _ = node.ports.written.send(count);
        }
        self.said = written;
        if node.params != self.agreed {
            self.agreed = node.params.clone();
            charts.set_recorder(self.agreed.clone());
        } else if shown != self.agreed {
            let settings = serde_json::to_value(&shown).unwrap_or_default();
            if self.runtime.set_params(RECORDER, settings).is_ok() {
                self.agreed = shown;
            }
        }
    }
}
