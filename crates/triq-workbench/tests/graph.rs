//! Turning what the runtimes report into the drawing: one card per node, one wire per connection.
#[path = "support/scene.rs"]
mod scene;
use scene::*;
use std::collections::BTreeSet;
use triq::prelude::*;
use triq_workbench::egui::{Rect, pos2};
use triq_workbench::graph::{self, Card, Place, Places};
use triq_workbench::snarl::Snarl;

#[derive(Ports)]
#[allow(dead_code)]
struct WidePorts {
    a_port_with_quite_a_long_name_in: Input<Pose>,
    a_port_with_quite_a_long_name_out: Output<Pose>,
}

fn keys(snarl: &Snarl<Card>) -> Vec<String> {
    let mut keys: Vec<String> = snarl.nodes().map(Card::key).collect();
    keys.sort();
    keys
}

fn sorted<const N: usize>(mut names: [String; N]) -> Vec<String> {
    names.sort();
    names.to_vec()
}

/// Wires as `output -> input` names.
fn wires(snarl: &Snarl<Card>) -> Vec<String> {
    let mut wires: Vec<String> = snarl
        .wires()
        .map(|(from, to)| format!("{} -> {}", snarl[from.node].output(from.output), snarl[to.node].input(to.input)))
        .collect();
    wires.sort();
    wires
}

#[test]
fn every_node_becomes_a_card_and_every_live_connection_a_wire() -> triq::Result {
    let scene = Scene::new()?;
    let (robot, desk) = (scene.robot.name(), scene.desk.name());
    let mut snarl = Snarl::new();
    graph::sync(&mut snarl, &scene.inventories());

    assert_eq!(keys(&snarl), sorted([format!("{desk}/viewer"), format!("{robot}/imu"), format!("{robot}/smoother")]));
    assert_eq!(
        wires(&snarl),
        sorted([
            format!("{robot}/imu/pose -> {robot}/smoother/raw"),
            format!("{robot}/smoother/smooth -> {desk}/viewer/pose")
        ])
    );
    Ok(())
}

#[test]
fn syncing_again_follows_the_machine_and_keeps_what_the_user_arranged() -> triq::Result {
    let scene = Scene::new()?;
    let (robot, desk) = (scene.robot.name().to_owned(), scene.desk.name().to_owned());
    let mut snarl = Snarl::new();
    graph::sync(&mut snarl, &scene.inventories());

    // The user drags a card somewhere.
    let (id, _) = snarl.nodes_ids_data().find(|(_, node)| node.value.name() == "imu").unwrap();
    let chosen = triq_workbench::egui::pos2(777.0, 555.0);
    snarl.get_node_info_mut(id).unwrap().pos = chosen;

    // Meanwhile the machine changes: data flows, a connection goes, a node goes, a node comes.
    scene.imu.pose.send(Pose::default())?;
    assert!(wait_for(|| scene.viewer.pose.recv().unwrap().is_some()));
    scene.desk.disconnect(&format!("{robot}/smoother/smooth"), "viewer/pose")?;
    scene.robot.spawn_kind("filter", "second", triq::Placement::Dedicated, serde_json::json!(null))?;
    scene.robot.connect("imu/pose", "second/raw")?;
    graph::sync(&mut snarl, &scene.inventories());

    assert_eq!(snarl.get_node_info(id).unwrap().pos, chosen, "a card stays where it was put");
    assert_eq!(snarl[id].node().expect("a node").outputs[0].sent, 1, "counters are fresh");
    assert_eq!(
        wires(&snarl),
        sorted([
            format!("{robot}/imu/pose -> {robot}/second/raw"),
            format!("{robot}/imu/pose -> {robot}/smoother/raw")
        ])
    );

    scene.robot.remove("smoother")?;
    graph::sync(&mut snarl, &scene.inventories());
    assert_eq!(keys(&snarl), sorted([format!("{desk}/viewer"), format!("{robot}/imu"), format!("{robot}/second")]));
    assert_eq!(wires(&snarl), [format!("{robot}/imu/pose -> {robot}/second/raw")]);

    // A whole program going away takes its cards with it.
    graph::sync(&mut snarl, &[scene.desk.inventory()]);
    assert_eq!(keys(&snarl), [format!("{desk}/viewer")]);
    assert!(wires(&snarl).is_empty());
    Ok(())
}

