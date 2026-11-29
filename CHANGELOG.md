# Changes

## Not yet released

- **Lines pasted in `triq serve --term` can be changed before they are run.** Several lines
  pasted at once on its command line were shown as they were, to be run or forgotten, while
  the page had a box for them that is typed in. The terminal has that box now: the arrows
  move in it, a letter goes where the cursor is, `Ctrl-N` adds a line and `Ctrl-K` takes one
  out, and `Enter` runs what the box holds then.
- **A wire that is clicked stands out from one end to the other.** Among many wires, one
  was followed by eye alone. A click on a wire in the workbench's graph draws it wider, on a
  glow of its own colour and over the other wires, with a ring around the pin at each of its
  ends, until it is clicked again or a click beside the cards lets it go.
- **`Tidy` counts the length of wires.** It put every card a column on from what feeds it,
  so a lot was one long row: a wire that passed cards by was as long as their columns are
  wide, and the wire that leads back in a loop as long as the row. It now weighs how much
  wire there is to follow, a wire that is taken round cards counting for more than its
  length, and puts a card under a card that feeds it wherever there is less to follow for
  it. The steps of a stack that all hear one vehicle are one under another beside it. A
  card that nothing feeds is level with what it feeds.
- **A wire that is taken round cards keeps clear of more.** One that goes back between two
  cards went behind a card that lay under every place between them: it goes round them all.
  One that goes up beside a card wider than its own went behind that: it goes up beyond it.
  And one could go across right along a wire that is a level curve: it keeps the room of a
  wire from it.
- **`Tidy` lays the graph out in columns, lot by lot.** Each card went a column to the right
  of whatever fed it and under whatever was there: columns did not line up, two cards that
  only talked to each other could be far apart with the wires of others across theirs, and
  the cards of a loop were put where the order they came in happened to. Cards that are wired
  together are now a lot of their own, one lot under another; every card of a lot has a
  column, a column on from the furthest of what feeds it; and down a column each card is
  level with what it is wired to where there is room. Of a loop one wire leads back.
- **A wire that would pass behind a card is drawn round it.** A wire that goes forward was a
  curve whatever was in its way. Where the curve would pass behind a card that is neither of
  its ends, it is drawn of level and upright stretches that keep clear of the cards, as a
  wire that goes back is.
- **The list of runtimes tells what a runtime offers from what it has.** Its kinds, its kinds
  of group and its nodes are each under a line that says which they are; a button that makes
  a group has the colour of what is chosen and how many nodes it makes beside it; and a node
  has a mark before its name that says whether it runs.
- **Lines pasted on the page's command line can be changed before they are run.** Several
  lines pasted at once were shown as they were, to be run or forgotten. They are in a box that
  is typed in now: a line is changed, taken out or added there, and `Run them` runs what the
  box holds.
- **A wire that goes back is taken round its two cards.** In the workbench's graph a wire to
  an input left of its output, as one wire of every loop is, turned round behind its output
  and passed behind the card it left and the card it came to: which pin it was of could not
  be seen at either end. It leaves its output to the right now, goes across between the two
  cards, or over or under both where they are side by side, and comes into its input from the
  left. Two such wires share no stretch: each goes across beside the others, and up and down
  beyond them. Wires that go forward are curves as before.
- **The workbench no longer closes when a chart has no room for what its grid writes.** With
  the Charts in a pane a few lines high, as when they share a low place with other windows
  and come to the front there, a chart was lower than one of the values its grid writes on
  it, and the workbench ended with `min > max`. What is written on a chart is left out where
  the chart has no room for it: on a chart of lines, and on one of numbers against each
  other. A chart held still with less of the past kept than a twentieth of a second had the
  same fault in its window of time.
- **In a terminal that draws octants, `triq serve --term` has the page's own letters.** Its
  name and its headings were letters of five squares, two squares to a letter of the
  terminal, which is as fine as every terminal draws: a heading was three lines high. Of
  octants, eight squares to a letter, a heading is the page's own letters, read out of its
  font, two lines high; and the name is those letters twice as large, each over the edge of
  the one before it, with its side and the deep of its colour behind it, as on the page.
  `Settings` chooses between `Fine` and `Squares`, with `l`, and it is remembered. With
  nothing chosen it is `Fine` in Rex, which is known to draw octants, and `Squares` elsewhere:
  a terminal cannot be asked, and one that does not draw them shows a box for each.
