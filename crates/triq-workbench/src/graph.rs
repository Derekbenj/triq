//! From what the runtimes report to what is drawn: cards with pins down
//! their sides, and wires between the pins. Nothing here talks to a runtime
//! or to the screen.
//!
//! A card is a node, with a pin for each of its ports. Nodes can be put
//! together in a group, and a group is drawn as one card: its pins are the
//! ports of its nodes that are connected to nothing, or to something outside
//! the group, and the ports that were chosen to be shown outside it, whatever
//! they are connected to.
//!
//! The inside of a group is a drawing of its own: of its nodes, of the
//! groups inside it, each as one card again, and of two more cards that stand
//! for the outside. On those two are the ports out there, as a group's ports
//! are on its card: the outputs the group hears on the one, the inputs that
//! hear it on the other, and with them the ports of the nodes around the
//! group that are connected to nothing. So whatever can be wired to from
//! here has a pin, and every wire in the drawing is a connection, but one
//! kind: a port of the group that is shown outside has a second pin, on the
//! card for the outside, and the wire between its two pins says so: an output
//! on the card for what hears the group, an input on the card for what the
//! group hears. See [`Exposed`].
use eframe::egui::{Pos2, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use triq::{Direction, InputInfo, Inventory, NodeInfo, OutputInfo, PortSpec};
use triq_snarl::{InPinId, NodeId, OutPinId, Snarl};

/// One box on the drawing.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub kind: Kind,
    /// The pins down its left side, where wires arrive.
    pub left: Vec<Pin>,
    /// The pins down its right side, where wires leave.
    pub right: Vec<Pin>,
}

/// What a card is the card of.
// Most cards are a node's, and there are not many cards: boxing the node would save nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// One node of one runtime.
    Node { runtime: String, node: NodeInfo },
    /// A group, drawn as one card: where it is among the groups, as
    /// `outer/inner`, and every node in it and in the groups inside it,
    /// each with its runtime.
    Group { path: String, members: Vec<(String, NodeInfo)> },
    /// Inside a group: the card that all it hears from outside comes from.
    Entry { group: String },
    /// Inside a group: the card that all it sends to the outside goes to.
    Exit { group: String },
}

/// A port of a node, as a pin: on the card of its node, on the card of the
/// group its node is in, or, inside a group that its node is not in, on a
/// card that stands for the outside.
#[derive(Debug, Clone, PartialEq)]
pub struct Pin {
    pub runtime: String,
    pub node: String,
    pub port: Port,
}

/// What a runtime reports of a port.
#[derive(Debug, Clone, PartialEq)]
pub enum Port {
    Input(InputInfo),
    Output(OutputInfo),
}

impl Pin {
    pub fn spec(&self) -> &PortSpec {
        match &self.port {
            Port::Input(input) => &input.port,
            Port::Output(output) => &output.port,
        }
    }

    /// What the port is called: `runtime/node/port`.
    pub fn name(&self) -> String {
        format!("{}/{}/{}", self.runtime, self.node, self.spec().name)
    }

    /// `runtime/node`: the node it is a port of.
    pub fn owner(&self) -> String {
        format!("{}/{}", self.runtime, self.node)
    }

    /// What tells its port from every other: what the port is called, and whether it is an
    /// output. A node may have an input and an output that are called the same.
    fn end(&self) -> End {
        (self.name(), matches!(self.port, Port::Output(_)))
    }

    /// The ports whose pins on the right of cards a wire runs from, to this pin on the left of
    /// one: the outputs that an input is connected to, and the port itself. A port has a pin on
    /// the left of one card and on the right of another only where it is shown outside its
    /// group: one of the two is on a card that stands for the outside.
    fn heard(&self) -> impl Iterator<Item = End> + '_ {
        let sources = match &self.port {
            Port::Input(input) => &input.sources[..],
            Port::Output(_) => &[],
        };
        sources.iter().map(|source| (source.output.clone(), true)).chain([self.end()])
    }

    /// Whether a wire runs from this pin to another: from an output to an input that is
    /// connected to it, or between the two pins of a port that is shown outside its group.
    fn feeds(&self, to: &Pin) -> bool {
        let end = self.end();
        to.heard().any(|from| from == end)
    }
}

