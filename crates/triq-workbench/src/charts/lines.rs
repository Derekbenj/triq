//! A chart of numbers over time: the lines on it, their names, and how they are drawn.
//!
//! From which value to which a chart reaches is steady: it is found on round numbers when
//! the chart first has values to show, widens for a value that would go outside, and does not
//! narrow by itself. A chart that is scaled by hand stays as it was put, until it is told to
//! fit again. And where the charts are told to snap, each reaches from the lowest value in
//! view to the highest, whatever those are.
//!
//! The pointer looks around in a chart: the wheel zooms its values, and with Shift held its
//! time; with Ctrl held, or ⌘, whatever scrolls zooms the values; a pinch zooms both; two
//! fingers on a trackpad, or a drag, carry it. A chart that goes on ends at the present, so it
//! is carried through time only while it is held still.
use super::pen::{self, Pen};
use super::view::{marks, round_step, tick};
use super::{Carried, Chart, Kind, Recorded, carried, held_over, mark};
use crate::history::{Connection, History, Stat};
use eframe::egui::{
    self, Align, Layout, MouseWheelSource, Painter, Pos2, Rect, Role, Sense, Stroke, Ui, UiBuilder, WidgetInfo,
};
use serde::{Deserialize, Serialize};
use std::hash::{DefaultHasher, Hash, Hasher};

/// How far behind the present the lines of what runtimes report end, in
/// seconds. The machine is read ten times a second, so the newest point is up
/// to a tenth of a second old, and a little more by the time it has been
/// fetched. Ended this far back, such a line always has a point to run on to,
/// and slides along instead of jumping forward with every reading.
const BEHIND: f64 = 0.15;
/// The least time a chart that is looked around in is zoomed in to, in seconds.
const SHORTEST: f64 = 0.05;
/// How far the wheel turns to zoom a chart by e, in points: as for the charts of numbers
/// against each other.
const ZOOM: f32 = 200.0;
/// How far apart the lines of a grid are on the screen, at the least.
const SPACING: f64 = 60.0;
/// The least that a chart reaches across, as a part of how far its values are from 0: nearer
/// than that, they could not be told apart.
const NEAREST: f64 = 1e-9;

/// What a line on a chart follows: a number, over time. It is known by what
/// it is called, so a chart that is kept from one run to the next draws it
/// again when something of those names is running.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Trace {
    /// One number of a connection.
    Heard { connection: Connection, stat: Stat },
    /// How many samples a second an output sends.
    Sent { output: String },
    /// One number inside the messages of a topic.
    Inside { topic: String, number: String },
}

impl Trace {
    /// What the number is called among the others of its connection, output or topic.
    pub(super) fn word(&self) -> &str {
        match self {
            Trace::Heard { stat, .. } => stat.name(),
            Trace::Sent { .. } => Stat::Rate.name(),
            Trace::Inside { number, .. } => number,
        }
    }

    /// What the line is called on a chart.
    fn name(&self) -> String {
        match self {
            Trace::Heard { connection, .. } => format!("{} {}", connection.to, self.word()),
            Trace::Sent { output: of } | Trace::Inside { topic: of, .. } => format!("{of} {}", self.word()),
        }
    }