- **A service that a program was removing as it ended no longer stands in the way.** iceoryx2
  removes a service in steps, when the last program lets go of it. A program that ended between
  two of them, killed in that instant or ended while a thread of it was still letting go, left
  a service that could be neither opened nor made again. A runtime of that name then failed to
  start, with `IsMarkedForDestruction` or `HangsInCreation`; and when it was `_triq/changes`,
  on which every runtime says that it changed, every runtime on the machine did, until the
  files were deleted by hand. Wherever triq opens a service or makes one, it now gets past
  that: it asks iceoryx2 to take the program out of the service, which removes the service if
  no program holds it and leaves it as it is if one does, and makes it anew. It costs the
  second that iceoryx2 waits before it refuses, once. A service that a program was *making* as
  it ended is not got past so: `triq mend`, next, clears that one away.
- **`triq mend` clears away what programs left unfinished as they ended.** A program that is
  killed in the instant it makes a service leaves the file that was to describe it, with
  nothing in it. iceoryx2 takes that for a service that will be finished yet, and has no way
  to remove it: a runtime that needs the service failed with `HangsInCreation` until the file
  was deleted by hand. It still fails, and now says that `triq mend` clears the file away.
  The command, and `triq::mend()` for a program, clears away every service on the machine
  that a program left unfinished, one it was making and one it was removing, and says which.
  It looks twice, a second apart, so that nothing a program is at this moment is touched, and
  leaves every service that some program holds. It is on the cheat sheet of `triq serve`, on
  the page and in the terminal, under `Mend`.
- **A port slower than the looks at the machine keeps its rate between its samples.** A rate
  is counted over the last half second, timed by when the samples were sent. Counted so, a
  port that sends once a second read 1 and 0 in turn, as every other look had nothing new: in
  the workbench beside its pin, and in the chart of its connection as a line that went up and
  down every second. A look with nothing new now leaves the port the rate it had by its last
  samples, until it has been silent three times as long as they were apart; then it reads 0.
  So one a second reads `1.0/s`, one every ten seconds `0.10/s`, and a port that sends four
  hundred a second and stops reads 0 at the next look, as before. From when the next sample
  is late the rate says for how long nothing came, and the tool, the page of `triq serve` and
  its terminal write that after it: `0.33/s (0 for 5 s)`. A port's first samples have no
  rate, where one sample read `2/s` for a moment; and a rate under one a second is written
  with two decimals. One piece of code counts all of it, `triq::Rates`, with `triq::Counter`
  for one counter's part, which the workbench's charts use. `Rates::take` gives a `Rate` for
  each port, with `per_second` and `silent`, and `GET /api/rates` of `triq-serve` the same.
- **A chart is drawn as fast zoomed out as zoomed in.** Every frame, a chart went through
  every point it showed of every line: with half an hour of a number that comes four hundred
  times a second, 690,000 points a line, 6.6 ms a line a frame. Beside the points of a number
  the workbench now keeps the lowest and highest value of each stretch of them, and a chart
  with many more points across it than pixels is given those: 0.06 ms for the same line, and
  the same picture. What is said under the pointer is found without going through the points,
  and is still the value of the point itself. A number's past takes a fifth more room.
- **The workbench's two boxes that search take patterns.** In the box over `Runtimes` and in
  the one over the list of numbers, each word is a regular expression, as `triq list --filter`
  takes one: `alpha|bravo`, `^quadcopter/`, `(state|estimate)$`. Each word is still to be
  found, in capitals or not, and is looked for as it is written too, so that what was typed
  before finds what it found.