/// A port, by what it is called and whether it is an output: see [`Pin::end`].
type End = (String, bool);

/// What the card of a group is called across syncs. It begins with a slash,
/// which no `runtime/node` does.
pub fn group_key(group: &str) -> String {
    format!("/{group}")
}

/// What the three cards of a group are called: its own, and inside it the
/// two that stand for the outside, which begin with two slashes.
pub fn group_keys(group: &str) -> [String; 3] {
    [group_key(group), format!("//in/{group}"), format!("//out/{group}")]
}

/// The group that a group is inside of. `None` for one that is inside no other.
pub fn parent(group: &str) -> Option<&str> {
    group.rsplit_once('/').map(|(parent, _)| parent)
}

/// What a group is called among the groups beside it: the last part of `outer/inner`.
pub fn called(group: &str) -> &str {
    group.rsplit('/').next().unwrap_or(group)
}

/// A group by the group it is inside of, if any, and what it is called there.
pub fn join(parent: Option<&str>, name: &str) -> String {
    parent.map_or(name.to_owned(), |parent| format!("{parent}/{name}"))
}

/// Whether a group is `group`, or is inside it.
pub fn within(inner: &str, group: &str) -> bool {
    inner.strip_prefix(group).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Of the groups directly inside `level`, or for `None` of those that are
/// inside no other: the one that `group` is, or is inside of.
pub fn child<'a>(group: &'a str, level: Option<&str>) -> Option<&'a str> {
    let below = match level {
        Some(level) => group.strip_prefix(level)?.strip_prefix('/')?,
        None => group,
    };
    let name = below.split('/').next()?;
    Some(&group[..group.len() - below.len() + name.len()])
}

/// Where a node is once the group `from` has become `to`, if the node was in
/// `inner`, which is `from` or a group inside it. With `to` as `None` the
/// group is no more: what was in it is in no group, and the groups that
/// were inside it are inside no other.
pub fn replant(inner: &str, from: &str, to: Option<&str>) -> Option<String> {
    let rest = &inner[from.len()..];
    match to {
        Some(to) => Some(format!("{to}{rest}")),
        None => rest.strip_prefix('/').map(str::to_owned),
    }
}

impl Card {
    /// The card of a node: a pin for each of its ports.
    pub fn of(runtime: &str, node: &NodeInfo) -> Self {
        let pin = |port| Pin { runtime: runtime.to_owned(), node: node.name.clone(), port };
        Self {
            kind: Kind::Node { runtime: runtime.to_owned(), node: node.clone() },
            left: node.inputs.iter().cloned().map(Port::Input).map(pin).collect(),
            right: node.outputs.iter().cloned().map(Port::Output).map(pin).collect(),
        }
    }

    /// What identifies a card across syncs: `runtime/node` for a node.
    pub fn key(&self) -> String {
        match &self.kind {
            Kind::Node { runtime, node } => format!("{runtime}/{}", node.name),
            Kind::Group { path, .. } => group_key(path),
            Kind::Entry { group } => group_keys(group)[1].clone(),
            Kind::Exit { group } => group_keys(group)[2].clone(),
        }
    }

    /// What is written at the top of the card.
    pub fn name(&self) -> &str {
        match &self.kind {
            Kind::Node { node, .. } => &node.name,
            Kind::Group { path, .. } => called(path),
            Kind::Entry { .. } => "Group Input",
            Kind::Exit { .. } => "Group Output",
        }
    }

    /// The node, if this is the card of one.
    pub fn node(&self) -> Option<&NodeInfo> {
        match &self.kind {
            Kind::Node { node, .. } => Some(node),
            _ => None,
        }
    }

    /// The runtime of a node's card; and of a group's, if all its nodes run in one.
    pub fn runtime(&self) -> Option<&str> {
        match &self.kind {
            Kind::Node { runtime, .. } => Some(runtime),
            Kind::Group { members, .. } => {
                let (first, _) = members.first()?;
                members.iter().all(|(runtime, _)| runtime == first).then_some(first)
            }
            Kind::Entry { .. } | Kind::Exit { .. } => None,
        }
    }