#[test]
fn new_cards_are_laid_out_left_to_right_without_overlapping() -> triq::Result {
    let scene = Scene::new()?;
    let mut snarl = Snarl::new();
    graph::sync(&mut snarl, &scene.inventories());
    let position = |name: &str| snarl.nodes_pos().find(|(_, card)| card.name() == name).unwrap().0;
    assert!(position("imu").x < position("smoother").x, "a source is left of what it feeds");
    assert!(position("smoother").x < position("viewer").x);

    // Three more sources share the first column.
    let _more: Vec<ImuPorts> = (0..3).map(|i| scene.robot.attach(&format!("extra{i}"))).collect::<triq::Result<_>>()?;
    graph::sync(&mut snarl, &scene.inventories());
    let cards: Vec<_> =
        snarl.nodes_pos().map(|(pos, card)| (card.key(), Rect::from_min_size(pos, graph::size(card)))).collect();
    assert_eq!(cards.len(), 6);
    for (index, (name, card)) in cards.iter().enumerate() {
        for (other_name, other) in &cards[index + 1..] {
            assert!(!card.intersects(*other), "{name} and {other_name} overlap");
        }
    }

    // A card with long port names is wider, and what it feeds keeps clear of it.
    let wide: WidePorts = scene.robot.attach("wide")?;
    let _fed: WidePorts = scene.robot.attach("fed")?;
    scene.robot.connect("wide/a_port_with_quite_a_long_name_out", "fed/a_port_with_quite_a_long_name_in")?;
    graph::sync(&mut snarl, &scene.inventories());
    let card = |name: &str| {
        let (pos, card) = snarl.nodes_pos().find(|(_, card)| card.name() == name).unwrap();
        Rect::from_min_size(pos, graph::size(card))
    };
    assert!(card("wide").width() > card("imu").width());
    assert!(card("wide").right() < card("fed").left(), "with room for the wire between them");
    drop(wide);
    Ok(())
}

#[test]
fn only_ports_of_the_same_message_type_can_be_wired() -> triq::Result {
    let scene = Scene::new()?;
    let inventory = scene.desk.inventory();
    let viewer = &inventory.nodes[0];
    let (pose, image) = (&viewer.inputs[0].port, &viewer.inputs[1].port);
    let robot = scene.robot.inventory();
    let imu_pose = &robot.nodes.iter().find(|node| node.name == "imu").unwrap().outputs[0].port;
    assert!(graph::compatible(imu_pose, pose));
    assert!(!graph::compatible(imu_pose, image));
    // The same data with a header beside it is another message type.
    let headed = triq::PortSpec {
        message: triq::MessageType { header: "Frame".into(), ..image.message.clone() },
        ..imu_pose.clone()
    };
    assert!(!graph::compatible(&headed, image));
    // And an input is wired to an output, not to another input.
    assert!(!graph::compatible(pose, pose));
    Ok(())
}

#[test]
fn tidying_puts_every_card_right_of_what_feeds_it() -> triq::Result {
    let scene = Scene::new()?;
    let mut snarl = Snarl::new();
    graph::sync(&mut snarl, &scene.inventories());
    // A node that is wired only after it appeared was placed as if it stood alone.
    scene.robot.spawn_kind("filter", "late", triq::Placement::Dedicated, serde_json::json!(null))?;
    graph::sync(&mut snarl, &scene.inventories());
    scene.robot.connect("smoother/smooth", "late/raw")?;
    graph::sync(&mut snarl, &scene.inventories());
    let position = |snarl: &Snarl<Card>, name: &str| snarl.nodes_pos().find(|(_, card)| card.name() == name).unwrap().0;
    assert!(position(&snarl, "late").x < position(&snarl, "smoother").x);

    graph::tidy(&mut snarl);
    assert!(position(&snarl, "imu").x < position(&snarl, "smoother").x);
    assert!(position(&snarl, "smoother").x < position(&snarl, "late").x);
    assert_eq!(position(&snarl, "late").x, position(&snarl, "viewer").x, "both are fed by the smoother");
    assert_ne!(position(&snarl, "late").y, position(&snarl, "viewer").y);
    Ok(())
}

/// A machine of its own for tidying: a runtime whose nodes are made and wired as a test says.
struct Wired {
    runtime: Runtime,
    _sources: Vec<ImuPorts>,
}