- **`triq list` and `triq watch` take `--filter <pattern>`, and `triq watch` says how fast
  samples pass through each port.** A pattern is a regular expression, looked for in each
  node's name, written `runtime/node`, in its kind and in its group: `triq watch --filter
  'alpha|bravo'` is the nodes of either, under their runtimes, and nothing else. Watching, each
  input and output has its rate after what it carries, as `400/s`, from the second look at the
  machine on. The command line of `triq serve` takes the same, on the page and in the terminal,
  offers the word, and has the rates in a list as well as in one that is kept up to date:
  `triq-serve` counts them, and answers `GET /api/rates` with them. Its list is in columns: on
  the page the kinds no longer begin where each node's count of runs ends, and a runtime's
  process and its pools no longer run together; in the terminal the names and kinds of a
  runtime's nodes are as wide as the widest.
- **A folder for the records is made inside one that is not there yet, at any moment.** Such a
  folder, chosen in the Settings of `triq serve`, was now and then refused with `Permission
  denied`. iceoryx2 narrows what a new folder is let have for the moment in which it binds a
  socket; the outer folder, made in that moment, could not be gone into to make the inner. Each
  folder is now given its mode before the next is made in it.
- **`triq::Rates` is what the reports of the machine say of rates.** Samples a second through
  every port, by its name, from the answers of `discover`. It began as the workbench's own
  working out of the rates beside its pins, moved into triq with `Reading` and
  `seconds_between`, which it is made of, so that the tool and `triq-serve` say the same
  numbers. `triq` depends on one crate more for the pattern: `regex-lite`, which has none
  under it.
- **An input is shown outside its group though something inside feeds it.** As an output
  is, below. Inside a group, `Group Input` now has one pin more, and a wire dragged from an
  input to it puts that input on the card of the group, to be fed from outside as well as
  from inside. `Group Input` is there in every group for that, also where the group hears
  nothing from outside. A right click takes the input off again, and which are shown is kept
  with the layout, beside the outputs.
- **An output is shown outside its group though something inside hears it.** The card of a
  group has the ports that are connected to nothing or to something outside: an output that a
  node of the same group hears was not on it, and could be wired only from inside. Inside a
  group, `Group Output` now has one pin more, and a wire dragged from an output to it puts
  that output on the card of the group, whatever hears it. `Group Output` is there in every
  group for that, also where nothing outside hears the group. A right click takes the output
  off again, and which are shown is kept with the layout.
- **The workbench says how fast it is drawn.** In the row at its top, small and grey: how many
  frames a second, over the last second. With a chart that has something on it open, the
  window is drawn again and again, and the number is how fast that goes; with nothing that
  moves it is drawn only when something changes, and the number is low for that reason.
- **A recording keeps every message as it was sent, and is of the outputs that are chosen if
  that is asked.** Beside the file of a topic's numbers there are two more: `.raw`, the bytes
  of its messages one after another, and `.json`, what those bytes are. So anything is
  recorded, whatever it holds, with nothing that knows its type: a topic of pictures is its
  pixels, frame after frame, and a film is made of them afterwards (the README has the
  `ffmpeg` line). Before, a topic was written as its numbers alone, and one with no numbers
  not at all. And the recorder has a third choice beside what is on the charts and
  everything: the outputs that are chosen, by `record this` under each output in the list of
  numbers, or by `triq change workbench/recorder '{"what": "chosen", "chosen": [...]}'`.
- **Two lines cross under the pointer on a chart.** One up the chart at that time, as before,
  and now one across it at that value, which is said beside the pointer with the rest.
- **A chart's values are steady, scaled by hand, or snapped; a grid can be drawn; and every
  chart is held still by itself.** A chart of numbers over time reaches from one round value to
  another that take in what it shows, widens for a value that would go outside, and does not
  narrow by itself. Before, its top and bottom were the largest and the smallest value in view
  at every moment: its `Snap` has them so again. The wheel zooms a chart's values and, with
  Shift held, its time; with Ctrl held, whatever scrolls zooms the values; a pinch zooms both;
  two fingers on a trackpad, or a drag, carry it: while the chart goes on as well as while it
  is held still. What was scaled by hand stays until `Fit values`, or two clicks on the chart.
  `Grid` draws lines at round values and times, each with its number. `Pause`, `Grid`, `Snap`
  and `Fit values` are written on every chart and are that chart's own; `Pause all charts`,
  over them, holds them all at one moment. A chart's grid, snap and scale are kept with the
  layout. On a chart that is held still the wheel alone zoomed the time before: that takes
  Shift now.
- **The workbench's charts are held still and looked around in, and what comes in is
  recorded.** `Pause` holds the charts at a moment while everything goes on being read: a chart
  of numbers over time is then dragged through time, zoomed with the wheel, or told from when
  to when it shows. `Record` writes every message that comes in to a folder of files, one for
  each topic, of the topics on the charts or of everything on the machine, under a name and in
  a folder that are chosen beside it. The recorder is a node of the workbench's own runtime, so
  `triq change workbench/recorder '{"recording": true}'` presses its button.
- **`triq serve --term`: the page's other face, in a terminal.** The same application, drawn
  in the terminal it is started in and handled by keys, with nothing served: programs started,
  told arguments, stopped and found again, the tool's command line with what it offers, the
  cheat sheet, pasted lines, the settings, and Quit that stops what runs or leaves it running.
  It asks the application the page's own requests, and works out what to show with the
  page's logic, in Rust and under the page's tests, so that the two do the same. It is drawn
  as near to the page as letters come: the name in squares over the faint graph, the headings
  in squares where the window is tall enough, cards with their family's colour at the edge,
  green for what starts and pink for what stops, and the page behind a window in front dimmed.
- **The workbench's runtimes are found by name or by process, and a kind that makes a group
  says so.** A box over `Runtimes` lists the runtimes that have what is typed in their name or
  in their process. A kind that is a group of nodes has `New group` on its button, and a line
  around it.
- **`triq json --kind <kind>` prints what is of one kind.** Each runtime with its nodes of that
  kind and the factory that makes them, in the shape `triq json` has, and no runtime that has
  nothing of the kind. The command line of `triq serve` takes it too, and offers the kinds
  there are.
- **A pane dropped on the name of another is side by side with it.** In the workbench, and in a
  views program, a window, chart or view that is dragged by its name and let go on the name of
  another, on that one's bar, becomes a group with it where the other was, the two side by
  side. On the name of a group it joins the group. Dropped at an end of a name, it is one more
  name on the bar, as before. `triq_views::panes::tidy` takes a `panes::Carried` now, which a
  `Behavior` tells of each name and asks for the highlight.
- **`triq serve`: triq's programs in a browser.** `triq-serve` serves a page to this machine
  alone that starts triq's programs as processes, more than one of each under names of their
  own, shows what they print, in the card of each or in a window as large as the page, and
  stops them. It has a line for the commands of the `triq` tool, on a tab that has the whole
  width, which offers the names of the machine as they are typed and draws what comes of a
  command. What it starts does not depend on it: a program may be left running when
  `triq-serve` ends, and the next one finds it again by its record. What the page does a
  script or a language model can ask as well, with the token it prints.
- **A program says what it takes.** `triq::help(takes)`, first in `main`, prints that, and a
  line about `--help` itself, and ends when the program is started with `--help` or `-h`. `triq-workbench`, `triq-bench` and
  `triq-serve` answer so, and the page of `triq serve` shows a program's answer where its
  arguments are typed.
- **A folder of programs is registered once**, with `triq register <folder>`, in a file, and
  its programs are found from then on with nothing on the `PATH`. `triq::programs()` and
  `triq::program(name)` find them for a program of your own.
- **`triq <program>` runs the program `triq-<program>`**: the one beside the tool, or on the
  `PATH`. `triq workbench` starts the workbench, and a program of a project built on triq is run
  the same way. Typed alone, `triq` lists the programs it has found.
- **The workbench's list of numbers is node by node, and is searched.** In `Charts`, what a node
  hears and sends is folded away under the node's name until that is clicked, and a box lists
  what has every word typed in it in its name: a runtime, a node, a port, or part of one. The
  box that chooses a runtime and the search stay at the top as the list scrolls.
- **Some of a node's settings can be changed, and the rest left.** `Runtime::change_params` and
  `Remote::change_params` take the settings to change, by name, and `triq change <runtime/node>
  <json>` does the same from a terminal. `set_params` and `triq set` go on replacing all of
  them, so that a setting left out is its default again. A runtime built with 0.2.0 does not
  know the new request, and says so.
- **The workbench changes the settings that were edited, and leaves the rest.** `Apply changes`
  in a node's details asks for what was typed that differs from what the node had, and says
  which settings those are; `Replace all` asks for all of them as written, as `Apply` did.
  Text that nobody is typing in now keeps up with the node. `triq::merged` is what a change
  makes of settings, for a tool that shows it before asking.
- **A number in a node's settings reads back as exactly the number it is**, for an `f64` and a
  whole number of up to 64 bits. Settings are shown as text; read back from it, a few numbers
  came back one step of rounding away, so that settings sent back as they were shown were not
  always the same settings. This turns on `serde_json`'s `float_roundtrip`, and Cargo turns a
  feature on for every crate of a project that has triq in it: their own JSON is read exactly
  too, a little more slowly.
- **A node's own refusal is no longer taken for an old runtime's.** A value a node did not know
  for a setting that is one of a few names came back from another program as "the runtime was
  built with an earlier triq". It comes back as the node's words.
- **The workbench pauses, starts again and removes a whole group.** The details of a group have
  `Pause all`, `Resume all` and `Remove all`, which ask every node in it, those of the groups
  inside it too, and its list of nodes says which of them do not run.
- **A pool whose threads never sleep.** `Runtime::builder("robot").polling_pool("fast", 1)` is a
  third kind of pool. A node placed in it keeps one of its threads, as in `pool`, and that thread
  looks for work again and again in place of sleeping until some comes: a message to the node
  costs no thread wake-up, 5 µs where a thread that had fallen asleep takes 20 to 50, and each
  thread of the pool keeps a processor core busy. On a machine whose cores are all busy it gains
  nothing. `triq list` and the workbench say which pools poll.
- **`PoolInfo` has a field more**, `polling`. A program that builds one itself has to name it;
  one that reads an inventory goes on as before, and a runtime of 0.2.0 is read as having no
  pool that polls.

## 0.2.0

What a project that used 0.1 has to change:

- **`Node::tick` is told which period elapsed:** `fn tick(&mut self, ports: &mut Self::Ports, period: usize)`.
  A node with one period takes `_: usize` and goes on as before.
- **`Trigger` is no longer `Copy`.** It has a fourth variant, `Trigger::Several`.
- **A connection ends with the node it is to.** In 0.1 an input went on waiting for an output
  by its name after the node behind it was removed, or its program stopped, and heard whatever
  node was given that name next. Now the connection is gone with the node, and is made again by
  whoever wants it.
- **A connection needs both its ports.** Connecting to an output that no node sends on is refused
  with `Error::Unknown`, where 0.1 waited for one to appear.
- **`Member`, one node of a `Group`, has a field more**, `group`. A group is best written with
  `Group::new().spawn(...)`, which fills it in.

What is new:

- **Several periods.** `Trigger::Every(fast).and_every(slow)` calls `tick` on each period,
  timed on its own, with its number. A node has room for 63.
- **Groups.** A node says which group it is in (`Runtime::set_group`, and `Remote::set_group`
  from another program); a group inside another is `outer/inner`. A runtime offers several
  nodes, wired together, as one kind (`Runtime::register_group`), and some of them may be in a
  group inside it (`Group::group`).
- **A node that takes one message a run** is run again at once while more waits for it, and the
  other nodes on its thread have their turn in between.
- **A program that looked at other runtimes** (`Remote`, `discover`) leaves nothing of itself
  behind when it ends.
- **The workbench is on crates.io:** `cargo install triq-workbench`. Since 0.1 it drafts changes
  and applies them together, groups nodes as Blender does, colours each runtime, and charts any
  number over time, two numbers against each other, or three in space.
- **`triq-snarl`**, the graph the workbench draws: egui-snarl, ported to egui 0.37, with the
  changes the workbench needs.
- **On macOS** the iceoryx2 fork is set once per machine, in `~/.cargo/config.toml`; see
  "Platforms" in the README.

`triq-macros`, `triq-views` and `triq-tap` have not changed, and are 0.2.0 so that every crate
of triq has the same version.

## 0.1.0 and 0.1.1

The first releases, on 2026-11-17.