    /// `runtime/node/port` of the port that a pin on the right stands for.
    pub fn output(&self, index: usize) -> String {
        self.right[index].name()
    }

    /// `runtime/node/port` of the port that a pin on the left stands for.
    pub fn input(&self, index: usize) -> String {
        self.left[index].name()
    }

    /// What the last pin of a card that stands for the outside says it is for. It is the pin
    /// of no port: a port of the group that a wire is dragged from and let go on it is shown
    /// outside the group. The outputs of the group are let go on `Group Output`, and its
    /// inputs on `Group Input`. No other card has such a pin.
    pub fn slot(&self) -> Option<&'static str> {
        match self.kind {
            Kind::Entry { .. } => Some("let an input go here to show it outside"),
            Kind::Exit { .. } => Some("let an output go here to show it outside"),
            Kind::Node { .. } | Kind::Group { .. } => None,
        }
    }

    /// What is written beside a pin: `port: Type` on the card of its node,
    /// and `node.port: Type` on a card that shows the ports of several.
    pub fn written(&self, pin: &Pin) -> String {
        let spec = pin.spec();
        match &self.kind {
            Kind::Node { .. } => format!("{}: {}", spec.name, spec.message),
            _ => format!("{}.{}: {}", pin.node, spec.name, spec.message),
        }
    }

    /// Whether a wire runs from this card to another.
    fn feeds(&self, other: &Card) -> bool {
        other.left.iter().any(|to| self.right.iter().any(|from| from.feeds(to)))
    }

    /// Whether another card has the same pins: the same ports of the same nodes.
    fn same_pins(&self, other: &Card) -> bool {
        fn ports(card: &Card) -> impl Iterator<Item = (&String, &String, &PortSpec)> {
            card.left.iter().chain(&card.right).map(|pin| (&pin.runtime, &pin.node, pin.spec()))
        }
        [self.left.len(), self.right.len()] == [other.left.len(), other.right.len()] && ports(self).eq(ports(other))
    }
}

/// Which group each node is in, by `runtime/node`. A node has room for one.
/// A group that is inside another is written with the outer one first:
/// `outer/inner`. A group is there for as long as a node says it is in it.
pub type Groups = BTreeMap<String, String>;

/// Which group each node of a machine is in, by what its runtime reports. A
/// node that is in none is not listed.
pub fn groups(inventories: &[Inventory]) -> Groups {
    let nodes = inventories.iter().flat_map(|inventory| inventory.nodes.iter().map(move |node| (inventory, node)));
    let grouped = nodes.filter(|(_, node)| !node.group.is_empty());
    grouped.map(|(inventory, node)| (format!("{}/{}", inventory.runtime, node.name), node.group.clone())).collect()
}

/// Connections that are drawn and are to go: a draft has cut them. Each is
/// an output and an input, `runtime/node/port`.
pub type Cut = BTreeSet<(String, String)>;

/// The ports that are shown outside the groups their nodes are in, whatever they are connected
/// to: each by `runtime/node/port`. A port that is connected only inside its group is the
/// group's own affair, and not on the group's card, until it is chosen to be: by letting a
/// wire from it go on the last pin of a card for the outside, inside the group. That is
/// `Group Output` for an output, which something out there is to hear as well, and `Group
/// Input` for an input, which something out there is to feed as well. The port is then on the
/// card of its group, and of every group around that one. Nothing of this is a runtime's: a
/// port is there for whatever connects to it, and this is only where the drawing has a pin for it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Exposed {
    pub outputs: BTreeSet<String>,
    pub inputs: BTreeSet<String>,
}