impl Wired {
    /// Sources, which only send; filters, each with an input and an output; and wires, each
    /// from the output of one to the input of another.
    fn new(sources: &[&str], filters: &[&str], wires: &[(&str, &str)]) -> triq::Result<Self> {
        let runtime = Runtime::new(&unique("wired"))?;
        runtime.register::<Filter>("filter")?;
        let sources = sources.iter().map(|name| runtime.attach(name)).collect::<triq::Result<Vec<ImuPorts>>>()?;
        for name in filters {
            runtime.spawn_kind("filter", name, triq::Placement::Dedicated, serde_json::json!({ "alpha": 0.5 }))?;
        }
        for (from, to) in wires {
            let output = if filters.contains(from) { "smooth" } else { "pose" };
            runtime.connect(&format!("{from}/{output}"), &format!("{to}/raw"))?;
        }
        Ok(Self { runtime, _sources: sources })
    }

    /// The cards of it, tidied: each by its name with where it is, as large as it is taken to be.
    fn tidied(&self) -> std::collections::BTreeMap<String, Rect> {
        let mut snarl = Snarl::new();
        graph::sync(&mut snarl, &[self.runtime.inventory()]);
        graph::tidy(&mut snarl);
        snarl
            .nodes_pos()
            .map(|(pos, card)| (card.name().to_owned(), Rect::from_min_size(pos, graph::size(card))))
            .collect()
    }
}

#[test]
fn tidying_puts_cards_in_columns_and_what_talks_together_side_by_side() -> triq::Result {
    // Three things on one machine that have nothing to do with each other: a world and what
    // draws its bodies; a pad, its pilot, and a vehicle the pilot flies and hears from, which
    // is a loop; and a recorder that nothing is wired to.
    let wired = Wired::new(
        &["world", "pad", "recorder"],
        &["bodies", "pilot", "vehicle"],
        &[("world", "bodies"), ("pad", "pilot"), ("pilot", "vehicle"), ("vehicle", "pilot")],
    )?;
    let cards = wired.tidied();
    let all: Vec<(&String, &Rect)> = cards.iter().collect();
    for (index, (name, card)) in all.iter().enumerate() {
        for (other_name, other) in &all[index + 1..] {
            assert!(!card.expand(10.0).intersects(**other), "{name} and {other_name} are over each other: {cards:#?}");
        }
    }
    // What feeds a card is a column to its left, with room for wires between; and of the
    // loop one wire goes back, from the vehicle to the pilot that the pad feeds.
    for (from, to) in [("world", "bodies"), ("pad", "pilot"), ("pilot", "vehicle")] {
        assert!(cards[from].right() + 60.0 < cards[to].left(), "{from} is left of {to}: {cards:#?}");
    }
    // Two cards that only talk to each other stand side by side, their wire level: and none
    // of the others' cards is between them, nor their wires across.
    let pin = |card: &Rect| card.top();
    assert_eq!(pin(&cards["world"]), pin(&cards["bodies"]));
    assert_eq!(pin(&cards["pad"]), pin(&cards["pilot"]));
    let block = |names: &[&str]| {
        let tops = names.iter().map(|name| cards[*name].top());
        let bottoms = names.iter().map(|name| cards[*name].bottom());
        (tops.fold(f32::MAX, f32::min), bottoms.fold(f32::MIN, f32::max))
    };
    let (flying, drawing, alone) =
        (block(&["pad", "pilot", "vehicle"]), block(&["world", "bodies"]), block(&["recorder"]));
    assert!(flying.1 < drawing.0 && drawing.1 < alone.0, "one under another, the largest first: {cards:#?}");
    Ok(())
}

#[test]
fn tidying_gives_every_step_of_a_chain_a_column_of_its_own() -> triq::Result {
    // A source that feeds every step of a chain, as a vehicle's state feeds every node of its
    // stack, and from the last step back to the first, as the stack drives the vehicle.
    let wired = Wired::new(
        &[],
        &["body", "manager", "follower", "cascade"],
        &[("body", "manager"), ("manager", "follower"), ("follower", "cascade"), ("cascade", "body")],
    )?;
    let cards = wired.tidied();
    // One wire of the loop goes back: the one into the card that feeds the most, which is
    // then the first. Each of the others is a column on from what feeds it, at one height.
    let columns: Vec<f32> = ["body", "manager", "follower", "cascade"].map(|name| cards[name].left()).to_vec();
    assert!(columns.windows(2).all(|pair| pair[0] + 100.0 < pair[1]), "{cards:#?}");
    let tops: BTreeSet<i64> = cards.values().map(|card| card.top() as i64).collect();
    assert_eq!(tops.len(), 1, "a chain is level: {cards:#?}");

    // Two that are fed by one card share a column, one under the other, in the order of
    // what feeds them where that tells them apart.
    let wired = Wired::new(
        &["first", "second"],
        &["one", "two", "both"],
        &[("first", "one"), ("second", "two"), ("one", "both"), ("two", "both")],
    )?;
    let cards = wired.tidied();
    assert_eq!(cards["one"].left(), cards["two"].left());
    assert_eq!(
        cards["first"].top() < cards["second"].top(),
        cards["one"].top() < cards["two"].top(),
        "wires do not cross: {cards:#?}"
    );
    assert!(
        cards["one"].bottom().min(cards["two"].bottom()) + 30.0 < cards["one"].top().max(cards["two"].top()),
        "{cards:#?}"
    );
    assert!(cards["both"].left() > cards["one"].right() + 60.0);
    Ok(())
}