    /// What the number counts in, written after it. Nobody says what a number inside a message counts in.
    pub(super) fn unit(&self) -> &'static str {
        match self {
            Trace::Heard { stat, .. } => stat.unit(),
            Trace::Sent { .. } => Stat::Rate.unit(),
            Trace::Inside { .. } => "",
        }
    }

    /// The number as it stands.
    pub(super) fn latest(&self, recorded: Recorded<'_>) -> Option<f64> {
        match self {
            Trace::Heard { connection, stat } => recorded.history.latest(connection).map(|point| stat.of(point)),
            Trace::Sent { output } => recorded.history.sending(output),
            Trace::Inside { topic, number } => recorded.signals.latest(topic, number),
        }
    }

    /// The number from the time `since` to the present, `now`, as far as it
    /// is drawn: pairs of time and value, oldest first. `fine` is how many
    /// points the chart wants across that time at the least: a number inside
    /// messages may have a thousand times more, and is then given as the
    /// lowest and highest of each stretch of them.
    fn line(&self, recorded: Recorded<'_>, since: f64, now: f64, fine: usize) -> Vec<(f64, f64)> {
        match self {
            Trace::Heard { connection, stat } => recorded.history.line(connection, *stat, since, now - BEHIND),
            Trace::Sent { output } => recorded.history.sent(output, since, now - BEHIND),
            // It came with a message, and the message is here.
            Trace::Inside { topic, number } => recorded.signals.line(topic, number, since, now, fine),
        }
    }

    /// The number as it was nearest a time: when that was, and the value. `drawn` is its
    /// line as the chart draws it, which for a number inside messages may not be every point.
    fn nearest(&self, recorded: Recorded<'_>, drawn: &[(f64, f64)], at: f64) -> Option<(f64, f64)> {
        match self {
            Trace::Inside { topic, number } => recorded.signals.nearest(topic, number, at),
            _ => drawn.iter().min_by(|one, other| (one.0 - at).abs().total_cmp(&(other.0 - at).abs())).copied(),
        }
    }
}

/// One line on a chart: the number it follows, and what it is drawn with.
#[derive(Serialize, Deserialize)]
pub(super) struct Line {
    pub(super) trace: Trace,
    /// Kept as the line's own, as charts were kept before a line had more than a colour.
    #[serde(flatten)]
    pub(super) pen: Pen,
}

impl Line {
    /// A line that follows a number. The chart it is put on gives it a colour.
    pub(super) fn new(trace: Trace) -> Self {
        Self { trace, pen: Pen::default() }
    }
}

/// Written over the chart of that number, which shows so many seconds: the
/// colour, name and newest value of each line. The colour is a button that opens a picker, and the line is taken
/// by its name to be put down on another chart, or on another row here: it
/// takes that row's place, and the lines are drawn in the order of their rows,
/// the last over the others. Of the three buttons after the value, the eye
/// hides the line, the next opens how it is drawn, and the last takes it off.
pub(super) fn names(ui: &mut Ui, (chart, shown): (usize, f64), lines: &mut Vec<Line>, recorded: Recorded<'_>) {
    if lines.is_empty() {
        ui.weak(Kind::Time.hint());
        return;
    }
    let order: Vec<usize> = lines.iter().map(|line| line.pen.shade).collect();
    let (mut taken_off, mut put_down) = (None, None);
    for (number, line) in lines.iter_mut().enumerate() {
        // A row is known by what its line follows, and keeps its picker when the rows above it go.
        let row = ui.push_id(egui::Id::unique(&line.trace), |ui| {
            ui.horizontal(|ui| {
                line.pen.well(ui);
                let taken = Carried::Line { chart, shade: line.pen.shade };
                // A line that is hidden is named faintly.
                let named = |ui: &mut Ui| {
                    if line.pen.hidden { ui.weak(line.trace.name()) } else { ui.label(line.trace.name()) }
                };
                let name = carried(ui, ui.scope_id().with("name"), taken, named);
                let name = name.on_hover_text("Drag it onto another chart to move it there, or onto another name here");
                if let Trace::Heard { connection, .. } = &line.trace {
                    name.on_hover_text(format!("from {}", connection.from));
                }
                // A number may be on a chart before anything by its name is running.
                match line.trace.latest(recorded) {
                    Some(value) => ui.weak(written(value) + line.trace.unit()),
                    None => ui.weak("nothing yet"),
                };
                line.pen.eye(ui);
                pen::more(ui, |ui| line.pen.fading(ui, shown));
                ui.small_button("×").on_hover_text("Take this line off the chart").clicked()
            })
        });
        if row.inner.inner {
            taken_off = Some(number);
        }
        // Another line of the chart that is held over the row says where it will go, and goes there.
        let held = held_over(ui, chart, row.response.rect).filter(|(shade, _)| *shade != line.pen.shade);
        if let Some((from, let_go)) =
            held.and_then(|(shade, let_go)| Some((order.iter().position(|given| *given == shade)?, let_go)))
        {
            mark(ui, row.response.rect, from > number);
            put_down = let_go.then_some((from, number));
        }
    }
    if let Some((from, to)) = put_down {
        let line = lines.remove(from);
        lines.insert(to, line);
    } else if let Some(number) = taken_off {
        lines.remove(number);
    }
}