/// The cards to draw of a machine whose nodes are grouped so.
///
/// Outside every group, with `inside` as `None`: a card for each node that is
/// in no group, and one for each group that is inside no other. Inside a
/// group: a card for each node that is in just that group, one for each
/// group directly inside it, and the two that stand for the outside.
///
/// A group shows the ports of its nodes, and of the nodes in the groups
/// inside it, that are connected to nothing or to something outside it.
/// What is connected only within the group is its own affair.
///
/// The two cards that stand for the outside show the same of what is out
/// there: on `Group Input` the outputs that the group hears, and on `Group
/// Output` the inputs that hear it; and with them the ports that are
/// connected to nothing, of the nodes around the group. Those are the nodes
/// that the group around this one holds, or all the others if there is none.
/// The two cards are there whatever is on them: they are where a port of the
/// group is let go, to be shown outside.
pub fn cards(inventories: &[Inventory], groups: &Groups, inside: Option<&str>) -> Vec<Card> {
    cards_with(inventories, groups, inside, &Cut::new(), &Exposed::default())
}

/// [`cards`], of a machine as a draft would have it, and with some ports shown outside
/// their groups. A connection in `cut` is still drawn, but a port that has no other is
/// connected to nothing once the draft is applied, and is offered to be wired as such a
/// port is. A port in `exposed` is on the card of every group that holds its node, and is
/// offered out there as a port that is connected to nothing is; inside each of those groups
/// it is on a card for the outside as well, after the ports out there: an output on `Group
/// Output`, and an input on `Group Input`.
pub fn cards_with(
    inventories: &[Inventory],
    groups: &Groups,
    inside: Option<&str>,
    cut: &Cut,
    exposed: &Exposed,
) -> Vec<Card> {
    let nodes = || {
        let runtimes = inventories.iter();
        runtimes.flat_map(|inventory| inventory.nodes.iter().map(move |node| (inventory.runtime.as_str(), node)))
    };
    let group_of = |runtime: &str, node: &str| groups.get(&format!("{runtime}/{node}")).map(String::as_str);
    // Whether a node is in a group, or in a group inside it.
    let is_in = |of: Option<&str>, group: &str| of.is_some_and(|of| within(of, group));
    // Some of the nodes, in order of name: so their pins are, in whatever order the runtimes are listed.
    fn sorted<'a>(mut some: Vec<(&'a str, &'a NodeInfo)>) -> Vec<(&'a str, &'a NodeInfo)> {
        some.sort_by_key(|(runtime, node)| (*runtime, &node.name));
        some
    }
    let members =
        |group: &str| sorted(nodes().filter(|(runtime, node)| is_in(group_of(runtime, &node.name), group)).collect());
    // The group of the node that an output belongs to.
    let sent_from = |output: &str| {
        let mut parts = output.split('/');
        group_of(parts.next()?, parts.next()?)
    };
    // For each output, every input that hears it, with the group of its node.
    let mut heard_by: HashMap<&str, Vec<(String, Option<&str>)>> = HashMap::new();
    for (runtime, node) in nodes() {
        for input in &node.inputs {
            let name = format!("{runtime}/{}/{}", node.name, input.port.name);
            for source in &input.sources {
                heard_by.entry(&source.output).or_default().push((name.clone(), group_of(runtime, &node.name)));
            }
        }
    }
    // Whether a port is connected to nothing, not counting the connections that are to go.
    let stays = |output: &str, input: &str| cut.is_empty() || !cut.contains(&(output.to_owned(), input.to_owned()));
    let free_input = |name: &str, input: &InputInfo| !input.sources.iter().any(|source| stays(&source.output, name));
    let free_output = |output: &OutputInfo| {
        let heard = heard_by.get(output.service.as_str()).into_iter().flatten();
        !heard.into_iter().any(|(input, _)| stays(&output.service, input))
    };
    // The ports of some nodes that are wired, or can be, across the edge of a group. `across` says
    // whether a node on the other end of a connection is across it, and `offered` whether a
    // node's ports that are connected to nothing are shown as well. Inputs first, then outputs.
    let ports =
        |some: Vec<(&str, &NodeInfo)>, across: &dyn Fn(Option<&str>) -> bool, offered: &dyn Fn(&str, &str) -> bool| {
            let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
            for (runtime, node) in some {
                let pin = |port| Pin { runtime: runtime.to_owned(), node: node.name.clone(), port };
                let offered = offered(runtime, &node.name);
                for input in &node.inputs {
                    let name = format!("{runtime}/{}/{}", node.name, input.port.name);
                    let wired = input.sources.iter().any(|source| across(sent_from(&source.output)));
                    if wired || (offered && (free_input(&name, input) || exposed.inputs.contains(&name))) {
                        inputs.push(pin(Port::Input(input.clone())));
                    }
                }
                for output in &node.outputs {
                    let heard = heard_by.get(output.service.as_str()).into_iter().flatten();
                    let wired = heard.into_iter().any(|(_, by)| across(*by));
                    if wired || (offered && (free_output(output) || exposed.outputs.contains(&output.service))) {
                        outputs.push(pin(Port::Output(output.clone())));
                    }
                }
            }
            (inputs, outputs)
        };

    // What is drawn here: the nodes that are in just this group, and a card for each group directly inside it.
    let here = nodes().filter(|(runtime, node)| group_of(runtime, &node.name) == inside);
    let mut cards: Vec<Card> = here.map(|(runtime, node)| Card::of(runtime, node)).collect();
    let inner: BTreeSet<&str> =
        nodes().filter_map(|(runtime, node)| child(group_of(runtime, &node.name)?, inside)).collect();
    for path in inner {
        // Its ports that are connected with something outside it, and those that are connected to nothing.
        let (left, right) = ports(members(path), &|other| !is_in(other, path), &|_, _| true);
        let members = members(path).into_iter().map(|(runtime, node)| (runtime.to_owned(), node.clone())).collect();
        cards.push(Card { kind: Kind::Group { path: path.to_owned(), members }, left, right });
    }
    // Inside a group, the outside has two cards: one for what can be heard from there, and one for what hears.
    if let Some(group) = inside {
        let outside = sorted(nodes().filter(|(runtime, node)| !is_in(group_of(runtime, &node.name), group)).collect());
        // The ports out there that are connected with the group; and, of the nodes around it, those that are connected to nothing.
        let around =
            |runtime: &str, node: &str| parent(group).is_none_or(|outer| is_in(group_of(runtime, node), outer));
        let (mut hearing, mut heard) = ports(outside, &|other| is_in(other, group), &around);
        // The ports of the group that are shown outside it are on the same two cards, after the
        // ports out there: an input where the group hears from, and an output where it is heard.
        // Each has its other pin in here, so that a wire runs between the two.
        for (runtime, node) in members(group) {
            let pin = |port| Pin { runtime: runtime.to_owned(), node: node.name.clone(), port };
            let name = |input: &InputInfo| format!("{runtime}/{}/{}", node.name, input.port.name);
            let inputs = node.inputs.iter().filter(|input| exposed.inputs.contains(&name(input)));
            heard.extend(inputs.cloned().map(Port::Input).map(pin));
            let outputs = node.outputs.iter().filter(|output| exposed.outputs.contains(&output.service));
            hearing.extend(outputs.cloned().map(Port::Output).map(pin));
        }
        cards.push(Card { kind: Kind::Entry { group: group.to_owned() }, left: Vec::new(), right: heard });
        cards.push(Card { kind: Kind::Exit { group: group.to_owned() }, left: hearing, right: Vec::new() });
    }
    cards
}