#[test]
fn tidying_puts_a_card_under_what_feeds_it_where_that_keeps_wires_short() -> triq::Result {
    // A vehicle whose state every step of its stack hears: a manager, which a planner feeds
    // too, a follower that the manager feeds, and a controller that the follower feeds and
    // that drives the vehicle. With every step a column on from the last, the vehicle's wire
    // to the last step would pass the others by, and the wire back would pass them all.
    let wired = Wired::new(
        &["planner"],
        &["body", "manager", "follower", "cascade"],
        &[
            ("body", "manager"),
            ("body", "follower"),
            ("body", "cascade"),
            ("planner", "manager"),
            ("manager", "follower"),
            ("follower", "cascade"),
            ("cascade", "body"),
        ],
    )?;
    let cards = wired.tidied();
    // The three steps are one column, a column on from the vehicle: each under the one that
    // feeds it, with room between the two for the wire from the one to the other.
    let steps = ["manager", "follower", "cascade"].map(|name| cards[name]);
    assert!(steps.iter().all(|step| step.left() == steps[0].left()), "one column: {cards:#?}");
    assert!(cards["body"].right() + 60.0 < steps[0].left(), "{cards:#?}");
    assert!(steps.windows(2).all(|pair| pair[0].bottom() + 50.0 < pair[1].top()), "one under another: {cards:#?}");
    // The vehicle is level with the middle one of the three it feeds, and the planner with
    // the manager, which is all that it feeds: a card that nothing feeds is level with what it feeds.
    let level = |one: &str, other: &str| (cards[one].top() - cards[other].top()).abs() < 1.0;
    assert!(level("body", "follower") && level("planner", "manager"), "{cards:#?}");
    assert!(cards["planner"].bottom() + 30.0 < cards["body"].top(), "{cards:#?}");
    Ok(())
}

#[test]
fn a_chart_times_a_rate_by_when_the_samples_were_sent() -> triq::Result {
    // 29 samples between two readings half a second apart. Their send times say sixty a
    // second; the time between the readings would say 58. `triq::Rates` goes by the first,
    // and so do the points a chart draws.
    let scene = Scene::new()?;
    scene.imu.pose.send(Pose::default())?;
    assert!(wait_for(|| scene.viewer.pose.recv().expect("recv").is_some()));
    let first = scene.inventories();
    let mut second = first.clone();
    for inventory in &mut second {
        inventory.taken_ns += 500_000_000;
        for node in &mut inventory.nodes {
            for source in
                node.inputs.iter_mut().flat_map(|input| &mut input.sources).filter(|source| source.sent_ns > 0)
            {
                (source.received, source.sent_ns) = (source.received + 29, source.sent_ns + 29 * 1_000_000_000 / 60);
            }
        }
    }
    let robot = scene.robot.name();
    let mut history = triq_workbench::history::History::default();
    history.record(&first);
    history.record(&second);
    let filtered =
        triq_workbench::history::Connection { to: format!("{robot}/smoother/raw"), from: format!("{robot}/imu/pose") };
    assert!((history.latest(&filtered).expect("a point").rate - 60.0).abs() < 1e-6);
    Ok(())
}