/// How long before the present an edge of a chart is, as it is written under the edge.
fn ago(seconds: f64) -> String {
    if (seconds - seconds.round()).abs() < 0.05 { format!("{seconds:.0} s ago") } else { format!("{seconds:.1} s ago") }
}

/// What the pointer asks of the chart it is over: how far it carries it, in points of the
/// screen, and how much nearer it wants its values and its time. The wheel zooms the values,
/// and with Shift held the time; a pinch zooms both. Two fingers on a trackpad carry the
/// chart, and so does a drag. With Ctrl held, or ⌘, whatever scrolls zooms the values and
/// nothing else: a trackpad has no wheel. Where the system does not say what it is that
/// scrolls, it is taken for a wheel.
fn asked(input: &egui::InputState, dragged: egui::Vec2) -> (egui::Vec2, f32, f32) {
    let (scrolled, pinched, held) = (input.smooth_scroll_delta, input.zoom_delta(), input.modifiers);
    let fingers = matches!(input.scroll_source(), Some(MouseWheelSource::Trackpad | MouseWheelSource::Momentum));
    // Some systems turn the wheel sideways while a key is held, and some make a pinch of it.
    let turned = ((scrolled.x + scrolled.y) / ZOOM).exp();
    match (held.ctrl || held.command, held.shift, fingers) {
        (true, ..) => (dragged, pinched * turned, 1.0),
        (_, true, _) => (dragged, pinched, pinched * turned),
        (_, _, true) => (dragged + scrolled, pinched, pinched),
        _ => (dragged, pinched * (scrolled.y / ZOOM).exp(), pinched),
    }
}

