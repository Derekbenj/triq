# triq

Nodes, factories and runtimes on top of [iceoryx2](https://github.com/eclipse-iceoryx/iceoryx2).

You write a piece of code and say what goes in and out of it. triq runs it on
the thread you choose, makes it visible to every program on the machine, and
lets any of them wire its outputs to inputs elsewhere, while it runs.

triq adds no transport of its own:

- An **output** is one iceoryx2 publish-subscribe service.
- An **input** is a set of iceoryx2 subscribers, one per connected output.
- The thread that runs a **node** sleeps on those subscribers directly, so a
  message costs one thread wake-up and passes through nothing else.
- Messages are plain `#[repr(C)]` data in shared memory: written once, read in place.
- A small **control** thread per runtime answers requests from other programs.
  No message between nodes ever passes through it.

## In a project

```toml
[dependencies]
triq = "0.2"
# Only for a program that draws the project's own views of its messages:
triq-views = "0.2"
```

On macOS, add this once per machine to Cargo's own settings,
`~/.cargo/config.toml`. ["Platforms"](#platforms) says why.

```toml
[patch.crates-io]
iceoryx2 = { git = "https://github.com/Derekbenj/iceoryx2.git", rev = "638d936394bc5ceff3462c23dbcb4b7c220a040e" }
```

A project that used 0.1 finds what to change in [CHANGELOG.md](CHANGELOG.md).

If a project has only nodes, it depends on `triq` alone and builds no window
code. `#[derive(ZeroCopySend)]` comes with `triq::prelude`, so a project never
needs iceoryx2 as a dependency of its own.

| Crate | What it is |
| --- | --- |
| `triq` | the library, and the `triq` command-line tool |
| `triq-macros` | `#[derive(Ports)]` and `#[derive(Fields)]`; comes with `triq` |
| `triq-views` | a window for a project's own views of its messages; see [Views of your own](#views-of-your-own) |
| `triq-tap` | reads any iceoryx2 topic as bytes; the workbench uses it, and it holds the only `unsafe` code |
| `triq-workbench` | the window: a program to run, and a library to draw it in a window of your own; see [The workbench](#the-workbench) |
| `triq-snarl` | the graph the workbench draws: [egui-snarl](https://github.com/zakarumych/egui-snarl), ported to egui 0.37, with the changes the workbench needs; see [its README](crates/triq-snarl/README.md) |

### Platforms

| System | Where triq stands |
| --- | --- |
| macOS | Written and tested here. Needs the iceoryx2 fork, set once per machine as above. |
| Linux | Compiles (docs.rs builds it on Linux), but has not been run. triq has no platform-specific code and iceoryx2 supports Linux, so it is expected to work. |
| Windows | Not run yet. |

**Why macOS needs the fork.** A crate on crates.io may only depend on
crates that are also on crates.io, so the published triq builds on the
released iceoryx2 0.10 (0.10.1 at the time of writing). On macOS, that keeps several files open for
every port and waits on them with `select`, which cannot handle a file
numbered 1024 or higher. This is how many ports a chain of nodes, each with
one input and one output, could have:

| | iceoryx2 0.10 as released | with the fork |
| --- | --- | --- |
| the usual limit of 256 open files | 10 ports; more fail with `PublishSubscribeOpenError::InternalFailure` | 200 ports; the open-file limit itself is reached before 300 |
| the limit raised (`ulimit -n`) | 60 ports; with more, the program aborts: `fd … out of range: valid fds are 0..FD_SETSIZE` | 600 ports; no upper limit was looked for |

The setting replaces that release with [a fork](https://github.com/Derekbenj/iceoryx2):
the same release plus four fixes. Two of them stop it holding files open;
iceoryx2 has since merged those for its next release. The other two are the
fork's own: file numbers are checked before `select` is used, and macOS waits
with kqueue instead.

Set once in Cargo's own settings, it reaches every project on the machine and
every program installed with `cargo install`, the workbench among them, with
nothing in a project's own `Cargo.toml`. Cargo ignores such a section in the
manifest of a dependency, which is why triq cannot supply it for you. (The
same section in a project's own `Cargo.toml` does the same for that project
alone.)

The patch is to iceoryx2 0.10. A project that comes to depend on a later
iceoryx2 is not patched: Cargo says the patch was not used, and builds on the
release.

A project that depends on triq by its git address does not need the setting,
because in the repository triq's own manifest names the fork:

```toml
triq = { git = "https://github.com/Derekbenj/triq" }
```

## A node

```rust
use triq::prelude::*;

#[derive(Debug, Clone, Copy, Default, ZeroCopySend, Fields)]
#[repr(C)]
#[type_name("Pose")]
struct Pose {
    translation: [f32; 3],
    rotation: [f32; 4],
}

#[derive(Ports)]
struct FilterPorts {
    raw: Input<Pose>,
    smooth: Output<Pose>,
}

struct Filter {
    alpha: f32,
}

impl Node for Filter {
    type Ports = FilterPorts;
    type Params = FilterParams; // any serde type with a Default; `()` for none

    fn new(params: FilterParams) -> triq::Result<Self> {
        Ok(Self { alpha: params.alpha })
    }

    // Called when an input has data.
    fn run(&mut self, ports: &mut FilterPorts) -> triq::Result {
        while let Some(pose) = ports.raw.recv()? {
            ports.smooth.send(self.blend(&pose))?;
        }
        Ok(())
    }
}
```

The port struct is the whole declaration. The field names are the port names,
and a factory advertises them without creating a node. `Fields` makes the
message say which numbers it holds, so that tools can show them ([below](#what-a-message-holds)).
Optional parts of `Node`:

| Method | Purpose |
| --- | --- |
| `trigger()` | `Trigger::Input` (default), `Every(period)`, or `InputOrEvery(period)`; `.and_every(period)` after any of them adds a period |
| `tick()` | called when a period elapsed, with the number of that period; does what `run` does unless overridden |
| `set_params()` | accept new settings while running: always all of them, whether a tool sent all or only some |

`run` is called because data arrived, not once for every message: several may
be waiting. Take them all with `while let Some(sample) = ports.raw.recv()?`,
or only the newest with `ports.raw.latest()?`. A node that takes one message
and returns is run again at once while more waits for it, so it does not fall
behind without anyone noticing; the other nodes on its thread have their turn
in between.

A node can have several periods, each timed on its own, whether or not data
wakes it as well. `tick` is told which elapsed by its number: 0 for the first
the trigger was given, 1 for the next. This one takes what arrives as it
arrives, sends its state a hundred times a second, and its health once a second:

```rust
fn trigger(&self) -> Trigger {
    Trigger::InputOrEvery(Duration::from_millis(10)).and_every(Duration::from_secs(1))
}

fn run(&mut self, ports: &mut EstimatorPorts) -> triq::Result {
    while let Some(imu) = ports.imu.recv()? {
        self.take(&imu);
    }
    Ok(())
}

fn tick(&mut self, ports: &mut EstimatorPorts, period: usize) -> triq::Result {
    match period {
        0 => ports.state.send(self.state)?,
        _ => ports.health.send(self.health())?,
    };
    Ok(())
}
```

Periods that elapse together are one wake-up: `run` first if data arrived,
then `tick` for each of them in order. A period that elapses again before the
node was called for it is one call, not two. An error from one call does not
cost the others theirs. The periods may come from the node's settings, and
change when those do. A node has room for 63.

## Running nodes

```rust
let rt = Runtime::builder("robot")
    .pool("dsp", 4)           // each node keeps one of 4 threads, which sleep until there is work
    .shared_pool("heavy", 8)  // any free thread takes a ready node: a blocked node delays nobody
    .polling_pool("fast", 1)  // each node keeps its one thread, which never sleeps
    .start()?;                // does not take over the calling thread

rt.spawn::<Filter>("filter", Placement::pool("dsp"), FilterParams { alpha: 0.2 })?;
rt.spawn::<Imu>("imu", Placement::Dedicated, ())?;   // a thread of its own

rt.register::<Filter>("filter")?;  // a factory: any program may now ask for one
rt.connect("imu/pose", "filter/raw")?;
rt.wait();                         // or carry on with your own main loop
```

**A polling pool** is for nodes that must have a message as soon as it is sent. A thread that
sleeps is woken by the operating system, which takes 20 to 50 µs here once messages are far
enough apart for it to fall asleep. A thread of a polling pool looks for work again and again
and is never asleep: it has the message in about 5 µs, however seldom one comes
("Measurements", below). It pays with a processor core. Each thread of a polling pool keeps one
busy for as long as its runtime lives, with work or without, so the pool is given as few threads
as will do, and the nodes that need it share them. As in `pool`, a node keeps its thread, and
the nodes on a thread run one after another: one that takes long delays the others on it.

A polling pool does nothing for a machine whose cores are all busy. There the operating system
takes the core from a thread that polls as it does from any other, and a message waits as long
for a thread that polls as for one that sleeps.

A node that needs more than its settings when it is created is made by a
closure. The closure is given the name and the settings of each node that is
asked for, and holds whatever else the node needs:

```rust
rt.register_with("recorder", move |name, params| Ok(Recorder::new(name, params, shelf.clone())))?;
```

## Wiring

An output is named `runtime/node/port`, for example `robot/imu/pose`. That is
also the name of its iceoryx2 service, so iceoryx2's own tools list it.

- **Fan-out:** connect one output to many inputs.
- **Fan-in:** connect many outputs to one input; `sample.source()` says which.
- A connection is between two ports that are there, and is kept by the
  receiving runtime. Connecting to an output that no node sends on is
  refused, with `Error::Unknown` naming the output, as a misspelt name is:
  nothing waits for an output to appear. So a program that wires itself to
  another in code does so once the other runs, or tries again.
- A connection ends with the node it is to. When the node behind an output is
  removed, or its program stops or crashes, every input that heard it lets go
  of that output within a quarter of a second, with whatever of it the input
  had not yet taken. A node that takes the name later is another node: it is
  heard once it is connected, and not before, not even for that quarter second.
- iceoryx2 refuses a connection whose message types differ.

## Groups of nodes

A node has room for the name of one group. Its runtime keeps the name and
reports it, and does nothing else with it. The name is for a tool that draws
the machine: the workbench draws the nodes of a group as one card.

```rust
rt.set_group("imu", "sensing")?;          // another program asks the same of a `Remote`
rt.set_group("filter", "sensing/fine")?;  // a group inside that one: the outer one first
rt.set_group("imu", "")?;                 // in no group again
```

A group is there for as long as a node says it is in it. A node that is
removed takes its group with it, and so does a program that stops: when it
runs again, its nodes are in the groups it puts them in, and in no others.

A runtime can also offer a whole group as one kind: several nodes of kinds it
has registered, wired to each other. It is written as the calls that would
make it by hand are:

```rust
rt.register::<Estimator>("estimator")?;
rt.register::<Controller>("controller")?;
let stack = Group::new()
    .spawn("estimator", "estimator", Placement::Dedicated, json!(null))
    .spawn("controller", "controller", Placement::pool("control"), json!({ "gain": 2.0 }))
    .connect("estimator/state", "controller/state")
    .connect("robot/imu/pose", "estimator/pose");   // an output that is not of the group
rt.register_group("flight_stack", stack)?;
```

Any program may then ask for one, as it asks for a node. Asked for under the
name `drone`, it is the nodes `drone.estimator` and `drone.controller`, in
the group `drone`, with those settings, on those threads, and wired:

```rust
robot.spawn("flight_stack", "drone", Placement::Dedicated, json!(null))?;
```

- The placement and the settings in the request are not used: each node has
  the ones its group gives it.
- A group is made whole or not at all. If one of its nodes cannot be created
  or one of its wires cannot be drawn, the nodes that were made are removed again.
- A mistake in a group is refused when the group is registered, not when one
  is first asked for: a kind that is not registered, two nodes of one name, a
  wire to a port that is not there, or a wire between ports of different messages.
- The nodes of a group may be of kinds the application runs itself (see
  [Programs with their own main loop](#programs-with-their-own-main-loop)).
  A kind that is itself a group is not one of them: a group inside a group
  is written out, as follows.

Some of the nodes may be in a group inside the group. That one is written as
a group is, and given a name:

```rust
let perception = Group::new()
    .spawn("camera", "camera", Placement::Dedicated, json!(null))
    .spawn("estimator", "estimator", Placement::Dedicated, json!(null))
    .connect("camera/image", "estimator/image");                 // by the names its nodes have in it
let stack = Group::new()
    .spawn("controller", "controller", Placement::pool("control"), json!({ "gain": 2.0 }))
    .group("perception", perception)
    .connect("perception.estimator/state", "controller/state");  // outside it, they are called after it
rt.register_group("flight_stack", stack)?;
```

Asked for under the name `drone`, that is `drone.controller` in the group
`drone`, and `drone.perception.camera` and `drone.perception.estimator` in
the group `drone/perception`.

- A wire is written in the group that holds both its ends. A wire of
  `perception` is between its own nodes, or from an output that is not of
  the group at all; one that reaches `controller` is a wire of `stack`.
- A group inside may have groups inside it.
- The names add up, and a node's whole name, `drone.perception.estimator`,
  is at most 32 characters.

## From another program

```rust
for inventory in triq::discover()? { /* runtimes, pools, factories, nodes, ports, connections, counters */ }

let robot = triq::Remote::open("robot")?;
robot.spawn("filter", "filter_2", Placement::pool("dsp"), json!({ "alpha": 0.5 }))?;
triq::connect("robot/imu/pose", "robot/filter_2/raw")?;
robot.change_params("filter_2", json!({ "alpha": 0.1 }))?;   // this setting, and no other

let watch = triq::Watch::new()?;       // hears any runtime start, stop or change
watch.wait(Duration::from_secs(1))?;   // then call discover() again
```

The program that asks owns nothing. Each request is carried out by the runtime
that owns the node, and a refusal comes back as the same error it would raise
locally.

A runtime counts the samples its ports send and receive, and says when the newest was sent.
A program that watches the machine works out from that how fast samples pass through every
port. It keeps a `triq::Rates` and gives it every answer of `discover`: `rates.take(&machine)`
is the rate of each port, by its name as `runtime/node/port`. A rate is counted over the last
half second, or as long as `Rates::over` is told, so that what a port does now shows at the
next look; and it is timed by when the samples were sent, so that sixty a second reads 60,
and not 58 or 62.

A port whose samples are further apart than the looks at the machine has looks with nothing
new in them. Counted from one look to the next it would read its rate and 0 in turn. It
keeps the rate it had instead: its samples were timed from one to the next, so one every
three seconds reads a third, and a look with nothing new does not say that the port stopped.

| A port that sends | Reads | Stops, and reads 0 after |
| --- | --- | --- |
| 400 a second | `400/s` | the next look: half a second |
| once a second | `1.0/s` | 3 s |
| once every 3 s | `0.33/s` | 9 s |
| once every 10 s | `0.10/s` | 30 s |

It reads 0 once it has been silent three times as long as its samples were apart: with
three, one sample that is late or lost does not make it read 0. From when the next sample is
late, the rate says for how long nothing came, `Rate::silent`, and written out it is
`0.33/s (0 for 5 s)`: the rate the port had, and no sample for five seconds. So a rate that
may no longer be true says so itself, before it gives way to 0. A port's first samples have
no rate, since there is no sample before them to time them from; and a port that sends
several at once, less often than three times what they average, reads that average and then
0, until the next lot.

A node's settings are changed in two ways, and `Runtime` has the same two:

| Call | Command | What the node's settings become |
| --- | --- | --- |
| `change_params` | `triq change` | what they were, with the settings named changed |
| `set_params` | `triq set` | what is sent, and its default for every setting left out |

`change_params` names any number of settings, `{"alpha": 0.1, "limits": {"high": 9}}`:
settings within settings are named the same way, a list is taken whole, and a setting named
as `null` is left out of what the node is given: it is its default again if it has one
(`#[serde(default)]`), and otherwise the node refuses the change. They are changed together:
the node is given all of its settings once, with the changes in them, and if it refuses them
none has changed. Two changes to one node, from anywhere, are made one after the other, so
neither undoes the other. A setting that is not named never leaves the node's program.

What is changed is the settings as the runtime shows them, which is as JSON. An `f64` and a
whole number of up to 64 bits read back from it as exactly the number they are (an `f32` too,
but for one value in two thousand million, which comes back a step away). Three things do
not: a number that is not finite (an infinity, or not a number) is shown as `null`, and a
node with one cannot be given a change, only all of its settings; so with a whole number wider
than 64 bits; and a setting the node does not show (`#[serde(skip_serializing)]`) is its
default after any change. Opening a runtime costs many times as much as asking it something, so
a thread keeps the runtimes it has opened: `Remote::open` and `discover` are
cheap from the second time on, and a runtime that stopped or started again is
noticed. A thread lets go of what it kept when it ends. The main thread of a
program does not end that way, so a program that looked at other runtimes
calls `triq::release()` before `main` returns. Then it leaves nothing of
itself on the machine for the next program to clear away.

A program that is killed lets go of nothing, and the next program that starts clears away
what it held: iceoryx2 does that. One thing iceoryx2 does not clear away is a service that a
program was in the middle of removing as it ended. It removes a service in steps, when the
last program lets go of it, and one that was left between two of them can be neither opened
nor made again, by anyone. triq gets past that wherever it opens a service or makes one: the
service is removed and made anew, a second later than it would have been, which is how long
iceoryx2 waits for whoever may still be at it. So a runtime whose name was left that way
starts a second late, once; and so does the first to start when it was the service on which
every runtime says that it changed.

A service that a program was in the middle of *making* as it ended is not got past so. That
takes a program killed in a far shorter instant, and has only been seen by forcing it. Of such
a service there is only the file that was to describe it, with nothing in it, and a runtime
that needs the service does not start: it is refused with `HangsInCreation`, and says what
clears the file away, which is `triq mend`.

```sh
triq mend    # cleared /tmp/iceoryx2/services/iox2_8fc1….service, or: nothing was left unfinished
```

`triq mend` clears away every service on the machine that a program left unfinished as it
ended, one it was making and one it was removing, and prints each: a service by its name,
and one that was still being made, which has none yet, by its file. It looks twice, a second
apart, and clears away what was unfinished both times, so that nothing a program is at this
moment is touched; and a service that some program holds is left as it is. So it can be run
while everything runs. `triq::mend()` is the same for a program of your own, and the command
is on the cheat sheet of `triq serve`, on the page and in the terminal.

The `triq` command-line tool does the same from a terminal. Install it with
`cargo install triq`; on macOS, add `--locked --git https://github.com/Derekbenj/triq`,
which builds it on the fork. Its commands:

```text
triq list                 # or `triq watch` to keep it on screen
triq list --filter 'alpha|bravo'   # only the nodes a pattern is found in; `watch` takes it too
triq json                 # the same as JSON, for a program to read
triq json --kind filter   # only what is of one kind: its nodes, and the factory that makes them
triq spawn robot filter filter_2 --pool dsp --params '{"alpha":0.5}'
triq connect robot/imu/pose robot/filter_2/raw
triq change robot/filter_2 '{"alpha":0.1}'   # change the settings named, and leave the rest
triq set robot/filter_2 '{"alpha":0.1}'      # replace them all: what is left out is its default
triq group robot/filter_2 sensing   # put it in a group; without a name, in none
triq fields robot/imu/pose          # the numbers inside what an output sends
triq pause | resume | remove robot/filter_2
triq mend                           # clear away what programs left unfinished as they ended
triq workbench                      # run the program triq-workbench
```

**`--filter` narrows the list to the nodes a pattern is found in.** The pattern is a regular
expression, looked for in each node's name, written `runtime/node`, in its kind, and in its
group. So `triq watch --filter alpha` is every node with `alpha` in one of those,
`'alpha|bravo'` the nodes of either, `'^robot/'` the nodes of one runtime, and `'^imu$'` the
nodes of the kind `imu`. In a terminal, a pattern with more than letters in it goes in quotes.
A runtime that has such a node is listed with those nodes alone, and without the kinds it
offers; a runtime that has none is left out.

**`triq watch` says how fast samples pass through each port.** From its second look at the
machine on, each input and output has its rate after what it carries, `in  imu: Imu, 400/s`:
samples a second, as `triq::Rates` counts them (above). An input's is the sum over the outputs
it hears. A port that sends less than twice a second keeps its rate between its samples, and
once the next one is late it says for how long nothing came, `0.33/s (0 for 5 s)`, until it
reads 0. The page of `triq serve` and its terminal write the same after each port.
`triq list` looks once, and has no rates.

**The tool is the way to the other programs of triq.** A program of triq is called `triq-` and
a name: `triq-workbench`, or a program of a project built on triq, such as a
`triq-stack-quadcopter`. `triq <name>` runs the one called `triq-<name>` that is in the folder
the tool is in, in a folder that was registered, or else on the `PATH`, tells it what was typed
after the name, and ends as it ends. So `triq workbench` is `triq-workbench`, and whatever
`cargo install` has put beside the tool is run by its name, from any terminal, with nothing to
set up first. Typed alone, `triq` says what it can be told, lists the programs it has found,
each on a line, and says where it looked. A command of the tool's own is never taken for a
program.

**A folder of programs is registered once.** A project that builds its programs into a folder
of its own need not put that folder on the `PATH` of every terminal:

```sh
triq register ~/robot/target/release   # its programs are run by name from now on
triq unregister ~/robot/target/release
```

The folders registered are the lines of one file, `~/.config/triq/folders`, or the file
`TRIQ_FOLDERS` names; `XDG_CONFIG_HOME` is where `.config` is, if it is set. A folder is kept by
its whole path, once. `triq::programs()` is the same list for a program of your own.

**A program says what it takes.** Started with `--help`, a program of triq prints what it
takes and ends, for a person at a terminal and for whatever lists programs to start. One line
first in `main` does it:

```rust
fn main() -> triq::Result {
    triq::help("usage: triq-robot [--runtime <name>] [--fast]\n  --runtime <name>  robot, unless another is given\n  --fast            twice the pace");
    // ...
}
```

Each thing a program takes is best an option, a word that begins with `--`, the name of its
runtime among them: `--runtime <name>`. A page that starts programs offers the options a
program names to click, and so knows where the name goes that it gives one more of a program.

It says a last line of its own, about `--help` itself. A program that parses what it is told
itself, and does not call `triq::help`, has that line in what it says too: whatever lists
programs asks only one that has the word `--help` written in its file, since another would
take the word for a name and start, and a program built for release does not keep the word it
only compares with.

## In a browser

```sh
triq serve                # or triq-serve [--port 7474] [--no-open]
triq serve --term         # the same in this terminal: see "In a terminal"
```

`triq-serve` serves one page, to this machine alone, and opens it in the browser. The page
starts the programs of triq and stops them, as a terminal would, with less typing, and has a
line for the commands of the `triq` tool. To draw what is inside a runtime, and to wire it by
hand, is the workbench's, which is one of the programs the page starts.

- **Start a program.** Every program of triq that is found, as the tool finds them, is on the
  page, family by family, those of a family in two columns where the page is wide enough:
  `algorithm-sensors` is under `algorithm`. (What a library's programs are called to be listed
  so, and how its folder is registered, is in [A library of your own](#a-library-of-your-own).)
  `Start` starts one as a
  process of its own. `with arguments` opens a box for what would be typed after its name in a
  terminal, and offers what it was started with before. Under the box the program says what
  it takes, in its own words, with each option it names to click: the page asks it with
  `--help`, once, and only a program that has `--help` written in its file, since another would
  take the word for a name and start. The box at the top finds a program by
  part of its name, and Enter starts it when it is the only one found; the list beside the box
  shows the programs of one family alone.
- **More than one of a program.** A program may be started while others of it run. Two runtimes
  cannot have one name, so the page gives the next one a name that is free, `physics2` beside
  `physics`. A program that says it takes its runtime's name after `--runtime` is told it so,
  `--runtime physics2`; another as the first word, where a program takes a name that stands
  alone. The card says what the next will be started with before it is, and the box for its
  arguments opens with that. A program that ended because its name
  was taken by something started elsewhere is offered a free name in the same way.
- **Running.** Each program that was started has a card: what it was started with, the runtime
  it is and how many nodes that has, for how long, and the last line it printed, or all of it.
  `expand` puts what it printed in a window in front of the page, as large as the page: its
  last two thousand lines, kept up to date, and still while some of it is selected to be
  copied. `Collapse`, Esc, or a click beside the window puts it away again.
  `Stop` asks its runtime to shut down, so that it clears its own things away, and ends the
  process if it is no runtime. Pressed again on one that did not shut down, it ends it. One
  that ended by itself with something wrong shows what it printed, which says why. One that
  has ended is started again as it was, or `With arguments`, in a box that opens with those it
  had: a program that only says what it takes when it is started with nothing. `Stop all`
  stops every one. Runtimes that were started elsewhere are listed under the cards, each with
  `Shut down`.
- **Command line.** On a tab of its own, at the top of the page beside `Programs`, so that what
  it answers has the whole width. A line for what would be typed after `triq` in a terminal, split into
  words as a terminal splits it, so that `spawn robot filter f2 --params '{"alpha": 0.5}'` is
  typed as it is there. As a line is typed the page says what the command takes, and offers
  names to end the word being typed, from the machine as it is: runtimes, nodes, ports, the
  kinds a runtime offers, and for the second end of a wire only the inputs that take what the
  output sends. All of them are shown, in a few rows that scroll. Tab takes what is offered, and the arrows bring back what was typed before.
  Several lines pasted at once are not run at once: they are put in a box under the line,
  where a line can still be changed, taken out or added, and `Run them` runs what the box
  holds then, one after another, the first that fails being the last.
  What comes of a line is under it, drawn for what it is: `list` as the runtimes with their
  kinds and their nodes, a node's ports under it at a click, each with how fast samples pass
  through it, and `watch` the same, kept up to date; either with `--filter` and a pattern as
  the nodes the pattern is found in, as the tool lists them (the page reads the pattern as
  JavaScript reads a regular expression, the tool and the terminal as Rust's `regex-lite`
  does: what is written above is the same in both); `fields` and `help` as tables; a command that printed nothing as `done`; one that
  failed with what the tool said. The name of a program typed there starts the program, as its
  button does. The tool itself is run for each line, so a command does what it does in a
  terminal; the list is drawn from what the runtimes report, which is what `triq json` prints.
  `json --kind` and a kind is what there is of that kind alone, and the kinds on the machine
  are offered as it is typed.
  Beside the answers, on a tab of its own, is a cheat sheet: the commands the tool has, by
  what they are for, each with what it takes, a sentence, and a line to try that is made of
  the names on the machine. A click puts that line on the command line.

**What is started does not depend on `triq-serve`.** Each program is in a group of processes of
its own and prints into a file, so it outlives the page and the program that serves it. `Quit`
asks which it is to be: stop what was started, or leave it running. Ended at its terminal with
Ctrl-C, `triq-serve` ends alone, and what it started runs on. The next `triq-serve` finds what
was left running by its record, with what it has printed, and stops it like one of its own. A
page that is left open says that `triq-serve` has ended, and comes back when it is run again.

The records are in one folder, `~/.config/triq/started` unless another is chosen: for each
program `7.json`, which says what it is, and `7.log`, which is all it has printed. They go
when a program that has ended is cleared from the page, and when `Quit` stops everything.

**Settings**, at the top of the page, has what is otherwise done by hand. The folders that
are registered for programs to be looked for in are listed there, to add one or take one
out, which is what `triq register` and `triq unregister` do. And the folder the records are
kept in can be changed there; those there are go with it. Beside it, `Dark`, `Light` and `Auto`
choose how the page is shown: `Auto` is as the system is set, and changes with it. Dark is
what a browser that has chosen nothing is shown, and the choice is remembered by the browser.

**It starts programs, so it is served with care.** It listens on `127.0.0.1` alone. A request
that does not name this machine as its host is refused, and so is one under `/api/` without
the token `triq-serve` makes as it starts, which the page it serves is given and no other
page in the browser can read. Nothing is fetched from elsewhere: the page and the font of its
headings, Press Start 2P, under its own licence beside it, are in the program, and it works
on a machine with no network.

**For a language model, or a script.** Everything the page does is a request it could make
too, and `triq-serve` prints how as it starts:

```sh
curl -H 'x-triq-token: <the token it printed>' http://127.0.0.1:7474/api/help    # what can be asked
curl -H 'x-triq-token: ...' http://127.0.0.1:7474/api/state                     # the programs, and what runs
curl -H 'x-triq-token: ...' http://127.0.0.1:7474/api/rates                     # samples a second through each port
curl -H 'x-triq-token: ...' -d '{"program": "workbench", "told": ""}' http://127.0.0.1:7474/api/start
curl -H 'x-triq-token: ...' -d '{"id": 1}' http://127.0.0.1:7474/api/stop
curl -H 'x-triq-token: ...' -d '{"line": "pause robot/filter"}' http://127.0.0.1:7474/api/command
```

| File of `crates/triq-serve` | What it holds |
| --- | --- |
| `src/http.rs` | as much of HTTP as one page needs: a request read, an answer written |
| `src/site.rs` | the page and its parts, the requests under `/api/`, and who is answered |
| `src/programs.rs` | programs started as processes of their own, those an earlier `triq-serve` left running, the tool run with a line that was typed, what they print, and stopping them |
| `src/records.rs` | what is kept on disk of each program that was started, and the folder that was chosen for it |
| `src/feed.rs` | the runtimes of the machine as they are seen, how fast samples pass through their ports, and one asked to shut down, off the thread that answers |
| `assets/app.js`, `logic.js` | the page: what it draws and sends, and what it works out, which `node --test` tries |
| `src/logic.rs` | what the page works out, in Rust, for the terminal to work out the same: `logic.js` function by function |
| `src/term.rs`, `term/draw.rs`, `term/line.rs`, `term/look.rs`, `term/squares.rs`, `term/font.rs` | `--term`: what is selected and typed and what the keys do, how it is drawn, the command line, the page's colours, what is drawn in squares (the name, the graph behind it, the headings), and the page's letters read out of its font |
| `assets/hero.js`, `app.css` | the name at the top, which jiggles under the pointer, and how the page looks |
| `assets/press-start-2p.ttf`, `.LICENSE` | the font of the name and the headings, and the licence it is under, the SIL Open Font License |

## In a terminal

```sh
triq serve --term         # or triq-serve --term
```

The same application with a terminal for its face, where a browser is not at hand: over ssh,
or beside the programs in a terminal's pane. It is one program. With `--term` nothing is
served, and the terminal asks the application what the page asks it, the same requests answered
by the same code, and works out what to show as the page does: `src/logic.rs` is the page's
`logic.js` in Rust, and the two are held to the same answers by the same tests. So a program is
started, named, told its arguments, stopped and found again here as it is there, in the same
words, and what one started the other finds: the programs depend on neither.

It is drawn as near to the page as letters come. triq's name, over the page's faint graph,
and the headings are drawn of squares, as the page's arcade letters are made of squares. There
are two kinds of them, and which it is drawn of is chosen in `Settings`, with `l`, and
remembered:

| | `Fine` | `Squares` |
| --- | --- | --- |
| A letter of the terminal holds | eight squares, two across and four down: an octant | two squares, one over the other: a half block |
| The name | the page's own letters, each over the edge of the one before it, with its side behind it and the deep of its colour behind that: five lines, in a top of six | letters of five squares, each with its side: a top of four lines |
| A heading | the page's own letters, in one colour: two lines | letters of five squares, with their sides: three lines |
| Is drawn by | a terminal that draws octants itself: they are in hardly any font | every terminal |

The page's letters are read out of its font, Press Start 2P, which the program holds for the
page: each letter's outline is filled square by square. A letter of the terminal has two
colours and no more, so where a third falls into its room the outline is kept before the
shading; and that is why a fine heading has no side behind its letters, and why the name
stands upright where the page turns each letter a little.

A terminal cannot be asked whether it draws octants, and one that does not shows a box in
the place of each. So with nothing chosen it is `Fine` in Rex, which is known to draw them,
and `Squares` in every other terminal: choose `Fine` there to see whether yours does.

A heading is in squares where the window has 32 lines or more, and in letters in a lower one;
on the light page its letters are the dark of its colour, so that they are read. What runs and
the programs are cards with their family's colour at the edge, what starts is green and what
stops is pink, and a window in front dims what is behind it.

Keys act on what is selected, and the foot says which, in the words of the page's buttons: a
button is drawn as it is on the page, and the foot says the key that presses it. The buttons at
the top of the page have their keys before their words, in a window 110 letters wide or more;
in a narrower one the foot says those too, on as many lines as it needs. A box that is typed in
has the keys until Esc.

| Key | Among the programs |
| --- | --- |
| arrows, `Home`, `End` | select: what was started, the runtimes of elsewhere, a program |
| `Enter` | `Start` the program, or `Start another`; on one that was started, `expand` |
| `a` | `arguments`: a box under the program, with what the program says it takes. `Tab` takes an option it names, the arrows bring back what it was told before, `Enter` starts |
| `s` | `Stop`, and pressed again `End it now`; on a runtime of elsewhere, `Shut down` |
| `r`, `a`, `c` | on one that has ended: `Start again`, `With arguments`, `Clear` |
| `e`, `o` | `expand` what it printed to the whole terminal, or show its last lines under it |
| `/`, `f` | find by what is typed, and show one family: among what runs, or among the programs, whichever is selected |
| `C`, `S` | `Clear what has ended`, `Stop all` |
| `t`, `,`, `q` | `Dark`, `Light` or `Auto`, which is as the terminal says it is; `Settings`; `Quit`, which asks whether what runs is stopped or left running |
| `Tab` or `2` | the command line; `Esc` there is back to the programs |

On the command line everything typed is the line: `Enter` runs it, `Tab` takes what is offered,
the arrows bring back what was typed before, `Shift-Tab` shows the cheat sheet in the place of
the answers, where the arrows choose a line to try and `Enter` types it, and `Ctrl-L`, or
`clear`, takes the answers away. Several lines pasted at once are put in a box under the line,
as on the page, where they can be changed before they are run: the arrows move in it, a letter
goes where the cursor is, `Backspace` and `Delete` take one away, `Ctrl-N` adds a line under the
cursor's, `Ctrl-K` takes that line out and `Ctrl-U` empties it. `Enter` runs what the box holds
then, one after another, the first that fails being the last, and `Esc` forgets them.
`Ctrl-C` ends it alone at any time, and what runs is left running.

It has no mouse. And a list has each node's ports under it, where the page shows them at a
click.

## A library of your own

A library of nodes is a repository of its own that depends on triq. Nothing in triq is changed
for it and nothing of it is put into triq: its programs are found by what they are called, in
a folder that is registered once. Three things make a library show up beside triq's own, on
the page of `triq serve`, in its terminal, in the tool and in the workbench:

1. Its programs are called `triq-`, a family, and a name: `triq-robot-arm`.
2. Each program is one runtime that offers the library's kinds of node.
3. The folder its programs are built into is registered.

**How it is laid out.** One workspace, with the messages in a crate of their own and a crate
for each set of nodes that go together. It is how `triq-nodes` is laid out
([Programs built on it](#programs-built-on-it)), with less in it:

```text
robot/
  Cargo.toml                    the workspace: a line in `members` for each crate
  messages/                     robot-messages: every message, and no node
    src/lib.rs
  arm/                          robot-arm: the nodes of the arm
    src/lib.rs                  what its kinds are called, and `offer`
    src/joint.rs                a file for each kind of node
    src/bin/triq-robot-arm.rs   the program: a runtime that offers them
    tests/
```

What a crate is called is the library's own business. What a *program* is called is what triq
goes by, and Cargo calls a program after its file in `src/bin/`, after the `name` of a
`[[bin]]` section, or after the package when the program is its `src/main.rs`.

The messages are apart so that whoever is at the other end of a wire can have them without
building the nodes. Two ports are wired when they carry the same message, which is one of the
same name, size and alignment. So a second library whose nodes are to be wired to this one's
depends on `robot-messages`, and does not write the messages again.

**The library says what it offers,** in one function, so that any program can offer it: its
own, and one that puts several libraries into one runtime, or makes a
[group](#groups-of-nodes) of their kinds.

```rust
// arm/src/lib.rs
mod joint;

/// The kinds of node this crate offers.
pub const JOINT: &str = "joint";

/// Offer this crate's kinds of node on `runtime`.
pub fn offer(runtime: &triq::Runtime) -> triq::Result {
    runtime.register::<joint::Joint>(JOINT)
}
```

**The program is a runtime that offers them,** and little else:

```rust
// arm/src/bin/triq-robot-arm.rs
fn main() -> triq::Result {
    triq::help(
        "usage: triq-robot-arm [--runtime <name>]\n  a runtime that offers joint nodes\n  --runtime <name>  what its runtime is called: arm, unless another is given",
    );
    let told: Vec<String> = std::env::args().skip(1).collect();
    let named = told.iter().position(|word| word == "--runtime").and_then(|at| told.get(at + 1));
    let name = named.map_or("arm", String::as_str);
    let rt = triq::Runtime::builder(name).pool("main", 2).start()?;
    robot_arm::offer(&rt)?;
    println!("runtime {name} offers {}", robot_arm::JOINT);
    rt.wait(); // until another program asks it to shut down
    Ok(())
}
```

Each part of it is there for something the page of `triq serve` does, and its terminal with it:

| The page | What the program does for that |
| --- | --- |
| lists it, under its family | is called `triq-<family>-<name>` |
| says what it takes, under the box for its arguments, with each option to click | calls `triq::help`, first in `main` |
| starts a second one beside the first, under a name that is free | takes its runtime's name after `--runtime` |
| shows on its card the runtime it is, and how many nodes that has | starts its runtime in the process that was started: the two are matched by that |
| `Stop` | ends when its runtime is asked to shut down: `rt.wait()` returns then, and a program with a loop of its own looks at `rt.stopping()` |
| says why one ended that ended by itself | returns what went wrong from `main`, which prints it |
| shows the last line it printed | prints what a person wants next: here what it offers, and often a line to try |

**What its name does.** Of `triq-robot-arm`:

| Part | What it is for |
| --- | --- |
| `triq-` | The program is found: by the tool, the page, the terminal, and `triq::programs()`. |
| `robot`, up to the first `-` | Its family. The page lists the programs of a family together, under that word and in the family's colour, and can show one family alone. |
| `arm`, the rest | What its card is called, under the family. |

- A program whose name is one word, `triq-robot`, is of no family. It is listed with triq's
  own, under `triq`.
- The family is the first word and nothing more, so it is chosen for what is to stand together.
  `triq-nodes` calls its programs by what they are, `triq-algorithm-sensors` and
  `triq-stack-quadcopter`, and its families are `algorithm` and `stack`. A library that wants
  its programs kept together begins each with its own name, as `triq-robot-arm` and
  `triq-robot-base` do.
- Five families have a colour of their own: `algorithm`, `peripheral`, `physics`, `simulator`
  and `stack`. Another is given one of five by the letters of its name, the same on the page
  and in the terminal.
- A file with a dot in what follows `triq-` is not taken for a program. Of two programs of one
  name the one found first is run: beside the tool, then in the folders registered, in the
  order they were registered in, then on the `PATH`.

**Registering it.** The programs are built into a folder, the `target/release` of the
workspace, and that folder is registered, once, in any of three ways:

- On the page of `triq serve`: `Settings`, at the top, has the folders that are registered
  under `Where programs are looked for`. Type the folder there and press `Register`. `Remove`
  beside a folder takes it out again.
- In the terminal of `triq serve --term`: `,` is `Settings`. There `r` types a folder to
  register, and `u` takes out the one that is selected.
- With the tool: `triq register ~/robot/target/release`, and `triq unregister` with the same.

It is the folder that is registered, not its programs. Whatever is built into it later is
found as well, and a page that is open has it within a few seconds. The folders are kept for
one person on one machine, in `~/.config/triq/folders`; more of that is under
["From another program"](#from-another-program). A program that `cargo install` has put
beside the tool is found with nothing registered.

**Then it is there:**

```sh
cargo build --release
triq register target/release
triq robot-arm                   # or `Start` on its card, under `robot`, on the page
# and from another terminal, or on the page's command line:
triq spawn arm joint elbow --params '{"gain": 0.2}'
triq list                        # the runtime arm, the kind joint it offers, and the node elbow
```

The workbench has the runtime with its kinds to make nodes of, and wires them to the nodes
of any other library whose ports carry the same messages. A second program beside the first,
`triq-robot-arm-views`, is where the library's own views of its messages go:
see [Views of your own](#views-of-your-own).

## The workbench

```sh
cargo install triq-workbench      # on macOS, with the iceoryx2 fork set once per machine: see Platforms
triq-workbench                    # or `triq workbench`, with the tool installed too
```

To build what is in this repository now, before it is released, install it
from here instead. That builds on the iceoryx2 fork with nothing set, as
triq's own manifest names it, and `--locked` builds it with the versions it
was tested with:

```sh
cargo install --locked --git https://github.com/Derekbenj/triq triq-workbench
```

In a checkout of this repository, `cargo run -p triq-workbench` does the same.
To draw the workbench in a window of your own, depend on `triq-workbench`.
Its graph is drawn with `triq-snarl`, which comes with it.

When it runs, it shows every runtime on the machine: its pools, the kinds of
node it offers, its nodes as cards, and its connections as wires. It owns no
nodes and keeps no copy of the graph; the drawing follows what the runtimes
report and updates when they announce a change.

It is four windows in one: `Runtimes`, `Graph`, `Details` and `Charts`. To
begin with, the first three are side by side and the charts are under them.

- Each window sits under a bar with its name on it. Drag the name to move the window somewhere
  else: see "Arranging panes" below. Drag the line between two windows to give one of them more room.
- The cross beside a name closes the window. The row along the top lists every window; click a
  name there to open or close it. A window that is opened again returns to where it was.
- The same row says how many runtimes and nodes there are, what went wrong last, and, small and
  grey, how many frames a second the workbench is drawn at. While a chart with something on it
  is open the workbench is drawn again and again, and that number is how fast it goes; with
  nothing that moves it is drawn only when something changes.
- The workbench opens as it was when it last closed: the size and place of its window, how the
  four windows and the charts are arranged, which of them are open, what is on each chart, where
  the cards were put in the graph, which nodes are grouped, and the colours that were chosen for
  runtimes. It saves this from time to time, and when it closes.

### Arranging panes

The four windows are panes, and so are the charts within `Charts` and the views in a project's
own views program. All of them are arranged the same way, and any pane can go into any other. Drag
a pane by its name and drop it on one half of another pane, or on its middle. The highlight shows
where it will land, and it matters how high on the other pane you drop it:

| Dropped | High: the highlight covers the other pane's bar | Low: the highlight is entirely below that bar |
| --- | --- | --- |
| on a half | the two become neighbours | the pane joins the other one: the two become a **group** |
| on the middle | the two share one place, with both names on one bar | the same, unless the other pane already shares its place: then the pane joins that pane alone, and the two get a bar of their own under the first |

- A group has a bar of its own that names what is in it, such as `Graph, Charts` or `Charts 2, 3`.
  It keeps that bar even when nothing is beside it. The panes in a group keep their own bars, so
  groups can go into groups, and one bar can sit under another.
- Drag a group by its name, as you would a pane; it is still a group where you drop it. Dragging
  a bar by the space beside its names moves everything on that bar. The cross beside a group's
  name closes everything in the group.
- **The short way to a group is the name of another pane.** Drop a pane on the name of
  another, on that one's bar, and the two are a group where the other was: side by side, the
  other on the left. It is the way to put two of the panes that share one bar side by side, when
  only one of them is seen at a time. Dropped on the name of a group, a pane joins the group at
  its end. While it is held over a name, what the name is of comes to the front, and the
  highlight is where the pane will land beside it.
- That is for the middle of a name. Dropped at an end of a name, between two names or beside
  the last, a pane becomes one more name on that bar.
- Clicking a name on a bar brings its pane to the front.
- A group that is left with only one pane stops being a group, and its bar disappears.
- `Runtimes`, `Details` and the list of numbers in `Charts` are laid out in the width they are
  given: what is written wraps, and what is filled in has less room. Each has a least width, about
  200 points. Made narrower than that, a pane squeezes nothing further, and cuts off what does
  not fit. The list of numbers gives way to the charts beside it down to its least width.

### The graph

In `Runtimes`, `Graph` and `Details`:

- Every runtime has a colour, shown beside its name in `Runtimes`. A node wears the colour of the
  runtime it runs in: its card, its pins, and the wires that leave it. Click the colour to choose
  another with a picker; `auto` beside it gives the runtime a colour of the workbench's choosing
  again. A chosen colour belongs to the runtime's name, and is kept.
- Click a node, and it keeps its colour together with everything that feeds it and everything
  that it feeds, directly or by way of other nodes: where its data comes from, and where it goes.
  Every other card goes grey, with its wires. A node that merely hears the same output is one of
  those: with two rigs on one controller, a click on one rig greys the other and what hangs on
  it. A click beside the cards brings the colours back.
- Wires are drawn behind the cards. A wire to an input that is to the right of its output is a
  curve from the one to the other, unless the curve would pass behind a card on its way.
  Then, and for a wire that goes back, to an input that is not to the right of its output, as
  one of the wires of any loop does, it is drawn of level and upright stretches with rounded
  corners, which keep clear of the cards: out to the right of the card it leaves, across
  where no card lies under it, and into the card it comes to from the left. A wire that goes
  back goes across between its two cards, or over or under both where they are side by side
  or a card lies under every place between them; and it goes up and down beyond a card
  that is wider than its own. No two such wires share a stretch: each goes across beside the
  others, and up and down beyond them. Nor does one go along a curve that is level. A wire
  that goes forward past a card may still pass behind another on its way up or down.
- `Tidy` lays the cards out afresh, by what feeds what. Cards that are wired together are a
  lot of their own, and the lots are one under another, the largest first, so that no wire of
  one crosses another's. In a lot a card is a column to the right of what feeds it, or
  under it as the next point tells, the cards of a column begin at one place across, and
  down a column each card is as near to level with what it is wired to as the others leave
  room for: two cards that only talk to each other are side by side with a level wire
  between them. Of the wires of a loop one leads back, into the card that feeds the most.
  `Fit` brings every card into view.
- `Tidy` keeps wires short. With every card a column on from what feeds it, a wire that
  passes cards by is as long as their columns are wide, and the wire that leads back in a
  loop as long as the lot. So `Tidy` weighs how much wire there is to follow: the length of
  every wire, and the turns of one that is taken round cards, which count as 300 points
  more of length. A card is put under a card that feeds it, in the same column, wherever
  there is less to follow for it. A vehicle whose state every step of its stack hears has
  those steps one under another beside it, and not in a row that its wires run along; a
  chain that nothing passes by stays a row.
- The box over `Runtimes` finds runtimes: type part of a name, or a process as `Runtimes` writes
  it, and those that have every word in their name or in their process are listed alone. A
  word is a pattern, as `triq list --filter` takes one: `alpha|bravo` is either.
- Under each runtime in `Runtimes`, what it offers to make and what it has are apart, each
  under a line that says which it is: `MAKE A NODE`, with a button for each kind of node;
  `MAKE A GROUP OF NODES`, with a button for each kind that is several nodes wired to each
  other; and `ITS NODES`. A button for a group is told from the others at a glance: it has a
  line around it and the colour of what is chosen, says `New group pair` where the other says
  `New filter`, and has beside it how many nodes it makes. A node has a mark in its runtime's
  colour before its name: full while it runs, a ring while it is paused, red where it stopped.
- Click a kind in `Runtimes` to create a node: name, thread or pool, settings. The form stays after
  `Create`, under the next name that is free, for another node of the kind. A kind that is a
  group of nodes asks only for a name, and says which nodes it creates.
- Drag from an output pin to an input pin to connect them. Only pins of the same message type snap together.
- Right-click a wire or a pin to disconnect it.
- Click a wire to follow it. It is drawn wider, on a glow of its own colour and over the
  other wires, and the pin at each of its ends has a ring around it, also while the pointer
  is elsewhere. Click it again, or beside the cards, to let it go; a click on another wire
  takes that one in its place.
- Click a node to see where it runs (its runtime, the process, the thread or pool), its counters
  and its settings, and to disconnect single sources. `Details` opens for it if it was closed.
- A node's settings are written in `Details` as JSON, to be edited there. `Apply changes` asks
  the node's runtime to change the settings that were edited, any number of them at once, and
  says under the buttons which those are. The node's other settings are not sent: they stay as
  the node has them, also where something else has changed them since they were written.
  `Replace all` asks for all of them as they are written, and a setting that is not written is
  its default again. Text that nobody is typing in keeps up with the node. Text that is being
  typed in is left exactly as it is until it is asked for, however the node changes meanwhile;
  once it is asked for and the node has answered, it is the node's own again. What a node
  refuses stays written, to mend and ask again.
- Pause a node or start it again with the button on its card. `Details` has the same button, and
  one to remove the node.
- Drag a card by any part of it to move it, scroll to move the view, and pinch to zoom. `Fit`
  brings every card back into view and `Tidy` lays the cards out again. When the graph's window is
  moved or resized, whatever was in its middle stays in the middle.
- A card stays where it is put. It is known by the names of its runtime and node: when its program
  stops and runs again, also in a later run of the workbench, the card is back in its place. `Tidy`
  forgets where cards were put. The places of the last 500 cards are kept.
- A wire is between two nodes that are there, and ends with the node at either end of it. Remove
  a node, or stop its program, and the wires to what heard it are gone: nothing waits for a node,
  and a node that is later given its name starts with no wires.
- Beside every pin is the rate of what passes through it, such as `120/s`, or `0/s` when nothing
  does: what a node takes in is on its left, and what it sends is on its right. A port slower
  than two samples a second keeps its rate between them, as everywhere (see
  ["From another program"](#from-another-program)). `Details` adds how
  much was received and lost, the latency of the newest sample, the longest recent gap between two
  samples, and a node's last error.

### Drafting

`Draft`, above the graph, begins a draft. While there is one, nothing you do in the graph or in
`Details` is asked of a runtime: it is held back, and the windows show the machine as it would be.

- Everything can be drafted: wires drawn and cut, settings, pausing and resuming, removing a node,
  creating one, and which group a node is in. A node that is to be created is drawn with the ports
  its factory says it will have, and can be wired like any other. So are the nodes of a group that
  is to be created.
- What is only drafted is grey, with a glow around it: a new node, and a new wire with the pins at
  its ends. A wire that is to be cut is faint, and has the same glow along it. A card that is to
  be changed or removed keeps its colour, has the glow, and says what is to happen to it.
- A draft holds what it takes to get from the machine to the drawing and no more: one change for
  each thing that differs. Draw a wire and take it away again twenty times, and there is nothing
  to do. With nothing selected, `Details` lists the changes in the order they were made; the
  cross beside one takes it back.
- `Apply draft` asks the runtimes for the changes, one after another in that order, and ends the
  draft. If a runtime refuses one, that change and those after it are not made: they are a draft
  again, and the row along the top says what went wrong. `Discard draft` forgets the changes.
- To replace a node that is running, start the new one beside it, wire its inputs, and compare the
  two. Then draft the wires that move from the old one to the new one, and apply.

The changes are made one request after another, not at one instant. If a wire is cut before its
replacement is drawn, the input hears nothing for the time of one request; in the other order it
hears both for that long. The order of the draft is the order you made the changes in.

### Groups

Nodes can be put together in a group, which is drawn as one card. The keys are Blender's, with the
command key of a Mac where Blender has Ctrl, and work while the pointer is over the graph. On Linux
and Windows, Ctrl takes the place of `Cmd`; on a Mac it works as well.

| To | Do this |
| --- | --- |
| select several cards | hold Shift and click them, or hold Shift and drag across them |
| let go of all that is selected | click beside the cards |
| let go of one card | hold `Cmd` and click it |
| make a group of the selected cards | `Cmd+G`, or `Make Group` in `Details` |
| put the selected cards into a group that is there | select that group last and press `Cmd+Shift+G`, or `Move into` in `Details` |
| see what is inside a group | select its card and press `Tab`, double-click the card, or press `Edit` on it |
| go one group out | `Tab` again, `Ctrl+Tab`, or `Exit Group` above the graph |
| move the selected cards one group out, from inside | `P`, or `Move out` in `Details` |
| take a group apart | select its card and press `Cmd+Option+G`, or `Ungroup` in `Details` |
| pause, start again or remove every node of a group | click its card, then `Pause all`, `Resume all` or `Remove all` in `Details` |

- The card of a group is outlined in white, or in black on a light background. Its header fades
  through the colours of the runtimes its nodes run in, and has a dot for each of them. It is never
  grey: grey is what a card is that neither feeds the selected one nor is fed by it.
- The card of a group shows the ports of its nodes that are connected to nothing, or to something
  outside the group, each as `node.port`. Wires between the nodes of a group are not shown from
  outside. A pin of a group is the port of its node: wire it as you would the node's own pin.
- Inside a group, two more cards stand for the outside, as in Blender, and show the ports out
  there in the same way. `Group Input` has the outputs that the group hears, and `Group Output`
  the inputs that hear it. With them are the ports that nothing is connected to yet, of the nodes
  around the group: those of the group that this one is inside of, or of the whole machine if it
  is inside none. So a group is wired to its surroundings without leaving it: every wire in there
  is one connection, drawn and cut like any other.
- A pin on one of those two cards is the port of a node outside the group, written `node.port`.
  Hover over it to see it in full, with its runtime. A wire from `Group Input` straight to
  `Group Output` is refused: it would connect nothing of the group.
- A port that is connected only inside the group is not on the group's card: the pictures of
  a camera that a view in the same group shows, say, or the input of a controller that a
  follower in the same group feeds. To have it there all the same, drag a wire from it to the
  last pin of a card for the outside. For an output that is the pin on `Group Output` that
  says `let an output go here to show it outside`, and for an input the pin on `Group Input`
  that says `let an input go here to show it outside`. The port then has a second pin on that
  card, with that wire between the two, and from outside it is on the card of the group, and
  of every group around that one, to be wired like any other; what is connected to it inside
  stays connected. A right click on its pin on that card, or on the wire, takes it off again.
  This asks nothing of a runtime, and a draft does not hold it back: a port is there for
  whatever connects to it, and this is only where the graph has a pin for it. It is kept with
  the layout, by the port's name. Both cards are in every group for this, also in a group
  that nothing outside is connected with.
- In a draft, a port whose last wire is cut counts as connected to nothing at once: it is offered
  on the card of its group, and on the two cards for the outside, with the glow of what is
  drafted. Cut a wire inside a group, step out, and both its ends are pins of the group's card,
  to be wired there in the same draft.
- What is created while the graph shows the inside of a group is in that group: a node, or a
  group of a kind that its runtime offers, which is then a group inside the one that is shown.
- The card of a group says how many nodes it has, and how many of them are paused or stopped.
  Click it to see the group in `Details`: there it can be renamed, and its nodes are listed,
  each that does not run saying so.
- `Details` has what all the nodes of a group can be asked together, those of the groups inside
  it too. `Pause all` pauses every one that runs and `Resume all` starts every one that is
  paused again: each is there while there is such a node, and a node that cannot be paused, as
  one an application merely holds the ports of, is passed over. `Remove all` removes every node
  in the group, and the group is gone with them, as it is whenever its last node goes; `Ungroup`
  is what takes a group apart and leaves its nodes running. Each is one request for each node:
  in a draft they are held back with the rest, a change a node.
- A group can be inside a group. The card of a group is selected and grouped like a node's, and
  `Cmd+G` inside a group makes the new group there. Above the graph it says where you are, such
  as `inside sensing/filters`.
- Everything goes one group at a time. `Tab` and `Ctrl+Tab` leave to the group around the one that
  is shown. `P` moves the selected cards into that group, and out of every group only if there is
  none around. `Cmd+Option+G` takes one group apart: what was in it is where the group was.
- A node is directly in one group at most. A group is there for as long as a node is in it.
- Which group a node is in is kept by the node's runtime, not by the workbench (see
  [Groups of nodes](#groups-of-nodes)). The workbench asks the runtime to put the node in the
  group, and draws what the runtime reports. So a group is the same in every workbench that is
  open, and is still there when the workbench is closed and opened again. A node that is removed
  takes its place in the group with it, and a program that is started again puts its nodes in
  the groups it chooses. A node in a group runs exactly as before.
- A program that was built with a triq from before there were groups cannot be asked: its nodes
  stay where they are, and the row along the top says so. Build it with this triq, and they can.
- A group's name is plain, like a node's: letters, digits, `-`, `_` and `.`. Anything else in a
  name that is typed becomes `_`.
- While drafting, grouping is held back with the rest: the graph shows the groups as drafted, and
  the runtimes are asked when the draft is applied.

### Charts

`Charts` shows what connections and outputs do over time:

- On the left is every connection with its four current numbers: its rate, how many samples a
  second it is losing, the longest recent gap between two samples, and the latency of the newest
  sample. Every output is there too, with the rate it sends at. They are sorted by name, so what a
  node takes in and what it sends appear together, and so does everything of one runtime. Each
  has a dot in the colour of its runtime before its name.
- The list is node by node. What a node hears and sends is folded away under the node's name,
  `runtime/node`, until the name is clicked, and is folded away again by another click: a
  machine with many nodes is a list of their names.
- Two boxes stay at the top as the list is scrolled. The first names the runtimes, each beside
  its dot: choose one to list its numbers alone, or `every runtime`. The second searches the
  list: it lists what has every word typed there in its name, `runtime/node/port`, or in the
  name of the output it hears, in capitals or not. So `alpha` lists all of a vehicle called so,
  `estimator` every estimator, and `alpha estimate` what sends or hears an estimate there. A
  word is a pattern, as `triq list --filter` takes one: `alpha|bravo` is either vehicle,
  `^quadcopter/` what begins so, `(state|estimate)$` what ends in one of the two; and a word
  is looked for as it is written too, so one that is no pattern finds what it says. What
  is found is open, and can be folded away; with nothing typed the list is folded as it was.
- Open an output to see the `numbers inside` its messages, each with its value in the newest
  message: `translation[0]`, `header.width`, the `length` of a slice. They can be dragged onto
  charts like the rest, and are drawn for every message, at the time it was sent.
- A topic that no triq runtime answers for is listed as well: one that another iceoryx2 program
  publishes, or an output whose program has stopped while something still listens to it. Nothing
  describes what is inside its messages, so only the length of a slice can be drawn.
- Drag a number onto a chart and it is drawn there as a line. Several numbers can share a chart.
  Their names are written over the top of the chart, and the lines pass behind them: a chart is as
  tall with ten lines as with one.
- Each line has a colour of its own. The button beside its name shows that colour and opens a picker.
- The `…` button beside a line opens how the line is drawn. With `Fade into the past` ticked, the
  line is more see-through the older it is, and two numbers under it say by when it is gone.
  The first is a share of the time the chart shows: at 50 %, on a chart that shows the last 30
  seconds, the line is gone after 15, and at 10 % after 3. The second is the same in seconds.
  Type into either. A number of seconds holds however much the chart shows, and may be more
  than that: then the line never quite goes. A share goes with the chart. Where a line is
  newest it always has its full colour.
- The eye beside a name hides that line and shows it again. A hidden line keeps its name on the
  chart, written faintly, and the chart no longer reaches for its values.
- `Legend`, on each chart, hides all the names at once to leave the lines the room, and shows them
  again.
- Drag a line by its name onto another name of the same chart, and it takes that place among the
  names. Lines are drawn in the order of their names, the last over the others.
- Drag a line by its name onto another chart to move it there. It keeps a colour that was chosen
  for it, and otherwise takes the first that is free on that chart.
- Click a number in the list to choose it, and hold Ctrl (Cmd on a Mac) while clicking to choose
  several. Hold Shift while clicking to choose every number from the one chosen last to this one.
  Dragging any chosen number takes the others with it, in the order they were chosen.
- `New chart` adds an empty chart beside the others. Charts are panes, arranged by hand like the
  windows, to any depth: neighbours, groups, and several in one place. Drag the line between two
  charts to give one more room and the other less.
- Hold a number you are dragging over the name of a chart that is behind another, and that chart
  comes to the front so that you can drop the number on it. The cross beside a name closes the
  chart, or all the charts of a group; the last chart is closed
  like any other, and `New chart` makes one again.
- `Numbers` hides the list, which gives its room to the charts, and shows it again. While the list
  is hidden, only the numbers that are on charts are read out of messages.
- A number on a chart is identified by name: the names of its runtime, node and port. It is
  remembered from one run to the next: it says `nothing yet` while nothing with those names is
  running, and is drawn as soon as something is. Anything new that is running appears in the list
  as usual, and on no chart until it is dragged onto one. The `×` beside a name removes that line.
- `Show the last`, written on every chart, sets how many seconds of the past that chart shows, up
  to the one hour that is kept. A new chart shows thirty.
- A chart is drawn as fast with half an hour across it as with a second. Where a number has
  many more points across the chart than the chart has pixels, it is drawn from the lowest and
  the highest value of each stretch of them, which are kept as the points come in: the picture
  is the one all the points would make. What is said under the pointer is read from the point
  itself.
- A chart of numbers over time reaches from one round value to another that take in what it
  shows, written at its right edge: the one at its top and the one at its bottom. It keeps to
  them. A value that would go outside widens it on that side, to a round value again, and it
  does not narrow by itself, so its lines do not swell and shrink as values come and go.
  `Snap`, written on the chart, has that chart reach from the smallest value in view to the
  largest instead, whatever those are at each moment.
- The pointer scales a chart by hand, whether it goes on or is held still. The wheel zooms its
  values about the value under the pointer. With Shift held it zooms the time: about the
  moment under the pointer on a chart that is held, and on one that goes on, which ends at the
  present, it is more or less of the past. With Ctrl held, or ⌘, whatever scrolls zooms the
  values and nothing else, which is how a trackpad zooms them. A pinch zooms both. Two fingers
  on a trackpad, or a drag, carry the chart: up and down through its values, and a chart that
  is held through time as well. On a system that does not say whether a wheel or fingers
  scroll, it is taken for a wheel. A chart that was scaled by hand stays as it was put,
  whatever comes into view, and its `Fit values` is lit: that button, or two clicks on the
  chart, fits it again.
- `Grid`, written on the chart, draws lines across it at round values and up it at round times,
  each with its number: how long before the present, or before the pause. The chart then says
  those in the place of the values at its top and bottom.
- Hover over a chart to read the value of every line at that moment: two lines cross under the
  pointer, one up the chart at that time and one across it at that value, and beside them is
  what each line was then, when that was, and the value the pointer is level with. `Reverse`
  `y` turns the chart upside down: the smallest value is at the top. Each chart's `Grid` and `Snap`, and
  what was scaled by hand, are kept with the layout.
- `Pause`, written on every chart, holds that chart at that moment: it ends there, and not at the
  present, while the others go on. `Pause all charts`, in the row over them, holds every chart
  that goes on at one moment, and pressed again lets them all go. Nothing else stops. The
  runtimes are read and the messages taken as before, and what came in meanwhile is on a chart
  when it is let go again.
- A chart of numbers over time that is held is looked around in. Drag it, or carry it with two
  fingers, to go back in time, and forward again; the wheel with Shift held, or a pinch, zooms
  about the moment under the pointer; and the two boxes written on it, `From` and `to`, say how
  long before the pause it begins and ends, and are set there. It shows nothing from after the
  pause or from before what is kept, and no less than a twentieth of a second.
- `Record` writes down what comes in, for as long as it is on: also while the charts are held
  still, and while their window is closed. A recording is a folder of its own with three files
  for each topic, called by it: for `robot/imu/pose`,
  - `robot.imu.pose.csv`, the numbers: a first line that names the columns, `time` and each
    number of the topic's messages, and then a line for every message, with when it was sent,
    in seconds since 1970, and its numbers. A spreadsheet, a script and PlotJuggler read such a
    file as it is.
  - `robot.imu.pose.raw`, the messages themselves: the bytes of each as it was sent, one
    message after another with nothing between, in the order of the lines. Whatever a message
    holds is kept, numbers or not, and the recorder does not need to know what it is. A
    message that is no list is always as many bytes; of a list, its line's `length` says how
    many elements it has.
  - `robot.imu.pose.json`, what those bytes are, for a program that was not built with the
    type: what a message is called, how many bytes one is, whether a message is a list of
    them, and where its numbers lie in it and in what travels beside it.
- So a topic of pictures is recorded as its pixels, frame after frame, and made a film of
  afterwards by whatever makes films. A camera of the Bevy simulator sends four bytes to a
  pixel, red, green, blue and how solid, row after row; how many pixels across and down is in
  its `.csv`, as `header.width` and `header.height`, and how many a second is the camera's
  `hz`:

  ```sh
  ffmpeg -f rawvideo -pixel_format rgba -video_size 320x240 -framerate 30 \
         -i bevy.view.image.raw -pix_fmt yuv420p flight.mp4
  ```
- `of what, and where`, beside it, unfolds what the recorder is told: whether it records the
  topics that have a number on a chart, everything that is sent on the machine, every topic of
  which is then read, or the outputs that are chosen; what the recording is called, which is the time it begins unless a name is
  given; and the folder it is put in, `~/triq-recordings` at first, with the folders in that one
  listed to go into and `Up` to leave it. A name that is taken gets a number, so no recording is
  written into another. The row says where the recording goes and how many messages it has.
- An output is chosen for the recorder by `record this`, the button under it in the list of
  numbers, which is down while it is chosen; pressing it has the recorder record the outputs
  that are chosen. It need be on no chart, and nobody need look at it: it is read for the
  recording. Which are chosen is listed beside the recorder's button, each with a `×` that
  takes it out again. They are for the next recording: one that is on is as it was begun.
- The recorder is a node of the workbench's own, so that a `triq` command tells it what the
  button is told: see [The recorder](#the-recorder). What the runtimes count of a connection,
  its rate and what it loses, is not in a recording: only what is sent.
- A chart ends at the present and moves on with every frame the window draws. A number from inside
  a message is drawn right up to the edge, as its message arrives. The runtimes' reports arrive a
  tenth of a second apart, so those lines end 0.15 s short of the edge and slide along evenly
  between one report and the next.

`New 2D chart` and `New 3D chart` add charts of numbers against each other: two numbers of one
message as a point on a plane, or three as a point in space. A chart is of one kind from when it
is made:

- Drag the numbers of one message onto it one after another, the one along x first, then y, and
  on a 3D chart z; or choose them in that order and drag them together. They are one curve,
  called by its topic. Several curves can share a chart, each with its own numbers.
- A slot for each axis says which number is along it. Drag a number of the same topic out of
  the list onto a slot to put it there; if several were chosen, the others go into the slots
  after it. Drag a slot onto another slot of the curve to swap the two. A number that is put in
  one slot and was in another trades places with the one that was there, so both keep their past.
- The newest point of a curve is a dot. In `…`, `Draw its trail` also draws the path the point
  took over the time the chart shows, and `Fade into the past` makes the older part of that path
  more see-through.
- A curve has a past from when it was put on a chart. A number that is put in a slot and was on
  no chart has none, so the trail begins again.
- A chart shows everything there is, edge to edge, when it first has something to show and when
  you press `Fit`. Otherwise it stays where it is, and the point moves over it. The wheel, or a
  pinch, zooms about the middle of the chart, and dragging moves it.
- A chart does not lose sight of where a curve is now. By hand it cannot be zoomed or moved past
  the point where the newest point of a curve would leave it: the wheel and the drag stop there.
  When the curve itself goes where the chart does not reach, the chart is seen from just as much
  further away as it takes, about the same middle. To zoom in on the point itself, follow it.
- Under the curves is a grid. Its lines are at round values and stay where those values are, so
  when the chart follows a curve it moves over the grid, and the squares that pass show how far.
  The line where an axis is 0 is stronger. On a 2D chart the grid covers the chart, and each line
  says its value where it leaves it: x at the bottom, y at the right.
- `1:1` gives every axis one scale, so that shapes are as they are. Click it again to have each
  axis fill the chart. A 3D chart starts with it on, and a 2D chart with it off.
- `Reverse` has a button for each axis. While it is down, that axis runs the other way: x to the
  left, y down, and on a 3D chart whichever axis it is. A stick of a game controller is a case
  for it: SDL gives -32768 for all the way up and 32767 for all the way down, so pushing it up
  draws downwards until y is reversed.
- On a 3D chart the grid is the ground: the plane where the axis that is up is 0. `Ground` says
  which two axes it is along, `xy`, `xz` or `yz`, and the third is up. The ground is a part of
  the world, not of the chart. It lies about the point where every axis is 0, and reaches twice
  as far from there along each of its axes as the furthest that anything on the chart is along
  that axis, as a round number: with a point 7 away along x, to 20 either way. With `1:1` on it
  is a square, twice as far across as the furthest that anything is along any axis. It stays
  where it is while a point moves over it, and it is as large from near by as from far away.
- The values of the ground are written along its axes: those of x along the line where y is 0,
  and those of y along the line where x is 0, each with its letter after the last value. When
  the chart does not show that line, they are written along the nearest line it does show.
  Where all three axes are 0, each is drawn one square long: x in red, y in green and z in blue.
- A curve on a 3D chart stands on the ground. A thin line goes from its newest point straight to
  the ground, to a ring there, and says how far that is: `z 16.5`. The ring is where the point is
  over the ground, and the line is how high: together they tell a point that is near and low from
  one that is far and high. A 3D chart that shows everything shows the rings as well, and the
  point where every axis is 0.
- Dragging a 3D chart turns it about its middle. To move it instead, hold Shift while dragging,
  or drag with the other button of the mouse. Nothing is drawn smaller for being further away, so
  a unit is as long at the back as at the front.
- In `…`, `Keep its newest point in the middle` has the chart follow one curve: zooming is then
  about that point. Dragging the chart lets go of it.
- The row under a chart says which numbers are along x, y and z, in the colours of their curves.
  The box beside the colour of a curve says whether its numbers are named there: untick it for all
  but one curve when they are in the same units.
- A curve is dragged by the name of its topic onto another chart of the same kind to move it
  there. What a runtime counts for a connection or an output is not inside a message, and has no
  place on a 2D or 3D chart.

The workbench measures none of this itself. A runtime reports counters for each of its connections,
and the workbench reads them ten times a second and keeps what they say. So a line has ten points a
second, whatever the rate of the data. Asking the runtimes it knows takes a millisecond or two each.
Finding out which runtimes there are takes far longer, about a millisecond for every output on the
machine, so the workbench does that only when a runtime announces that it came, went or changed,
and every two seconds besides. A rate is taken over the half second before each point, and kept
from one sample to the next by a connection whose samples are further apart than that, so that
its line is level. It
is timed by when the samples were sent: both ends of a connection report the send time of their
newest sample, which the sender stamps on it. If samples were counted against the clock of the
workbench's readings instead, sixty samples a second would read as 58, 60 or 62. The longest gap is
the one thing a count cannot tell, so every input keeps it: the longest time from one sample to the
next, by when they were sent, over the last half second to one second. A hiccup in the sender shows
up there, and so does the hole that lost samples leave.

The numbers inside messages are the one thing the workbench reads for itself. It reads them as
bytes (`triq-tap`), using the list of numbers that the output's runtime gives for its message type.
While an output is open in the list or has a number on a chart, the workbench is one more of its
readers: it takes one of the places the output has for inputs, and it never makes the sender wait.
An output that does wait for its readers (`reliable_ms`) is not read at all. The history of a
number is kept from the moment it is put on a chart.

### The recorder

The workbench is a runtime itself, called `workbench`, or `workbench2` beside another, and it
has one node, `recorder`: the card with nothing wired to it that the graph shows when nothing
else runs. It is a node for one reason. A node's settings can be changed by any program, so
with the recorder's settings being what the `Record` button and the row beside it say,
whatever changes a node's settings presses the button: the `triq` tool from a script or
another shell, the command line of `triq serve`, or the workbench's own `Details`.

```sh
triq change workbench/recorder '{"recording": true, "name": "flight-3", "what": "all"}'
triq change workbench/recorder '{"what": "chosen", "chosen": ["bevy/view/image", "quadcopter/alpha.body/state"]}'
triq change workbench/recorder '{"recording": false}'
```

| Setting | What it is | To begin with |
| --- | --- | --- |
| `recording` | Whether it records: `true` begins a recording, and `false` ends it. | `false`, in every run |
| `what` | Which topics are recorded, one of three: `"charts"`, those that have a number on a chart; `"all"`, every topic on the machine, each of which is then read; `"chosen"`, the outputs listed in `chosen`. | `"charts"` |
| `chosen` | The outputs that are recorded when `what` is `"chosen"`, each by its name, `runtime/node/port`. `record this`, under an output in the list of numbers, puts it here. | none |
| `folder` | Where recordings are put: each is a folder of its own in this one. | `~/triq-recordings` |
| `name` | What the next recording is called. With none it is called by the time it begins, as `2026-11-28_21-54-03`; a name that is taken gets a number after it. | none |

`what` says which of three ways of choosing is in force, and `chosen` is the list that one of
the ways goes by. They are two settings so that the list is kept while another way is in
force: everything is recorded for one flight, and the outputs that were chosen before are
still chosen for the next. A change to what is recorded, or to where, is for the next
recording: one that is on stays as it was begun. A setting that is misspelt is refused; and
all of them but `recording` are remembered for the next run.

**It has no input, and nothing is wired to it.** A wire carries messages of one type, and a
recording holds any: the recorder reads each topic by its name, as bytes, as the list of
numbers does, one reader more of the output. So what it records is said by name, in `what` and
`chosen`, and not by wires.

**Its one output, `written`,** is a `u64`: how many messages the recording that is on holds
by now, sent whenever that has changed. Nothing needs to hear it, and mostly nothing does. It
is there for whatever wants to know that a recording goes on without looking at the window:
`triq watch` shows it sending for as long as messages are written, and it can be wired to a
node of your own that takes a `u64`. It is also what makes the recorder a node at all: a
node that its program runs itself is there for as long as it holds a port.

- There is one recorder. Removed, it is made again as the button stands, and another of its
  kind that is spawned is let go of at once.
- Pausing its node does nothing to a recording: that is begun and ended by `recording`.
- What a recording is, file by file, is under [Charts](#charts), at `Record`.

`graph.rs` (the drawing as plain data: cards, pins, wires and groups),
`draft.rs` (the changes a draft holds, as plain data), `colors.rs` (a colour
per runtime), `history.rs` (what connections and outputs did, as plain data),
`signals.rs` (the numbers inside messages), `past.rs` (the past of one number, and what of it a
chart draws where its points are many), `search.rs` (the words typed into a box that searches,
each a pattern), `settings.rs` (a node's settings as they are
edited, and which of them to ask for), `recording.rs` (a recording: its files and their lines), `reach.rs` (the workbench as a
runtime with its recorder for a node), `charts.rs` (the charts, with the
list of numbers, the lines over time, the curves of numbers against each other,
how those are looked at and what a line is drawn with in `charts/`),
`feed.rs` (the background threads), `app.rs` (the windows), `app/cards.rs`
(how the graph is drawn and handled) and `app/details.rs` (the details
window) are about 6,111 lines together, and `triq-tap` another 170. The graph is drawn with `triq-snarl` (egui-snarl, with changes), and the
windows and the charts are arranged with `egui_tiles`, by the rules that
`triq-views` has for panes (`panes.rs` there). The tests drive the
real window code without opening a window, with a simulated pointer where it
matters, and write pictures to `target/tmp`: `windows.png`, `workbench.png`,
`graph.png`, `focus.png`, `draft.png`, `group.png`, `group-inside.png`,
`charts.png`, `chart-colours.png`, `curves.png`, `space.png` and `settings.png`.

## Programs with their own main loop

A renderer or a device driver keeps its main thread. It can hold ports itself:

```rust
let ports: CameraPorts = rt.attach("camera")?;   // the node lives as long as the ports
ports.image.send_slice(&pixels)?;                // whenever the application likes
```

Or it can offer a factory whose nodes it creates itself, picking up requests in its own loop:

```rust
let cameras = rt.local_factory::<CameraPorts, CameraParams>("camera")?;
// in the application's loop:
while let Some(request) = cameras.try_next() {
    match request {
        Local::Spawn { name, params, ports } => { /* keep the ports */ }
        Local::Params { name, params } => { /* new settings */ }
        Local::Pause { name } | Local::Resume { name } => { /* stop or start its work */ }
        Local::Remove { name } => { /* drop the ports */ }
    }
}
if rt.stopping() { /* another program asked this one to shut down */ }
```

Most applications only want the current nodes, by name. `local_nodes` runs
the loop above and keeps the nodes, each with whatever the application adds:

```rust
let mut cameras: LocalNodes<CameraPorts, CameraParams, Shutter> = rt.local_nodes("camera")?;
// in the application's loop:
cameras.serve();   // what other programs asked for since last time
for (name, camera) in &mut cameras.nodes { /* camera.ports, .params, .paused, .state: Shutter */ }
```

A spawn request returns at once with the ports already bound, so nobody waits
for the application's loop. The application reports what only it knows with
`rt.report(node, problem)`, which shows as the node's error, and
`rt.set_factory_info(kind, json)`, which shows beside the factory (the
controllers that are plugged in, for example). See
`crates/triq/examples/app_loop.rs`.

## Views of your own

The workbench shows what is true of any node: the graph, the timing of every
connection, and the numbers inside any message that lists them. It cannot
draw a controller's sticks or a camera's picture, and it does not try.
Drawing those is the job of a **view**, and a view is two ordinary things in
one of the project's own programs:

- a kind of node with an input;
- something that draws what a node of that kind last received.

`triq-views` is the program around them: a runtime, and a window with a list
of the current views and a pane for each. A project writes its kinds of view,
and this:

```rust
fn main() -> triq_views::eframe::Result {
    triq_views::run(Runtime::builder("views"), |views| {
        views.add(ControllerViews::new(views.runtime())?);             // a kind that a crate wrote
        views.add(FrameViews::new(views.runtime(), views.window())?);  // and another
        views.add(Latest::new(views.runtime(), "gauge", degrees)?);    // one that is written right here
        Ok(())
    })
}

/// Everything a view of a small message needs: the message it listens to, and how the newest one is drawn.
fn degrees(ui: &mut egui::Ui, reading: &Reading) {
    ui.label(format!("{:.1} degrees", reading.celsius));
}
```

A complete program like it, with something to look at as soon as it runs, is
`crates/triq-views/examples/template.rs`: a thermometer, a kind of view that
shows what it reads, and one such view already wired. Copy it to start a
views program of your own.

```sh
cargo run -p triq-views --example template
```

`run` starts the runtime it is given, opens the window, and hands `views` to
your function, which tells it the kinds. Each kind offers its nodes on
`views.runtime()`. The runtime is the project's to configure, as in any
program: a project whose views do real work gives the runtime a pool for them,
`Runtime::builder("views").pool("views", 2)`, and each such view is placed in
that pool or on a thread of its own when it is created.

Who owns what:

| | Owner |
| --- | --- |
| What a kind of view listens to, and how it draws | the crate that writes the kind |
| The views (they are nodes), their inputs, the window and how it is arranged | the views program, in its own runtime |
| Saying which kinds of view can be created | that runtime, as every runtime says what it offers |
| Finding the kinds, creating a view, wiring it, pausing and removing it | the workbench, the `triq` tool, or any other program |
| Knowing that a node is a view | nobody: to triq and to the workbench it is a node with an input |

So a new kind of view is written in a crate of the project and handed to its
views program. triq is not touched, and neither is the workbench, which runs
unchanged and lists the new kind as soon as that program runs. Each of
the two windows draws at its own pace, and neither stops when the other does.

What the views program does for every kind:

- Every view is listed as soon as its node exists, and has a pane, which the user arranges like
  the workbench's windows: see [Arranging panes](#arranging-panes). The cross on a pane closes the
  view, not its node. Click the view in the list to open it again, or drag it from the list to
  where it should go.
- The program remembers the size and place of its window and how the views were arranged. Nodes
  are not kept from one run to the next, so a view returns to its old place when a node with its
  name exists again.

A kind of view is anything that says which views there are and draws one:

```rust
pub trait Kind {
    fn names(&mut self) -> Vec<String>;                 // the views of this kind there are now
    fn show(&mut self, ui: &mut egui::Ui, name: &str);  // draw one, in the room it is given
}
```

Who runs the nodes behind the views depends on how much work a message takes:

| | The window runs them | The runtime runs them |
| --- | --- | --- |
| Written as | `Latest::new(runtime, kind, draw)` | a `Kind` of the project's own |
| Offered with | `rt.local_nodes(kind)`, by `Latest` | `rt.register_with(kind, ...)` |
| A message is read | by the window, as it draws | on the thread or pool the node was placed on |
| The window | reads each node's input, then draws | draws what the nodes left for it |
| Right for | small messages: a controller's state | large ones: a camera's frame, scaled down first |
| Example | the view of a controller's state (`gamepad/view.rs` below) | the view of a camera's picture (`image/view.rs` below) |

A project that already has a window makes its own `Views::new(runtime,
window)` and draws it with `Views::show`. Views are drawn with the egui that
`triq-views` was built with, re-exported as `triq_views::egui`. A crate that
only defines a kind of view should depend on `triq-views` without its default
features; it then builds no window. The crate is about 530 lines.

The workbench is also a widget, `Workbench::show`, for a project that does
want everything in one window. That window is then drawn with the egui the
workbench was built with, re-exported as `triq_workbench::egui`, and all of it
is drawn again whenever any part of it has something new.

## Programs built on it

`triq-nodes` uses the library the way any project does: one workspace, with a
crate for the messages and one for each peripheral, simulator and algorithm.
Each crate of nodes is a library and two small programs, one that offers its
nodes and one that is a window with its views. It is not public yet. How a library of
your own is laid out, called and registered is in
[A library of your own](#a-library-of-your-own).

| Crate | What to read it for |
| --- | --- |
| `triq-message-types` | messages kept apart from whoever sends them, each with its view beside it: `gamepad/view.rs` is a view of a small message, in one call; `image/view.rs` a view whose nodes the runtime runs |
| `triq-peripheral-xbox` | a device as a node; which device is a setting, not a wire; a program that keeps its own loop |
| `triq-simulator-bevy` | nodes inside an engine's own loop; large frames with a header |
| `triq-algorithm-stereo-depth` | a node that does heavy work, on every core, and pairs two inputs by when they were sent |

## Delivery

The only queue is iceoryx2's, one per connected input. An output chooses how it behaves:

| `#[port(...)]` | On | Meaning | Default |
| --- | --- | --- | --- |
| `queue = N` | output | samples each input can have waiting | 32, or 2 for slices |
| `reliable_ms = N` | output | wait up to N ms for a full input, then fail with `Error::Undelivered` | off: a full queue drops its oldest sample and the sender never waits |
| `subscribers = N` | output | how many inputs may connect | 8 |
| `hold = N` | output | samples an input may hold at once | 2 |
| `depth = N` | input | samples to keep waiting, at most the output's `queue` | the output's `queue` |

A node that wants a different buffer builds it in plain Rust from what triq reports:
`send` returns how many inputs received the sample, `output.subscribers()` says
whether anyone is connected, and `input.lost()` counts samples that were overwritten.

Sending: `send(value)` copies a value into shared memory once; `loan()` gives
shared memory to fill in place; slices (`Output<[T]>`) take any length with no declared size.
A loan holds default values when it is handed over, which for a slice is one
quick pass over the memory. Data that already sits somewhere else is sent
with `send_slice`, which copies it in once without setting anything first.

## Headers

A slice says nothing about itself except its length. Whatever else the receiver
needs goes in a header: a second, small `#[repr(C)]` type that travels in the same
sample, beside the data.

```rust
#[derive(Debug, Clone, Copy, Default, ZeroCopySend, Fields)]
#[repr(C)]
#[type_name("Frame")]
struct Frame { width: u32, height: u32, number: u64 }

#[derive(Ports)]
struct CameraPorts {
    image: Output<[u8], Frame>,          // pixels, and what they are
}

let mut frame = ports.image.loan(width * height * 4)?;
render_into(&mut frame);                 // the pixels, written in place
*frame.header_mut() = Frame { width, height, number };
frame.send()?;

let frame = viewer.image.recv()?.unwrap();   // viewer.image: Input<[u8], Frame>
show(&frame, frame.header().width, frame.header().height);
```

The header is part of the message type, shown as `u8[] + Frame`, so an input
that expects another header, or none, is refused when it is connected. Without
a header, the size would have to be packed into the first bytes of the pixels, by a
convention each side has to know and nothing checks.

## What a message holds

iceoryx2 knows a message type by its name, size and alignment, and nothing of
what is inside. A tool that was not built with the type could show only bytes.
So every message type derives `Fields`, and lists its numbers: what each is
called, where it begins, how it is stored.

```rust
#[derive(Debug, Clone, Copy, Default, ZeroCopySend, Fields)]
#[repr(C)]
struct Reading { valid: bool, pose: Pose, at: f64 }
// valid, pose.translation[0] ... pose.rotation[3], at
```

A member that is a struct lists its numbers under the member's name. An array
lists its numbers by index, up to the first 64 of a long array. A type whose
numbers cannot be listed, such as an enum, says so in one line:
`impl Fields for Mode {}`.

None of this travels with the messages. The runtime that owns an output
answers for it: `Remote::layout("imu", "pose")` returns the list, for the
message and for its header, and `Field::read` takes a number out of the bytes
of a message.

## Where the code is

| File | Lines | What it holds |
| --- | ---: | --- |
| `message.rs` | 224 | message types, headers, the stamp on every sample |
| `fields.rs` | 132 | the numbers a message lists, and reading one from bytes |
| `port.rs`, `port/output.rs`, `port/input.rs` | 754 | `Output`, `Input`, `Sample`, `Loan`, port declarations |
| `node.rs` | 328 | the `Node` trait, `Trigger`, `Placement` |
| `executor.rs` | 231 | the thread that waits for work, or polls for it, and runs nodes |
| `executor/workers.rs` | 57 | the optional dispatcher behind shared pools |
| `runtime.rs` | 761 | `Runtime`: its pools, spawn, factories, connect, settings, inventory |
| `runtime/local.rs` | 176 | factories whose nodes the application runs |
| `runtime/group.rs` | 133 | which group a node is in, and kinds that create a group of nodes |
| `control.rs`, `remote.rs` | 548 | requests between programs, discovery, change announcements |
| `inventory.rs`, `error.rs`, `raw.rs`, `lib.rs` | 457 | report types, what a change makes of settings, the error type, iceoryx2 type names |
| `rates.rs` | 217 | how fast samples pass through each port, from the reports of the machine of late, and what a port slower than the reports reads |
| `unfinished.rs` | 152 | getting past a service that a program was removing as it ended, and clearing away one that a program was making |
| `programs.rs` | 124 | the programs of triq on the machine, and the folders registered to hold them |

About 4,300 lines including comments, plus the derive macros (108) and the command-line tool (347).
Tests are in `crates/triq/tests`, one file per subject.

## Measurements

These numbers come from the benchmark program in this repository,
`crates/triq-bench`, which is not a crate to depend on. It has two workloads.
`hop` is one node sending to one node in another process. `mesh` is pairs of
nodes sending to each other, in pools of threads that are either all in one
process or each in a process of its own; a message that takes longer than
200 µs counts as late. Each row is a single run on a desktop that was not idle
(Apple M5, macOS 27, release build, AC power). Latency is measured from just
before a node hands a message to its output until the receiving node has it.

| Workload | Result |
| --- | --- |
| Two processes, 128 bytes at 10 kHz, 30 s | p50 5, p99 8, max 105 µs; 0 lost |
| 30 nodes at 5 kHz, one process, 3 pools of 10, 60 s | p50 7, p99 26, max 439 µs; 0 lost; 9 late |
| Same, 5 pools of 6 | p50 7, p99 24, max 126 µs; 0 lost; 0 late |
| Same, 3 processes of 10 threads | 0 lost in two runs. One: p50 7, p99 22, max 1,958 µs, 317 late. The other, which generated only 98.7% of its nominal rate: p50 7, p99 47, max 33,798 µs, 21,041 late |
| Same, 5 processes of 6 threads | p50 7, p99 19, max 212 µs; 0 lost; 2 late |

Other findings:

- A 1 MiB frame filled in place takes as long as 128 bytes (p50 30 µs at 1 kHz); copied in, p50 111 µs.
- At 1 kHz the median is about 30 µs whatever the size. That is the operating
  system waking an idle thread; a receiver that polls sees under 1 µs.
- Shared pools cost more than expected under this load: p50 26, p99 66 µs
  against 8 and 44 for ordinary pools.

**A polling pool**, measured later on the same machine, each number a single run of 8 s. One hop
between two processes, 128 bytes, the receiving node on a thread of its own or on a polling pool
of one thread:

| Messages | Receiver sleeps | Receiver polls |
| --- | --- | --- |
| 60 a second | p50 47, p99 97, max 112 µs | p50 6, p99 20, max 22 µs |
| 1 kHz | p50 20, p99 42, max 103 µs | p50 5, p99 10, max 35 µs |
| 10 kHz | p50 5, p99 8, max 96 µs | p50 4, p99 9, max 46 µs |

- A thread that polls has a message in the 5 µs a thread that sleeps takes only when messages
  come too fast for it to fall asleep. It is not under 1 µs: it learns of a message as a
  sleeping thread does, by the sender's signal, which is most of those 5 µs.
- Two nodes sending to each other at 1 kHz: p50 12, p99 30 µs on one thread of a pool, and
  31 and 39 µs on two threads or in two programs; p50 3, p99 6 µs on one polling thread, and
  6 and 11 µs on two.
- With every core of the machine busy with other work, the same hop at 60 a second took p50 44,
  p99 851, max 994 µs with a receiver that sleeps, and p50 23, p99 880, max 1,386 µs with one
  that polls: polling does not help there. With that other work held to a lower standing
  (`taskpolicy -c utility`) it took p50 28, p99 62, max 75 µs sleeping and p50 8, p99 45,
  max 49 µs polling: what a busy machine needs is for the threads that matter to stand above
  the rest, which triq does not arrange.
- A polling thread took 0.3 to 0.4 ms from each 13 ms of the work that kept the cores busy.

```sh
cargo run --release -p triq-bench -- hop --rate 10000 --bytes 128 --seconds 30 [--polling]
cargo run --release -p triq-bench -- mesh --groups 3 --threads 10 --seconds 60 [--processes] [--shared] [--polling]
```

## Not there yet

- Anything across the network.
- Linux and Windows: see [Platforms](#platforms).
- Requests are served one at a time, so a slow `Node::new` delays other requests to that runtime.
- A program that is killed in the instant it *makes* a service leaves a file that stands in
  the way of that service until `triq mend` is run: triq does not clear that one away by
  itself. (One killed while it removes a service is got past: see "From another program".)

## Build and test

```sh
cargo test -p triq                # the library alone
cargo test --workspace            # with the workbench and the tap
cargo clippy --workspace --all-targets -- -D warnings
cargo run --example pipeline      # one process
cargo run --example station -- left   # then see the top of examples/station.rs
```

In this repository triq builds on the iceoryx2 fork, at the commit that the
workspace `Cargo.toml` names; see [Platforms](#platforms).

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