/// Where a card is on the drawing, and when it was last there, in seconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub at: [f32; 2],
    pub seen: u64,
}

/// Where cards are and were, by what they are called. A node is known by its
/// name: when a program runs again, its cards are where they were.
pub type Places = BTreeMap<String, Place>;

/// How many cards are remembered from one run of the workbench to the next.
/// Programs come and go under names that are never used again, and their
/// cards are not kept for ever.
pub const REMEMBERED: usize = 500;

/// What is kept of `places` from one run to the next: the cards seen last.
pub fn remembered(places: &Places) -> Places {
    let mut newest: Vec<(&String, &Place)> = places.iter().collect();
    newest.sort_by_key(|(_, place)| Reverse(place.seen));
    newest.into_iter().take(REMEMBERED).map(|(key, place)| (key.clone(), *place)).collect()
}

/// Make the drawing match the machine, a card for every node. Cards keep the places the user gave them.
pub fn sync(snarl: &mut Snarl<Card>, inventories: &[Inventory]) {
    sync_with(snarl, inventories, &mut Places::new(), 0);
}

/// Make the drawing match the machine, a card for every node, with a memory
/// of where cards were: see [`show`].
pub fn sync_with(snarl: &mut Snarl<Card>, inventories: &[Inventory], places: &mut Places, now: u64) {
    show(snarl, cards(inventories, &Groups::new(), None), places, now);
}