#[test]
fn a_card_that_comes_back_is_put_where_it_was() -> triq::Result {
    let scene = Scene::new()?;
    let (mut snarl, mut places) = (Snarl::new(), Places::new());
    graph::sync_with(&mut snarl, &scene.inventories(), &mut places, 100);
    let position =
        |snarl: &Snarl<Card>, name: &str| snarl.nodes_pos().find(|(_, card)| card.name() == name).map(|found| found.0);
    let laid_out = position(&snarl, "imu").unwrap();

    // The user moves the smoother's card.
    let put = pos2(700.0, 420.0);
    for (_, drawn) in snarl.nodes_ids_data_mut().filter(|(_, drawn)| drawn.value.name() == "smoother") {
        drawn.pos = put;
    }
    // The robot's program stops: its cards go, and where they were is remembered.
    graph::sync_with(&mut snarl, &[scene.desk.inventory()], &mut places, 200);
    assert_eq!(position(&snarl, "smoother"), None);
    let smoother = format!("{}/smoother", scene.robot.name());
    assert_eq!(places[&smoother], Place { at: [700.0, 420.0], seen: 200 });

    // It runs again. The card is where the user put it, and a card that was never moved is where it was.
    graph::sync_with(&mut snarl, &scene.inventories(), &mut places, 300);
    assert_eq!((position(&snarl, "smoother"), position(&snarl, "imu")), (Some(put), Some(laid_out)));
    assert_eq!(places[&smoother].seen, 300, "and it was seen again just now");

    // A node that was never there before is laid out as always.
    scene.robot.spawn_kind("filter", "late", triq::Placement::Dedicated, serde_json::json!(null))?;
    graph::sync_with(&mut snarl, &scene.inventories(), &mut places, 400);
    assert!(position(&snarl, "late").is_some_and(|place| place != put));
    Ok(())
}

#[test]
fn only_the_cards_seen_last_are_remembered() {
    // Programs come and go under names that are never used again; their cards are not kept for ever.
    let place = |seen| Place { at: [seen as f32, 0.0], seen };
    let places: Places =
        (0..graph::REMEMBERED as u64 + 10).map(|seen| (format!("run{seen}/imu"), place(seen))).collect();
    let kept = graph::remembered(&places);
    assert_eq!(kept.len(), graph::REMEMBERED);
    assert!(!kept.contains_key("run0/imu") && !kept.contains_key("run9/imu"), "the oldest ten are let go");
    assert!(kept.contains_key("run10/imu") && kept.contains_key(&format!("run{}/imu", graph::REMEMBERED + 9)));
    assert_eq!(graph::remembered(&kept), kept, "what fits is kept as it is");
}

#[test]
fn the_cards_that_feed_a_card_and_those_it_feeds_are_found_also_through_others() -> triq::Result {
    let scene = Scene::new()?;
    let (robot, desk) = (scene.robot.name(), scene.desk.name());
    // A node that is wired to nothing, and a second filter that hears the sensor as the first does.
    let _spare: ImuPorts = scene.desk.attach("spare")?;
    scene.robot.spawn_kind("filter", "beside", triq::Placement::Dedicated, serde_json::json!(null))?;
    scene.robot.connect("imu/pose", "beside/raw")?;
    // The viewer and the node without wires are at the desk, the others in the robot.
    let key = |name: &str| format!("{}/{name}", if ["viewer", "spare"].contains(&name) { desk } else { robot });
    let cards = |names: &[&str]| -> BTreeSet<String> { names.iter().map(|name| key(name)).collect() };
    let flow = |name: &str| {
        let mut snarl = Snarl::new();
        graph::sync(&mut snarl, &scene.inventories());
        graph::flow(&snarl, &key(name))
    };

    // The sensor feeds the filter and the filter the viewer: data passes through all three.
    // The second filter is not on that way: it only hears the same sensor.
    assert_eq!(flow("smoother"), cards(&["imu", "smoother", "viewer"]));
    assert_eq!(flow("viewer"), cards(&["imu", "smoother", "viewer"]));
    assert_eq!(flow("beside"), cards(&["imu", "beside"]));
    // What the sensor sends goes on to all of them.
    assert_eq!(flow("imu"), cards(&["imu", "smoother", "beside", "viewer"]));
    // A card with no wire is alone, and what is not on the drawing is nothing.
    assert_eq!(flow("spare"), cards(&["spare"]));
    assert_eq!(flow("nobody"), cards(&[]));

    // The second filter now feeds the first: it is on the way to the viewer.
    scene.robot.connect("beside/smooth", "smoother/raw")?;
    assert_eq!(flow("viewer"), cards(&["imu", "beside", "smoother", "viewer"]));
    // And the first feeds the second: wires that go round in a ring are followed once.
    scene.robot.connect("smoother/smooth", "beside/raw")?;
    assert_eq!(flow("beside"), cards(&["imu", "beside", "smoother", "viewer"]));
    Ok(())
}