/// The lines of a chart of numbers over time, which ends at `now`: the present, or the moment
/// the chart was held still at. It says at its right edge the value at its top and the one at
/// its bottom, and under it when its left and its right edge are. With its grid, it has lines
/// across it at round values and up it at round times instead, each with its number.
///
/// From which value to which it reaches is as the chart was scaled by hand; or else, where
/// it snaps, from the lowest in view to the highest; or else steady. The largest is at the
/// top, or at the bottom if its axis is reversed. What the pointer does to the chart is what
/// it shows from the next frame on.
pub(super) fn lines(ui: &mut Ui, chart: &mut Chart, recorded: Recorded<'_>, now: f64) {
    let (paused, grid, snap) = (chart.paused, chart.grid, chart.snap);
    let (whole, drawn) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    // The drawing is called by the chart's name, for whoever cannot see it.
    let name = chart.name();
    drawn.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, &name));
    drawn.clone().on_hover_cursor(egui::CursorIcon::Grab);
    // Under the lines, a row that says what time the left and right edges are.
    let (area, foot) = whole.split_top_bottom_at_y(whole.bottom() - ui.spacing().interact_size.y);
    // Held still, it shows what it was looked around to.
    let (since, until) = chart.window.filter(|_| paused.is_some()).unwrap_or((now - chart.seconds, now));
    let (seconds, reversed) = (until - since, chart.view.reversed[1]);
    let corner = |ui: &mut Ui, within: Rect, layout: Layout, text: String| {
        ui.scope_builder(UiBuilder::new().max_rect(within).layout(layout), |ui| ui.weak(text));
    };
    // When its edges are: before the present, or before the pause if it is held.
    let (left, right) = match paused {
        None => (ago(seconds), "now".to_owned()),
        Some(pause) if pause - until < SHORTEST / 2.0 => {
            (format!("{:.1} s before the pause", pause - since), "the pause".to_owned())
        }
        Some(pause) => {
            (format!("{:.1} s before the pause", pause - since), format!("{:.1} s before the pause", pause - until))
        }
    };
    corner(ui, foot, Layout::left_to_right(Align::Center), left);
    corner(ui, foot, Layout::right_to_left(Align::Center), right);

    // A line that is hidden has no points here: it is not drawn, and the chart does not reach
    // for it. Two points for each pixel across show all there is to see of a line.
    let fine = 2 * area.width().max(1.0) as usize;
    let points = |line: &Line| if line.pen.hidden { Vec::new() } else { line.trace.line(recorded, since, until, fine) };
    let lines: Vec<Vec<(f64, f64)>> = chart.lines.iter().map(points).collect();
    let found = extent(lines.iter().flatten().map(|(_, value)| *value));
    // From which value to which it reaches. What it keeps to by itself is of the lines it
    // draws: with other lines, and after it was scaled otherwise, it is found anew.
    let mut of = DefaultHasher::new();
    chart.lines.iter().filter(|line| !line.pen.hidden).for_each(|line| line.trace.hash(&mut of));
    let (of, kept) = (of.finish(), chart.steady.take());
    let reach = match (chart.reach, found) {
        (Some(by_hand), _) => Some(by_hand),
        (None, Some(found)) if snap => Some(found),
        (None, Some(found)) => {
            let steady = steadied(kept.filter(|(lines, _)| *lines == of).map(|(_, reach)| reach), found);
            chart.steady = Some((of, steady));
            Some(steady)
        }
        (None, None) => None,
    };

    // A line along the very top or bottom is drawn whole, not cut in half by the edge.
    let inside = area.shrink2(egui::vec2(0.0, 2.0));
    let hovered = drawn.hover_pos().filter(|pointer| area.contains(*pointer));
    let across = |pointer: Pos2| f64::from((pointer.x - area.left()) / area.width());
    // How far up the values something is: from the smallest at 0 to the largest at 1.
    let along = |pointer: Pos2| {
        let up = f64::from((inside.bottom() - pointer.y) / inside.height());
        if reversed { 1.0 - up } else { up }
    };
    // What the pointer does: to the time it shows, and to the values.
    let dragged = if drawn.dragged() { drawn.drag_delta() } else { egui::Vec2::ZERO };
    let (carried, nearer, sooner) = match hovered {
        Some(_) => ui.input(|input| asked(input, dragged)),
        None => (dragged, 1.0, 1.0),
    };
    let moved = f64::from(carried.x / area.width());
    match paused {
        Some(pause) if moved != 0.0 || sooner != 1.0 => {
            let (about, kept) = (hovered.map_or(0.5, across), (pause - History::LONGEST, pause));
            chart.window = Some(looked((since, until), moved, f64::from(sooner), about, kept));
        }
        // A chart that goes on ends at the present: more or less of the past is all there is to ask.
        None if sooner != 1.0 => chart.seconds = (chart.seconds / f64::from(sooner)).clamp(1.0, History::LONGEST),
        _ => {}
    }
    let lifted = f64::from(-carried.y / inside.height()) * if reversed { -1.0 } else { 1.0 };
    if let Some(reach) = reach.filter(|_| lifted != 0.0 || nearer != 1.0) {
        chart.reach = Some(reached(reach, lifted, f64::from(nearer), hovered.map_or(0.5, along)));
    }
    // Two clicks fit it again, as its button does.
    if drawn.double_clicked() {
        (chart.reach, chart.steady) = (None, None);
    }
    let Some((low, high)) = reach else { return };

    let place = |(at, value): &(f64, f64)| {
        let (across, up) = ((at - since) / seconds, (value - low) / (high - low));
        let up = if reversed { 1.0 - up } else { up };
        egui::pos2(egui::lerp(inside.x_range(), across as f32), egui::lerp(inside.bottom()..=inside.top(), up as f32))
    };
    let (painter, dark) = (ui.painter_at(area), ui.visuals().dark_mode);
    if grid {
        // Lines across it at round values. And up it at round times, which are told by how
        // long before the present they are, or before the pause: the moment itself has no
        // line, since the chart's edge says when that is.
        let step = round_step(SPACING * (high - low) / f64::from(inside.height()));
        let across =
            marks(low, high, step).into_iter().map(|value| (place(&(since, value)).y, tick(value, step), value == 0.0));
        let apart = round_step(SPACING * seconds / f64::from(area.width()));
        let up = marks((now - until).max(apart), now - since, apart)
            .into_iter()
            .map(|before| (place(&(now - before, low)).x, format!("{} s", tick(before, apart))));
        ruled(ui, &painter, area, across.collect(), up.collect());
    }
    for (line, points) in chart.lines.iter().zip(&lines) {
        let placed = thinned(&points.iter().map(place).collect::<Vec<Pos2>>());
        // A point is as old as it is far to the left of the newest, in widths of the chart.
        let newest = placed.last().map_or(inside.right(), |newest| newest.x);
        let aged: Vec<(Pos2, f32)> = placed.into_iter().map(|at| (at, (newest - at.x) / inside.width())).collect();
        line.pen.draw(&painter, &aged, seconds, dark);
    }
    if !grid {
        let (top, bottom) = if reversed { (low, high) } else { (high, low) };
        corner(ui, area, Layout::top_down(Align::Max), written(top));
        corner(ui, area, Layout::bottom_up(Align::Max), written(bottom));
    }

    // Under the pointer, two lines that cross there: one up the chart at that time, and one
    // across it at that value. Beside it: what each line was at that time, if it has a point
    // within a second of it, when that was, and the value the pointer is level with.
    if let Some(pointer) = hovered.filter(|_| !drawn.dragged()) {
        let (at, level) = (since + across(pointer) * seconds, low + along(pointer) * (high - low));
        let crossing = Stroke::new(1.0, ui.visuals().weak_text_color());
        painter.vline(pointer.x, area.y_range(), crossing);
        painter.hline(area.x_range(), pointer.y, crossing);
        drawn.on_hover_ui_at_pointer(|ui| {
            for (line, points) in chart.lines.iter().zip(&lines).filter(|(line, _)| !line.pen.hidden) {
                let nearest = line.trace.nearest(recorded, points, at);
                if let Some((_, value)) = nearest.filter(|(time, _)| (time - at).abs() <= 1.0) {
                    ui.label(format!("{} {}{}", line.trace.name(), written(value), line.trace.unit()));
                }
            }
            match paused {
                None => ui.weak(format!("{:.1} s ago", until - at)),
                Some(pause) => ui.weak(format!("{:.1} s before the pause", pause - at)),
            };
            ui.weak(format!("level with {}", written(level)));
        });
    }
}