/// Make the drawing show these cards, and the wires between them. A card that
/// is new to the drawing goes where `places` has it, if it was there before.
/// `places` is brought up to date with where every card is at `now`, in
/// seconds since 1970.
pub fn show(snarl: &mut Snarl<Card>, cards: Vec<Card>, places: &mut Places, now: u64) {
    // Where every card is, noted before any of them goes.
    for (place, card) in snarl.nodes_pos() {
        places.insert(card.key(), Place { at: [place.x, place.y], seen: now });
    }
    let mut wanted: BTreeMap<String, Card> = cards.into_iter().map(|card| (card.key(), card)).collect();

    // A card goes when what it stands for is gone, or when it no longer has the pins it had:
    // a different node took its name, or a group came to show other ports.
    let stale: Vec<_> = snarl
        .nodes_ids_data()
        .filter(|(_, drawn)| wanted.get(&drawn.value.key()).is_none_or(|card| !card.same_pins(&drawn.value)))
        .map(|(id, _)| id)
        .collect();
    for id in stale {
        snarl.remove_node(id);
    }
    for (_, drawn) in snarl.nodes_ids_data_mut() {
        if let Some(card) = wanted.remove(&drawn.value.key()) {
            drawn.value = card;
        }
    }

    // What is left is new. Cards that were somewhere before go there first, so that the others are laid out around them.
    let (back, fresh): (Vec<Card>, Vec<Card>) = wanted.into_values().partition(|card| places.contains_key(&card.key()));
    for card in back.into_iter().chain(sources_first(fresh)) {
        let place = match places.get(&card.key()) {
            Some(Place { at: [x, y], .. }) => pos2(*x, *y),
            None => place(&snarl.nodes_pos().collect::<Vec<_>>(), &card),
        };
        places.insert(card.key(), Place { at: [place.x, place.y], seen: now });
        snarl.insert_node(place, card);
    }

    // A wire for every connection whose two ends are on the drawing, and one between the two
    // pins of a port that is shown outside its group. Not for a connection between the two
    // cards that stand for the outside of a group: that connects nothing of the group. And not
    // for one between two pins of the card of a group: that wire is inside the group, and its
    // ends are pins there because a draft cuts it, or because they are shown outside.
    let mut leaving: HashMap<End, Vec<OutPinId>> = HashMap::new();
    for (node, drawn) in snarl.nodes_ids_data() {
        for (output, pin) in drawn.value.right.iter().enumerate() {
            leaving.entry(pin.end()).or_default().push(OutPinId { node, output });
        }
    }
    let entry = |node: NodeId| matches!(snarl[node].kind, Kind::Entry { .. });
    let mut wires: HashSet<(OutPinId, InPinId)> = HashSet::new();
    for (node, drawn) in snarl.nodes_ids_data() {
        let (exit, group) =
            (matches!(drawn.value.kind, Kind::Exit { .. }), matches!(drawn.value.kind, Kind::Group { .. }));
        for (input, pin) in drawn.value.left.iter().enumerate() {
            let from = pin.heard().filter_map(|end| leaving.get(&end)).flatten();
            let drawn = from.filter(|from| !(exit && entry(from.node)) && !(group && from.node == node));
            wires.extend(drawn.map(|from| (*from, InPinId { node, input })));
        }
    }
    let drawn: HashSet<(OutPinId, InPinId)> = snarl.wires().collect();
    for (from, to) in drawn.difference(&wires) {
        snarl.disconnect(*from, *to);
    }
    for (from, to) in wires.difference(&drawn) {
        snarl.connect(*from, *to);
    }
}

