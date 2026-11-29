//! A small machine for the workbench tests to look at. Included with `#[path]`.
#![allow(dead_code)]
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use triq::prelude::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, ZeroCopySend, Fields)]
#[repr(C)]
#[type_name("Pose")]
pub struct Pose {
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
}

#[derive(Ports)]
pub struct ImuPorts {
    pub pose: Output<Pose>,
}

#[derive(Ports)]
pub struct FilterPorts {
    pub raw: Input<Pose>,
    pub smooth: Output<Pose>,
}

#[derive(Ports)]
pub struct ViewerPorts {
    pub pose: Input<Pose>,
    pub image: Input<[u8]>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct FilterParams {
    pub alpha: f32,
}

impl Default for FilterParams {
    fn default() -> Self {
        Self { alpha: 0.25 }
    }
}

pub struct Filter {
    alpha: f32,
}

impl Node for Filter {
    type Ports = FilterPorts;
    type Params = FilterParams;
    fn new(params: FilterParams) -> triq::Result<Self> {
        Ok(Self { alpha: params.alpha })
    }
    fn set_params(&mut self, params: FilterParams) -> triq::Result {
        self.alpha = params.alpha;
        Ok(())
    }
    fn run(&mut self, ports: &mut FilterPorts) -> triq::Result {
        while let Some(pose) = ports.raw.recv()? {
            let mut smooth = *pose;
            smooth.translation[0] *= self.alpha;
            ports.smooth.send(smooth)?;
        }
        Ok(())
    }
}

pub fn unique(tag: &str) -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!("w{}-{}-{tag}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

pub fn wait_for(mut done: impl FnMut() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    done()
}

/// Two programs' worth of nodes: a robot with a sensor and a filter, and a desk with a viewer.
pub struct Scene {
    pub robot: Runtime,
    pub desk: Runtime,
    pub imu: ImuPorts,
    pub viewer: ViewerPorts,
}

impl Scene {
    pub fn new() -> triq::Result<Self> {
        let robot = Runtime::builder(&unique("robot")).pool("dsp", 2).start()?;
        robot.register::<Filter>("filter")?;
        let imu: ImuPorts = robot.attach("imu")?;
        robot.spawn_kind("filter", "smoother", Placement::pool("dsp"), serde_json::json!({ "alpha": 0.5 }))?;
        robot.connect("imu/pose", "smoother/raw")?;

        let desk = Runtime::new(&unique("desk"))?;
        let viewer: ViewerPorts = desk.attach("viewer")?;
        // Its other input, for images, is connected to nothing.
        desk.connect(&format!("{}/smoother/smooth", robot.name()), "viewer/pose")?;
        // A connection is live a moment after it was asked for. A test begins when both are.
        let live = |runtime: &Runtime, node: &str| {
            let nodes = runtime.inventory().nodes;
            let node = nodes.iter().find(|info| info.name == node).expect("the node");
            node.inputs[0].sources.iter().any(|source| source.connected)
        };
        assert!(wait_for(|| live(&robot, "smoother") && live(&desk, "viewer")), "the scene's connections are live");
        Ok(Self { robot, desk, imu, viewer })
    }

    /// What the two runtimes report, the desk first.
    pub fn inventories(&self) -> Vec<triq::Inventory> {
        vec![self.desk.inventory(), self.robot.inventory()]
    }
}

/// The machine as it reads once a sample has gone all the way through, sent as the reading was
/// taken: what comes after is timed from that sample. A port's first samples have no rate,
/// since there is none before them to time them from.
pub fn primed(scene: &Scene) -> triq::Result<Vec<triq::Inventory>> {
    scene.imu.pose.send(Pose::default())?;
    assert!(wait_for(|| scene.viewer.pose.recv().expect("recv").is_some()), "the sample went all the way");
    let read = scene.inventories();
    let nothing_yet: Vec<triq::Inventory> =
        read.iter().map(|read| triq::Inventory { nodes: Vec::new(), ..read.clone() }).collect();
    Ok(later(&nothing_yet, read, [Duration::ZERO; 2]))
}

/// Pretend each runtime took its second reading this long after its first, and that the
/// newest sample of every port that sent or heard something since was sent just as it did.
/// A port with nothing new has its newest sample from when it was sent, as before.
pub fn later(
    before: &[triq::Inventory],
    mut after: Vec<triq::Inventory>,
    elapsed: [Duration; 2],
) -> Vec<triq::Inventory> {
    for ((after, before), elapsed) in after.iter_mut().zip(before).zip(elapsed) {
        after.taken_ns = before.taken_ns + elapsed.as_nanos() as u64;
        // What each counter of the first reading was at, and when its newest sample was sent.
        let was = |port: String| {
            let nodes = before.nodes.iter();
            let found = nodes.flat_map(|node| {
                let heard = node.inputs.iter().flat_map(move |input| {
                    input.sources.iter().map(move |source| {
                        (
                            format!("{}/{}<{}", node.name, input.port.name, source.output),
                            source.received,
                            source.sent_ns,
                        )
                    })
                });
                heard.chain(node.outputs.iter().map(|output| (output.service.clone(), output.sent, output.sent_ns)))
            });
            found.into_iter().find(|(name, _, _)| *name == port).map_or((0, 0), |(_, count, sent)| (count, sent))
        };
        for node in &mut after.nodes {
            for input in &mut node.inputs {
                for source in &mut input.sources {
                    let (count, sent) = was(format!("{}/{}<{}", node.name, input.port.name, source.output));
                    source.sent_ns = if source.received > count { after.taken_ns } else { sent };
                }
            }
            for output in &mut node.outputs {
                let (count, sent) = was(output.service.clone());
                output.sent_ns = if output.sent > count { after.taken_ns } else { sent };
            }
        }
    }
    after
}