/// Write on a chart, as near to a place as keeps all of what is written on the chart. A chart
/// that has no room for it, being lower or narrower than what is written, is drawn without it:
/// a pane can be made a few lines high, and the charts in it have what is left of that.
pub(super) fn put_within(ui: &mut Ui, area: Rect, written: std::sync::Arc<egui::Galley>, at: Pos2) {
    let within = area.shrink2(written.size() / 2.0 + egui::vec2(2.0, 1.0));
    if within.width() >= 0.0 && within.height() >= 0.0 {
        ui.put(Rect::from_center_size(at.clamp(within.min, within.max), written.size()), egui::Label::new(written));
    }
}

/// The grid under the lines of a chart: lines across it, each at so high on the screen, with
/// what is written at its right end, and stronger where its value is 0; and lines up it, each
/// at so far across, with what is written at its foot.
fn ruled(ui: &mut Ui, painter: &Painter, area: Rect, across: Vec<(f32, String, bool)>, up: Vec<(f32, String)>) {
    let (faint, font) = (ui.visuals().weak_text_color(), egui::TextStyle::Small.resolve(ui.style()));
    let write = |ui: &mut Ui, text: String, at: Pos2| {
        put_within(ui, area, painter.layout_no_wrap(text, font.clone(), faint), at);
    };
    for (x, text) in up {
        painter.vline(x, area.y_range(), Stroke::new(1.0, faint.gamma_multiply(0.25)));
        write(ui, text, egui::pos2(x, area.bottom()));
    }
    for (y, text, strong) in across {
        painter.hline(area.x_range(), y, Stroke::new(1.0, faint.gamma_multiply(if strong { 0.7 } else { 0.25 })));
        write(ui, text, egui::pos2(area.right(), y));
    }
}