/// The cards that data passes through on its way to the card called `key`,
/// and on its way on from there: every card that feeds it, every card that it
/// feeds, each also by way of other cards, and that card itself. A card that
/// merely hears the same output, or feeds the same input, is not among them.
/// Nothing, if no card on the drawing is called that.
pub fn flow(snarl: &Snarl<Card>, key: &str) -> BTreeSet<String> {
    let called = snarl.nodes_ids_data().filter(|(_, drawn)| drawn.value.key() == key);
    let card: HashSet<NodeId> = called.map(|(id, _)| id).collect();
    // Every wire as the card it leaves and the card it leads to, and the same wires the other way round.
    let wires: Vec<(NodeId, NodeId)> = snarl.wires().map(|(from, to)| (from.node, to.node)).collect();
    let back: Vec<(NodeId, NodeId)> = wires.iter().map(|(from, to)| (*to, *from)).collect();
    // The cards that are reached from the card along some wires: each round takes in the cards
    // one wire further on, until there is none.
    let reached = |wires: &[(NodeId, NodeId)]| {
        let mut reached = card.clone();
        loop {
            let before = reached.len();
            let further = wires.iter().filter(|(here, _)| reached.contains(here)).map(|(_, there)| *there);
            reached.extend(further.collect::<Vec<_>>());
            if reached.len() == before {
                return reached;
            }
        }
    };
    let (fed, feeding) = (reached(&wires), reached(&back));
    fed.union(&feeding).map(|id| snarl[*id].key()).collect()
}

const LEFT: f32 = 40.0;
const TOP: f32 = 40.0;
/// The room left between cards: across for the wires, down to tell the cards apart.
const GAP: Vec2 = vec2(90.0, 36.0);
/// How tall the row of a pin is drawn.
pub const ROW: f32 = 32.0;
/// How wide the space beside a pin is, where its rate is written.
pub const ASIDE: f32 = 48.0;

/// Lay every card out afresh, each one column right of whatever feeds it.
pub fn tidy(snarl: &mut Snarl<Card>) {
    let cards = sources_first(snarl.nodes().cloned().collect());
    let mut placed: Vec<(Pos2, &Card)> = Vec::new();
    for card in &cards {
        placed.push((place(&placed, card), card));
    }
    let places: HashMap<String, Pos2> = placed.into_iter().map(|(place, card)| (card.key(), place)).collect();
    for (_, drawn) in snarl.nodes_ids_data_mut() {
        drawn.pos = places[&drawn.value.key()];
    }
}

/// Each card after the cards that feed it, as far as loops allow.
fn sources_first(mut cards: Vec<Card>) -> Vec<Card> {
    let mut ordered = Vec::with_capacity(cards.len());
    while !cards.is_empty() {
        let unfed = |card: &Card| !cards.iter().any(|other| other.key() != card.key() && other.feeds(card));
        let next = cards.iter().position(unfed).unwrap_or(0);
        ordered.push(cards.remove(next));
    }
    ordered
}

/// Where a card goes among those already placed: right of every card that
/// feeds it, below whatever is already there. The two cards that stand for
/// the outside of a group go to the ends: the one for what comes in left of
/// all the others, and the one for what goes out right of them.
fn place(placed: &[(Pos2, &Card)], card: &Card) -> Pos2 {
    let feeders = placed.iter().filter(|(_, other)| other.feeds(card));
    let mut x = feeders.map(|(place, other)| place.x + size(other).x + GAP.x).fold(LEFT, f32::max);
    match card.kind {
        Kind::Entry { .. } => {
            x = placed.iter().map(|(place, _)| place.x - size(card).x - GAP.x).fold(x, f32::min);
        }
        Kind::Exit { .. } => {
            x = placed.iter().map(|(place, other)| place.x + size(other).x + GAP.x).fold(x, f32::max);
        }
        Kind::Node { .. } | Kind::Group { .. } => {}
    }
    let beside = placed.iter().filter(|(place, other)| place.x < x + size(card).x && x < place.x + size(other).x);
    let y = beside.map(|(place, other)| place.y + size(other).y + GAP.y).fold(TOP, f32::max);
    pos2(x, y)
}

/// Roughly how large a card is drawn; used to lay cards out and to frame the view.
pub fn size(card: &Card) -> Vec2 {
    // A letter is about this wide. Beside what is written by a pin there is room for its rate.
    const LETTER: f32 = 7.5;
    let widest =
        |pins: &[Pin]| pins.iter().map(|pin| LETTER * card.written(pin).len() as f32 + ASIDE).fold(0.0, f32::max);
    // The header holds the name, the state and a button.
    let header = LETTER * (card.name().len() + 16) as f32;
    // A card for the outside has its pins down one side, and under them the pin of no port.
    let slot = card.slot().map_or(0.0, |says| LETTER * says.len() as f32);
    let rows = card.left.len().max(card.right.len()) + usize::from(card.slot().is_some());
    let wide = (widest(&card.left) + widest(&card.right)).max(slot) + 40.0;
    vec2(wide.max(header), 46.0 + (ROW + 4.0) * rows as f32)
}

/// One reading of a counter of samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// How many samples so far.
    pub count: u64,
    /// When the newest of them was sent, in nanoseconds since 1970. Zero if the runtime does not say.
    pub sent_ns: u64,
    /// When the runtime read the counter, in nanoseconds since 1970 by its own clock.
    pub taken_ns: u64,
}

/// The seconds that the samples counted between two readings were sent over:
/// from the sending of the newest sample at the first reading to that of the
/// newest at the second. Timed instead by the readings themselves, a stream
/// of sixty a second would have 29, 30 or 31 samples in half a second and
/// seem to waver between 58 and 62. A runtime too old to say when samples
/// were sent is timed by its readings, and so is a stretch with nothing new.
pub fn seconds_between(before: &Reading, now: &Reading) -> f64 {
    let sent = before.sent_ns > 0 && now.sent_ns > before.sent_ns;
    let ns = if sent { now.sent_ns - before.sent_ns } else { now.taken_ns.saturating_sub(before.taken_ns) };
    ns as f64 / 1e9
}

/// The counters a runtime reports: one for each output, by `runtime/node/port`,
/// and one for each output an input hears, by the input and then the output.
fn readings(inventory: &Inventory) -> BTreeMap<(String, &str), Reading> {
    let taken_ns = inventory.taken_ns;
    let mut readings = BTreeMap::new();
    for node in &inventory.nodes {
        for input in &node.inputs {
            let port = format!("{}/{}/{}", inventory.runtime, node.name, input.port.name);
            // The input itself counts nothing, but it is there: with no output to hear, its rate is zero.
            readings.insert((port.clone(), ""), Reading { count: 0, sent_ns: 0, taken_ns });
            for source in &input.sources {
                let reading = Reading { count: source.received, sent_ns: source.sent_ns, taken_ns };
                readings.insert((port.clone(), source.output.as_str()), reading);
            }
        }
        for output in &node.outputs {
            let reading = Reading { count: output.sent, sent_ns: output.sent_ns, taken_ns };
            readings.insert((output.service.clone(), ""), reading);
        }
    }
    readings
}

/// Samples per second through every port, from two readings of the machine:
/// zero for a port nothing passes through. An input's rate is the sum over
/// the outputs it hears. A port that is new has no rate yet, and neither has
/// anything in a program that started again in between.
pub fn rates(before: &[Inventory], after: &[Inventory]) -> BTreeMap<String, f64> {
    let mut rates = BTreeMap::new();
    for now in after {
        let earlier = before.iter().find(|earlier| earlier.runtime == now.runtime && earlier.pid == now.pid);
        let Some(earlier) = earlier.filter(|earlier| earlier.taken_ns < now.taken_ns) else { continue };
        let was = readings(earlier);
        for ((port, source), reading) in readings(now) {
            let before = was.get(&(port.clone(), source));
            if let Some((before, passed)) =
                before.and_then(|before| Some((before, reading.count.checked_sub(before.count)?)))
            {
                *rates.entry(port).or_insert(0.0) += passed as f64 / seconds_between(before, &reading);
            }
        }
    }
    rates
}

/// Whether an output may be wired to an input: iceoryx2 will insist on the same message type.
pub fn compatible(output: &PortSpec, input: &PortSpec) -> bool {
    output.direction == Direction::Output && input.direction == Direction::Input && output.message == input.message
}