/// From which value to which a chart reaches by itself, given what it reached `before` and the
/// lowest and highest value it has `found` in view. With nothing before, it reaches from one
/// round number to another that take in what was found. After that it stays as it was while
/// what is found is inside it, and widens for a value that is not, on that side alone and to
/// a round number: it never narrows.
pub fn steadied(before: Option<(f64, f64)>, (low, high): (f64, f64)) -> (f64, f64) {
    // A line that is flat has room over it, as it has where the charts snap.
    let high = if low < high { high } else { low + 1.0 };
    let (kept_low, kept_high) = before.unwrap_or((f64::INFINITY, f64::NEG_INFINITY));
    if kept_low <= low && high <= kept_high {
        return (kept_low, kept_high);
    }
    // Round for as far as it will reach: across what it reached before and what was found.
    let step = round_step((high.max(kept_high) - low.min(kept_low)) / 4.0);
    let down = if low < kept_low { (low / step).floor() * step } else { kept_low };
    let up = if high > kept_high { (high / step).ceil() * step } else { kept_high };
    (down, up)
}

/// A reach of values after the pointer looked around in it. It was `lifted` by that part of
/// its height, up for what was lower; and zoomed by `zoom`, in for more than one, about the
/// value that is `about` that part of the way from its smallest to its largest, which stays
/// where it is. It reaches across no less than can be told apart.
pub fn reached((low, high): (f64, f64), lifted: f64, zoom: f64, about: f64) -> (f64, f64) {
    let least = NEAREST * low.abs().max(high.abs()).max(high - low);
    let span = ((high - low) / zoom).clamp(least, f64::MAX / 4.0);
    let low = low + about * (high - low) - (about + lifted) * span;
    (low, low + span)
}

/// A window of time on a chart that is held still, after the pointer looked around in it. It
/// was `moved` by that part of its width, to the right for what was earlier; and zoomed by
/// `zoom`, in for more than one, about the moment that is `about` that part of the way across
/// it, which stays where it is. It shows nothing from before or after what is `kept`, nor
/// less than a twentieth of a second: of less than that kept, it shows that least from the
/// oldest on.
pub fn looked(
    (since, until): (f64, f64),
    moved: f64,
    zoom: f64,
    about: f64,
    (oldest, newest): (f64, f64),
) -> (f64, f64) {
    let most = (newest - oldest).max(SHORTEST);
    let width = ((until - since) / zoom).clamp(SHORTEST, most);
    let since = since + about * (until - since) - (about + moved) * width;
    let since = since.clamp(oldest, (newest - width).max(oldest));
    (since, since + width)
}

/// The smallest and the largest of some values: the bottom and top of a chart.
/// A flat line lies along the bottom, with room above it.
pub fn extent(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let (low, high) =
        values.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| (low.min(value), high.max(value)));
    // With no values at all, the smallest is still above the largest.
    (low <= high).then_some(if low < high { (low, high) } else { (low, low + 1.0) })
}

/// A line as it will be drawn, without the points that cannot be seen. An hour
/// at ten points a second is far more points than a chart has pixels across;
/// what shows of them in one pixel column is where the line enters and leaves
/// it and how high and low it goes there.
pub fn thinned(line: &[Pos2]) -> Vec<Pos2> {
    let mut kept = Vec::new();
    for column in line.chunk_by(|a, b| a.x.floor() == b.x.floor()) {
        let by_height = |a: &&Pos2, b: &&Pos2| a.y.total_cmp(&b.y);
        let (top, bottom) = (column.iter().min_by(by_height), column.iter().max_by(by_height));
        let mut few = [column[0], *top.unwrap_or(&column[0]), *bottom.unwrap_or(&column[0]), column[column.len() - 1]];
        // Back in the order they happened in, each of them once.
        few.sort_by(|a, b| a.x.total_cmp(&b.x));
        for point in few {
            if kept.last() != Some(&point) {
                kept.push(point);
            }
        }
    }
    kept
}

/// A number as a chart writes it: to three figures or so.
pub fn written(value: f64) -> String {
    match value.abs() {
        size if size >= 100.0 => format!("{value:.0}"),
        size if size >= 10.0 => format!("{value:.1}"),
        _ => format!("{value:.2}"),
    }
}
