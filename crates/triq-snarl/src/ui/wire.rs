use ahash::HashMap;
use egui::{Context, Id, Pos2, Rect, Shape, Stroke, Ui, cache::CacheTrait, pos2};

use crate::{InPinId, OutPinId};

const MAX_CURVE_SAMPLES: usize = 100;

/// Layer where wires are rendered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Default)]
pub enum WireLayer {
    /// Wires are rendered behind nodes.
    /// This is default.
    #[default]
    BehindNodes,

    /// Wires are rendered above nodes.
    AboveNodes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WireId {
    Connected {
        snarl_id: Id,
        out_pin: OutPinId,
        in_pin: InPinId,
    },
    NewInput {
        snarl_id: Id,
        in_pin: InPinId,
    },
    NewOutput {
        snarl_id: Id,
        out_pin: OutPinId,
    },
}

/// Controls style in which wire is rendered.
///
/// Variants are given in order of precedence when two pins require different styles.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Default)]
pub enum WireStyle {
    /// Straight line from one endpoint to another.
    Line,

    /// Draw wire as straight lines with 90 degree turns.
    /// Corners has radius of `corner_radius`.
    AxisAligned {
        /// Radius of corners in wire.
        corner_radius: f32,
    },

    /// Draw wire as 3rd degree Bezier curve.
    Bezier3,

    /// Draw wire as 5th degree Bezier curve.
    #[default]
    Bezier5,
}

pub const fn pick_wire_style(left: WireStyle, right: WireStyle) -> WireStyle {
    match (left, right) {
        (WireStyle::Line, _) | (_, WireStyle::Line) => WireStyle::Line,
        (
            WireStyle::AxisAligned { corner_radius: a },
            WireStyle::AxisAligned { corner_radius: b },
        ) => WireStyle::AxisAligned {
            corner_radius: f32::max(a, b),
        },
        (WireStyle::AxisAligned { corner_radius }, _)
        | (_, WireStyle::AxisAligned { corner_radius }) => WireStyle::AxisAligned { corner_radius },
        (WireStyle::Bezier3, _) | (_, WireStyle::Bezier3) => WireStyle::Bezier3,
        (WireStyle::Bezier5, WireStyle::Bezier5) => WireStyle::Bezier5,
    }
}

fn adjust_frame_size(
    mut frame_size: f32,
    upscale: bool,
    downscale: bool,
    from: Pos2,
    to: Pos2,
) -> f32 {
    let length = (from - to).length();
    if upscale {
        frame_size = frame_size.max(length / 6.0);
    }
    if downscale {
        frame_size = frame_size.min(length / 6.0);
    }
    frame_size
}

/// Returns 5th degree bezier curve control points for the wire
fn wire_bezier_5(frame_size: f32, from: Pos2, to: Pos2) -> [Pos2; 6] {
    let from_norm_x = frame_size;
    let from_2 = pos2(from.x + from_norm_x, from.y);
    let to_norm_x = -from_norm_x;
    let to_2 = pos2(to.x + to_norm_x, to.y);

    let between = (from_2 - to_2).length();

    if from_2.x <= to_2.x && between >= frame_size * 2.0 {
        let middle_1 = from_2 + (to_2 - from_2).normalized() * frame_size;
        let middle_2 = to_2 + (from_2 - to_2).normalized() * frame_size;

        [from, from_2, middle_1, middle_2, to_2, to]
    } else if from_2.x <= to_2.x {
        let t = (between - (to_2.y - from_2.y).abs())
            / frame_size.mul_add(2.0, -(to_2.y - from_2.y).abs());

        let mut middle_1 = from_2 + (to_2 - from_2).normalized() * frame_size;
        let mut middle_2 = to_2 + (from_2 - to_2).normalized() * frame_size;

        if from_2.y >= to_2.y + frame_size {
            let u = (from_2.y - to_2.y - frame_size) / frame_size;

            let t0_middle_1 = pos2(
                (1.0 - u).mul_add(frame_size, from_2.x),
                frame_size.mul_add(-u, from_2.y),
            );
            let t0_middle_2 = pos2(to_2.x, to_2.y + frame_size);

            middle_1 = t0_middle_1.lerp(middle_1, t);
            middle_2 = t0_middle_2.lerp(middle_2, t);
        } else if from_2.y >= to_2.y {
            let u = (from_2.y - to_2.y) / frame_size;

            let t0_middle_1 = pos2(
                u.mul_add(frame_size, from_2.x),
                frame_size.mul_add(1.0 - u, from_2.y),
            );
            let t0_middle_2 = pos2(to_2.x, to_2.y + frame_size);

            middle_1 = t0_middle_1.lerp(middle_1, t);
            middle_2 = t0_middle_2.lerp(middle_2, t);
        } else if to_2.y >= from_2.y + frame_size {
            let u = (to_2.y - from_2.y - frame_size) / frame_size;

            let t0_middle_1 = pos2(from_2.x, from_2.y + frame_size);
            let t0_middle_2 = pos2(
                (1.0 - u).mul_add(-frame_size, to_2.x),
                frame_size.mul_add(-u, to_2.y),
            );

            middle_1 = t0_middle_1.lerp(middle_1, t);
            middle_2 = t0_middle_2.lerp(middle_2, t);
        } else if to_2.y >= from_2.y {
            let u = (to_2.y - from_2.y) / frame_size;

            let t0_middle_1 = pos2(from_2.x, from_2.y + frame_size);
            let t0_middle_2 = pos2(
                u.mul_add(-frame_size, to_2.x),
                frame_size.mul_add(1.0 - u, to_2.y),
            );

            middle_1 = t0_middle_1.lerp(middle_1, t);
            middle_2 = t0_middle_2.lerp(middle_2, t);
        } else {
            unreachable!();
        }

        [from, from_2, middle_1, middle_2, to_2, to]
    } else if from_2.y >= frame_size.mul_add(2.0, to_2.y) {
        let middle_1 = pos2(from_2.x, from_2.y - frame_size);
        let middle_2 = pos2(to_2.x, to_2.y + frame_size);

        [from, from_2, middle_1, middle_2, to_2, to]
    } else if from_2.y >= to_2.y + frame_size {
        let t = (from_2.y - to_2.y - frame_size) / frame_size;

        let middle_1 = pos2(
            (1.0 - t).mul_add(frame_size, from_2.x),
            frame_size.mul_add(-t, from_2.y),
        );
        let middle_2 = pos2(to_2.x, to_2.y + frame_size);

        [from, from_2, middle_1, middle_2, to_2, to]
    } else if from_2.y >= to_2.y {
        let t = (from_2.y - to_2.y) / frame_size;

        let middle_1 = pos2(
            t.mul_add(frame_size, from_2.x),
            frame_size.mul_add(1.0 - t, from_2.y),
        );
        let middle_2 = pos2(to_2.x, to_2.y + frame_size);

        [from, from_2, middle_1, middle_2, to_2, to]
    } else if to_2.y >= frame_size.mul_add(2.0, from_2.y) {
        let middle_1 = pos2(from_2.x, from_2.y + frame_size);
        let middle_2 = pos2(to_2.x, to_2.y - frame_size);

        [from, from_2, middle_1, middle_2, to_2, to]
    } else if to_2.y >= from_2.y + frame_size {
        let t = (to_2.y - from_2.y - frame_size) / frame_size;

        let middle_1 = pos2(from_2.x, from_2.y + frame_size);
        let middle_2 = pos2(
            (1.0 - t).mul_add(-frame_size, to_2.x),
            frame_size.mul_add(-t, to_2.y),
        );

        [from, from_2, middle_1, middle_2, to_2, to]
    } else if to_2.y >= from_2.y {
        let t = (to_2.y - from_2.y) / frame_size;

        let middle_1 = pos2(from_2.x, from_2.y + frame_size);
        let middle_2 = pos2(
            t.mul_add(-frame_size, to_2.x),
            frame_size.mul_add(1.0 - t, to_2.y),
        );

        [from, from_2, middle_1, middle_2, to_2, to]
    } else {
        unreachable!();
    }
}

/// Returns 3rd degree bezier curve control points for the wire
fn wire_bezier_3(frame_size: f32, from: Pos2, to: Pos2) -> [Pos2; 4] {
    let [a, b, _, _, c, d] = wire_bezier_5(frame_size, from, to);
    [a, b, c, d]
}

#[allow(clippy::too_many_arguments)]
pub fn draw_wire(
    ui: &Ui,
    wire: WireId,
    shapes: &mut Vec<Shape>,
    frame_size: f32,
    upscale: bool,
    downscale: bool,
    from: Pos2,
    to: Pos2,
    mut stroke: Stroke,
    threshold: f32,
    style: WireStyle,
    around: Option<Around>,
) {
    if !ui.is_visible() {
        return;
    }

    if stroke.width < 1.0 {
        stroke.color = stroke.color.gamma_multiply(stroke.width);
        stroke.width = 1.0;
    }

    let frame_size = adjust_frame_size(frame_size, upscale, downscale, from, to);

    let args = WireArgs {
        frame_size,
        from,
        to,
        radius: 0.0,
        around,
    };

    // triq: a wire that goes back is taken round its nodes, whatever wires are drawn as.
    if around.is_some() {
        return draw_axis_aligned(ui, wire, args, stroke, threshold, shapes);
    }

    match style {
        WireStyle::Line => {
            let bb = Rect::from_two_pos(from, to);
            if ui.is_rect_visible(bb) {
                shapes.push(Shape::line_segment([from, to], stroke));
            }
        }
        WireStyle::Bezier3 => {
            draw_bezier_3(ui, wire, args, stroke, threshold, shapes);
        }

        WireStyle::Bezier5 => {
            draw_bezier_5(ui, wire, args, stroke, threshold, shapes);
        }

        WireStyle::AxisAligned { corner_radius } => {
            let args = WireArgs {
                radius: corner_radius,
                ..args
            };
            draw_axis_aligned(ui, wire, args, stroke, threshold, shapes);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn hit_wire(
    ctx: &Context,
    wire: WireId,
    frame_size: f32,
    upscale: bool,
    downscale: bool,
    from: Pos2,
    to: Pos2,
    pos: Pos2,
    hit_threshold: f32,
    style: WireStyle,
    around: Option<Around>,
) -> bool {
    let frame_size = adjust_frame_size(frame_size, upscale, downscale, from, to);

    let args = WireArgs {
        frame_size,
        from,
        to,
        radius: 0.0,
        around,
    };

    if around.is_some() {
        return hit_wire_axis_aligned(ctx, wire, args, pos, hit_threshold);
    }

    match style {
        WireStyle::Line => {
            let aabb = Rect::from_two_pos(from, to);
            let aabb_e = aabb.expand(hit_threshold);
            if !aabb_e.contains(pos) {
                return false;
            }

            let a = to - from;
            let b = pos - from;

            let dot = b.dot(a);
            let dist2 = b.length_sq() - dot * dot / a.length_sq();

            dist2 < hit_threshold * hit_threshold
        }
        WireStyle::Bezier3 => hit_wire_bezier_3(ctx, wire, args, pos, hit_threshold),
        WireStyle::Bezier5 => hit_wire_bezier_5(ctx, wire, args, pos, hit_threshold),
        WireStyle::AxisAligned { corner_radius } => {
            let args = WireArgs {
                radius: corner_radius,
                ..args
            };
            hit_wire_axis_aligned(ctx, wire, args, pos, hit_threshold)
        }
    }
}

#[inline]
fn bezier_arc_length_upper_bound(points: &[Pos2]) -> f32 {
    let mut size = 0.0;
    for i in 1..points.len() {
        size += (points[i] - points[i - 1]).length();
    }
    size
}

fn bezier_hit_samples_number(points: &[Pos2], threshold: f32) -> usize {
    let arc_length = bezier_arc_length_upper_bound(points);

    #[allow(clippy::cast_sign_loss)]
    #[allow(clippy::cast_possible_truncation)]
    ((arc_length / threshold).ceil().max(0.0) as usize)
}

fn bezier_derivative_3(points: &[Pos2; 4]) -> [Pos2; 3] {
    let [p0, p1, p2, p3] = *points;

    let factor = 3.0;

    [
        (factor * (p1 - p0)).to_pos2(),
        (factor * (p2 - p1)).to_pos2(),
        (factor * (p3 - p2)).to_pos2(),
    ]
}

fn bezier_derivative_5(points: &[Pos2; 6]) -> [Pos2; 5] {
    let [p0, p1, p2, p3, p4, p5] = *points;

    let factor = 5.0;

    [
        (factor * (p1 - p0)).to_pos2(),
        (factor * (p2 - p1)).to_pos2(),
        (factor * (p3 - p2)).to_pos2(),
        (factor * (p4 - p3)).to_pos2(),
        (factor * (p5 - p4)).to_pos2(),
    ]
}

fn bezier_draw_samples_number_3(points: &[Pos2; 4], threshold: f32) -> usize {
    #![allow(clippy::similar_names)]
    #![allow(clippy::cast_precision_loss)]

    let d = bezier_derivative_3(points);

    lower_bound(2, MAX_CURVE_SAMPLES, |n| {
        let mut prev = points[0];
        for i in 1..n {
            let t = i as f32 / (n - 1) as f32;
            let next = sample_bezier(points, t);

            let m = t - 0.5 / (n - 1) as f32;

            // Compare absolute error of mid point
            let mid_line = ((prev.to_vec2() + next.to_vec2()) * 0.5).to_pos2();
            let mid_curve = sample_bezier(points, m);

            let error_sq = (mid_curve - mid_line).length_sq();
            if error_sq > threshold * threshold {
                return false;
            }

            // Compare angular error of mid point
            let mid_line_dx = next.x - prev.x;
            let mid_line_dy = next.y - prev.y;

            let line_w = f32::hypot(mid_line_dx, mid_line_dy);

            let d_curve = sample_bezier(&d, m);
            let mid_curve_dx = d_curve.x;
            let mid_curve_dy = d_curve.y;

            let curve_w = f32::hypot(mid_curve_dx, mid_curve_dy);

            let error = f32::max(
                (mid_curve_dx / curve_w).mul_add(line_w, -mid_line_dx).abs(),
                (mid_curve_dy / curve_w).mul_add(line_w, -mid_line_dy).abs(),
            );
            if error > threshold * 2.0 {
                return false;
            }

            prev = next;
        }

        true
    })
}

fn bezier_draw_samples_number_5(points: &[Pos2; 6], threshold: f32) -> usize {
    #![allow(clippy::similar_names)]
    #![allow(clippy::cast_precision_loss)]

    let d = bezier_derivative_5(points);

    lower_bound(2, MAX_CURVE_SAMPLES, |n| {
        let mut prev = points[0];
        for i in 1..n {
            let t = i as f32 / (n - 1) as f32;
            let next = sample_bezier(points, t);

            let m = t - 0.5 / (n - 1) as f32;

            // Compare absolute error of mid point
            let mid_line = ((prev.to_vec2() + next.to_vec2()) * 0.5).to_pos2();
            let mid_curve = sample_bezier(points, m);

            let error_sq = (mid_curve - mid_line).length_sq();
            if error_sq > threshold * threshold {
                return false;
            }

            // Compare angular error of mid point
            let mid_line_dx = next.x - prev.x;
            let mid_line_dy = next.y - prev.y;

            let line_w = f32::hypot(mid_line_dx, mid_line_dy);

            let d_curve = sample_bezier(&d, m);
            let mid_curve_dx = d_curve.x;
            let mid_curve_dy = d_curve.y;

            let curve_w = f32::hypot(mid_curve_dx, mid_curve_dy);

            let error = f32::max(
                (mid_curve_dx / curve_w).mul_add(line_w, -mid_line_dx).abs(),
                (mid_curve_dy / curve_w).mul_add(line_w, -mid_line_dy).abs(),
            );
            if error > threshold * 2.0 {
                return false;
            }

            prev = next;
        }

        true
    })
}

#[derive(Clone, Copy, PartialEq)]
struct WireArgs {
    frame_size: f32,
    from: Pos2,
    to: Pos2,
    radius: f32,
    /// triq: the way it is taken round the nodes it is between, if it goes back.
    around: Option<Around>,
}

impl Default for WireArgs {
    fn default() -> Self {
        WireArgs {
            frame_size: 0.0,
            from: Pos2::ZERO,
            to: Pos2::ZERO,
            radius: 0.0,
            around: None,
        }
    }
}

struct WireCache3 {
    generation: u32,
    args: WireArgs,
    aabb: Rect,
    points: [Pos2; 4],
    threshold: f32,
    line: Vec<Pos2>,
}

impl Default for WireCache3 {
    fn default() -> Self {
        WireCache3 {
            generation: 0,
            args: WireArgs::default(),
            aabb: Rect::NOTHING,
            points: [Pos2::ZERO; 4],
            threshold: 0.0,
            line: Vec::new(),
        }
    }
}

impl WireCache3 {
    fn line(&mut self, threshold: f32) -> Vec<Pos2> {
        #[allow(clippy::float_cmp)]
        if !self.line.is_empty() && self.threshold == threshold {
            return self.line.clone();
        }

        let samples = bezier_draw_samples_number_3(&self.points, threshold);

        let line = (0..samples)
            .map(|i| {
                #[allow(clippy::cast_precision_loss)]
                let t = i as f32 / (samples - 1) as f32;
                sample_bezier(&self.points, t)
            })
            .collect::<Vec<Pos2>>();

        self.threshold = threshold;
        self.line.clone_from(&line);

        line
    }
}

struct WireCache5 {
    generation: u32,
    args: WireArgs,
    aabb: Rect,
    points: [Pos2; 6],
    threshold: f32,
    line: Vec<Pos2>,
}

impl Default for WireCache5 {
    fn default() -> Self {
        Self {
            generation: 0,
            args: WireArgs::default(),
            aabb: Rect::NOTHING,
            points: [Pos2::ZERO; 6],
            threshold: 0.0,
            line: Vec::new(),
        }
    }
}

impl WireCache5 {
    fn line(&mut self, threshold: f32) -> Vec<Pos2> {
        #[allow(clippy::float_cmp)]
        if !self.line.is_empty() && self.threshold == threshold {
            return self.line.clone();
        }

        let samples = bezier_draw_samples_number_5(&self.points, threshold);

        let line = (0..samples)
            .map(|i| {
                #[allow(clippy::cast_precision_loss)]
                let t = i as f32 / (samples - 1) as f32;
                sample_bezier(&self.points, t)
            })
            .collect::<Vec<Pos2>>();

        self.threshold = threshold;
        self.line.clone_from(&line);

        line
    }
}

#[derive(Default)]
struct WireCacheAA {
    generation: u32,
    args: WireArgs,
    aawire: AxisAlignedWire,
    threshold: f32,
    line: Vec<Pos2>,
}

impl WireCacheAA {
    fn line(&mut self, threshold: f32) -> Vec<Pos2> {
        #[allow(clippy::float_cmp)]
        if !self.line.is_empty() && self.threshold == threshold {
            return self.line.clone();
        }

        let mut line = Vec::new();

        for i in 0..self.aawire.turns {
            // shapes.push(Shape::line_segment(
            //     [wire.segments[i].0, wire.segments[i].1],
            //     stroke,
            // ));

            // Draw segment first
            line.push(self.aawire.segments[i].0);
            line.push(self.aawire.segments[i].1);

            if self.aawire.turn_radii[i] > 0.0 {
                let turn = self.aawire.turn_centers[i];
                let samples = turn_samples_number(self.aawire.turn_radii[i], self.threshold);

                let start = self.aawire.segments[i].1;
                let end = self.aawire.segments[i + 1].0;

                let sin_x = end.x - turn.x;
                let cos_x = start.x - turn.x;

                let sin_y = end.y - turn.y;
                let cos_y = start.y - turn.y;

                for j in 1..samples {
                    #[allow(clippy::cast_precision_loss)]
                    let a = std::f32::consts::FRAC_PI_2 * (j as f32 / samples as f32);

                    let (sin_a, cos_a) = a.sin_cos();

                    let point: Pos2 = pos2(
                        cos_x.mul_add(cos_a, sin_x.mul_add(sin_a, turn.x)),
                        cos_y.mul_add(cos_a, sin_y.mul_add(sin_a, turn.y)),
                    );
                    line.push(point);
                }
            }
        }

        line.push(self.aawire.segments[self.aawire.turns].0);
        line.push(self.aawire.segments[self.aawire.turns].1);

        self.threshold = threshold;
        self.line.clone_from(&line);

        line
    }
}

#[derive(Default)]
struct WiresCache {
    generation: u32,
    bezier_3: HashMap<WireId, WireCache3>,
    bezier_5: HashMap<WireId, WireCache5>,
    axis_aligned: HashMap<WireId, WireCacheAA>,
}

impl CacheTrait for WiresCache {
    fn update(&mut self) {
        self.bezier_3
            .retain(|_, cache| cache.generation == self.generation);
        self.bezier_5
            .retain(|_, cache| cache.generation == self.generation);
        self.axis_aligned
            .retain(|_, cache| cache.generation == self.generation);

        self.generation = self.generation.wrapping_add(1);
    }

    fn len(&self) -> usize {
        self.bezier_3.len() + self.bezier_5.len() + self.axis_aligned.len()
    }
}

impl WiresCache {
    pub fn get_3(&mut self, wire: WireId, args: WireArgs) -> &mut WireCache3 {
        let cached = self.bezier_3.entry(wire).or_default();

        cached.generation = self.generation;

        if cached.args == args {
            return cached;
        }

        let points = wire_bezier_3(args.frame_size, args.from, args.to);
        let aabb = Rect::from_points(&points);

        cached.args = args;
        cached.points = points;
        cached.aabb = aabb;
        cached.line.clear();

        cached
    }

    pub fn get_5(&mut self, wire: WireId, args: WireArgs) -> &mut WireCache5 {
        let cached = self.bezier_5.entry(wire).or_default();

        cached.generation = self.generation;

        if cached.args == args {
            return cached;
        }

        let points = wire_bezier_5(args.frame_size, args.from, args.to);
        let aabb = Rect::from_points(&points);

        cached.args = args;
        cached.points = points;
        cached.aabb = aabb;
        cached.line.clear();

        cached
    }

    #[allow(clippy::too_many_arguments)]
    pub fn get_aa(&mut self, wire: WireId, args: WireArgs) -> &mut WireCacheAA {
        let cached = self.axis_aligned.entry(wire).or_default();

        cached.generation = self.generation;

        if cached.args == args {
            return cached;
        }

        let aawire = match args.around {
            Some(way) => wire_around(args.from, args.to, way),
            None => wire_axis_aligned(args.radius, args.frame_size, args.from, args.to),
        };

        cached.args = args;
        cached.aawire = aawire;
        cached.line.clear();

        cached
    }
}

#[inline(never)]
fn draw_bezier_3(
    ui: &Ui,
    wire: WireId,
    args: WireArgs,
    stroke: Stroke,
    threshold: f32,
    shapes: &mut Vec<Shape>,
) {
    debug_assert!(ui.is_visible(), "Must be checked earlier");

    let clip_rect = ui.clip_rect();

    ui.memory_mut(|m| {
        let cached = m.caches.cache::<WiresCache>().get_3(wire, args);

        if cached.aabb.intersects(clip_rect) {
            shapes.push(Shape::line(cached.line(threshold), stroke));
        }
    });

    // {
    //     let samples = bezier_draw_samples_number_3(points, threshold);
    //     shapes.push(Shape::line(
    //         points.to_vec(),
    //         Stroke::new(1.0, Color32::PLACEHOLDER),
    //     ));

    //     let samples = 100;
    //     shapes.push(Shape::line(
    //         (0..samples)
    //             .map(|i| {
    //                 #[allow(clippy::cast_precision_loss)]
    //                 let t = i as f32 / (samples - 1) as f32;
    //                 sample_bezier(points, t)
    //             })
    //             .collect(),
    //         Stroke::new(1.0, Color32::PLACEHOLDER),
    //     ));
    // }
}

fn draw_bezier_5(
    ui: &Ui,
    wire: WireId,
    args: WireArgs,
    stroke: Stroke,
    threshold: f32,
    shapes: &mut Vec<Shape>,
) {
    debug_assert!(ui.is_visible(), "Must be checked earlier");

    let clip_rect = ui.clip_rect();

    ui.memory_mut(|m| {
        let cached = m.caches.cache::<WiresCache>().get_5(wire, args);

        if cached.aabb.intersects(clip_rect) {
            shapes.push(Shape::line(cached.line(threshold), stroke));
        }
    });

    // {
    //     let samples = bezier_draw_samples_number_5(points, threshold);
    //     shapes.push(Shape::line(
    //         points.to_vec(),
    //         Stroke::new(1.0, Color32::PLACEHOLDER),
    //     ));

    //     let samples = 100;
    //     shapes.push(Shape::line(
    //         (0..samples)
    //             .map(|i| {
    //                 #[allow(clippy::cast_precision_loss)]
    //                 let t = i as f32 / (samples - 1) as f32;
    //                 sample_bezier(points, t)
    //             })
    //             .collect(),
    //         Stroke::new(1.0, Color32::PLACEHOLDER),
    //     ));
    // }
}

// #[allow(clippy::let_and_return)]
fn sample_bezier(points: &[Pos2], t: f32) -> Pos2 {
    match *points {
        [] => unimplemented!(),
        [p0] => p0,
        [p0, p1] => p0.lerp(p1, t),
        [p0, p1, p2] => {
            let p0_0 = p0;
            let p1_0 = p1;
            let p2_0 = p2;

            let p0_1 = p0_0.lerp(p1_0, t);
            let p1_1 = p1_0.lerp(p2_0, t);

            p0_1.lerp(p1_1, t)
        }
        [p0, p1, p2, p3] => {
            let p0_0 = p0;
            let p1_0 = p1;
            let p2_0 = p2;
            let p3_0 = p3;

            let p0_1 = p0_0.lerp(p1_0, t);
            let p1_1 = p1_0.lerp(p2_0, t);
            let p2_1 = p2_0.lerp(p3_0, t);

            sample_bezier(&[p0_1, p1_1, p2_1], t)
        }
        [p0, p1, p2, p3, p4] => {
            let p0_0 = p0;
            let p1_0 = p1;
            let p2_0 = p2;
            let p3_0 = p3;
            let p4_0 = p4;

            let p0_1 = p0_0.lerp(p1_0, t);
            let p1_1 = p1_0.lerp(p2_0, t);
            let p2_1 = p2_0.lerp(p3_0, t);
            let p3_1 = p3_0.lerp(p4_0, t);

            sample_bezier(&[p0_1, p1_1, p2_1, p3_1], t)
        }
        [p0, p1, p2, p3, p4, p5] => {
            let p0_0 = p0;
            let p1_0 = p1;
            let p2_0 = p2;
            let p3_0 = p3;
            let p4_0 = p4;
            let p5_0 = p5;

            let p0_1 = p0_0.lerp(p1_0, t);
            let p1_1 = p1_0.lerp(p2_0, t);
            let p2_1 = p2_0.lerp(p3_0, t);
            let p3_1 = p3_0.lerp(p4_0, t);
            let p4_1 = p4_0.lerp(p5_0, t);

            sample_bezier(&[p0_1, p1_1, p2_1, p3_1, p4_1], t)
        }
        _ => unimplemented!(),
    }
}

fn split_bezier_3(points: &[Pos2; 4], t: f32) -> [[Pos2; 4]; 2] {
    let [p0, p1, p2, p3] = *points;

    let p0_0 = p0;
    let p1_0 = p1;
    let p2_0 = p2;
    let p3_0 = p3;

    let p0_1 = p0_0.lerp(p1_0, t);
    let p1_1 = p1_0.lerp(p2_0, t);
    let p2_1 = p2_0.lerp(p3_0, t);

    let p0_2 = p0_1.lerp(p1_1, t);
    let p1_2 = p1_1.lerp(p2_1, t);

    let p0_3 = p0_2.lerp(p1_2, t);

    [[p0_0, p0_1, p0_2, p0_3], [p0_3, p1_2, p2_1, p3_0]]
}

fn hit_wire_bezier_3(
    ctx: &Context,
    wire: WireId,
    args: WireArgs,
    pos: Pos2,
    hit_threshold: f32,
) -> bool {
    let (aabb, points) = ctx.memory_mut(|m| {
        let cache = m.caches.cache::<WiresCache>().get_3(wire, args);

        (cache.aabb, cache.points)
    });

    let aabb_e = aabb.expand(hit_threshold);
    if !aabb_e.contains(pos) {
        return false;
    }

    hit_bezier_3(&points, pos, hit_threshold)
}

fn hit_bezier_3(points: &[Pos2; 4], pos: Pos2, hit_threshold: f32) -> bool {
    let samples = bezier_hit_samples_number(points, hit_threshold);
    if samples > 8 {
        let [points1, points2] = split_bezier_3(points, 0.5);

        let aabb_e = Rect::from_points(&points1).expand(hit_threshold);
        if aabb_e.contains(pos) && hit_bezier_3(&points1, pos, hit_threshold) {
            return true;
        }
        let aabb_e = Rect::from_points(&points2).expand(hit_threshold);
        if aabb_e.contains(pos) && hit_bezier_3(&points2, pos, hit_threshold) {
            return true;
        }
        return false;
    }

    let threshold_sq = hit_threshold * hit_threshold;

    for i in 0..samples {
        #[allow(clippy::cast_precision_loss)]
        let t = i as f32 / (samples - 1) as f32;
        let p = sample_bezier(points, t);
        if p.distance_sq(pos) <= threshold_sq {
            return true;
        }
    }

    false
}

fn split_bezier_5(points: &[Pos2; 6], t: f32) -> [[Pos2; 6]; 2] {
    let [p0, p1, p2, p3, p4, p5] = *points;

    let p0_0 = p0;
    let p1_0 = p1;
    let p2_0 = p2;
    let p3_0 = p3;
    let p4_0 = p4;
    let p5_0 = p5;

    let p0_1 = p0_0.lerp(p1_0, t);
    let p1_1 = p1_0.lerp(p2_0, t);
    let p2_1 = p2_0.lerp(p3_0, t);
    let p3_1 = p3_0.lerp(p4_0, t);
    let p4_1 = p4_0.lerp(p5_0, t);

    let p0_2 = p0_1.lerp(p1_1, t);
    let p1_2 = p1_1.lerp(p2_1, t);
    let p2_2 = p2_1.lerp(p3_1, t);
    let p3_2 = p3_1.lerp(p4_1, t);

    let p0_3 = p0_2.lerp(p1_2, t);
    let p1_3 = p1_2.lerp(p2_2, t);
    let p2_3 = p2_2.lerp(p3_2, t);

    let p0_4 = p0_3.lerp(p1_3, t);
    let p1_4 = p1_3.lerp(p2_3, t);

    let p0_5 = p0_4.lerp(p1_4, t);

    [
        [p0_0, p0_1, p0_2, p0_3, p0_4, p0_5],
        [p0_5, p1_4, p2_3, p3_2, p4_1, p5_0],
    ]
}

fn hit_wire_bezier_5(
    ctx: &Context,
    wire: WireId,
    args: WireArgs,
    pos: Pos2,
    hit_threshold: f32,
) -> bool {
    let (aabb, points) = ctx.memory_mut(|m| {
        let cache = m.caches.cache::<WiresCache>().get_5(wire, args);

        (cache.aabb, cache.points)
    });

    let aabb_e = aabb.expand(hit_threshold);
    if !aabb_e.contains(pos) {
        return false;
    }

    hit_bezier_5(&points, pos, hit_threshold)
}

fn hit_bezier_5(points: &[Pos2; 6], pos: Pos2, hit_threshold: f32) -> bool {
    let samples = bezier_hit_samples_number(points, hit_threshold);
    if samples > 16 {
        let [points1, points2] = split_bezier_5(points, 0.5);
        let aabb_e = Rect::from_points(&points1).expand(hit_threshold);
        if aabb_e.contains(pos) && hit_bezier_5(&points1, pos, hit_threshold) {
            return true;
        }
        let aabb_e = Rect::from_points(&points2).expand(hit_threshold);
        if aabb_e.contains(pos) && hit_bezier_5(&points2, pos, hit_threshold) {
            return true;
        }
        return false;
    }

    let threshold_sq = hit_threshold * hit_threshold;

    for i in 0..samples {
        #[allow(clippy::cast_precision_loss)]
        let t = i as f32 / (samples - 1) as f32;
        let p = sample_bezier(points, t);

        if p.distance_sq(pos) <= threshold_sq {
            return true;
        }
    }

    false
}

#[derive(Clone, Copy, PartialEq)]
struct AxisAlignedWire {
    aabb: Rect,
    turns: usize,
    segments: [(Pos2, Pos2); 5],
    turn_centers: [Pos2; 4],
    turn_radii: [f32; 4],
}

impl Default for AxisAlignedWire {
    #[inline]
    fn default() -> Self {
        Self {
            aabb: Rect::NOTHING,
            turns: 0,
            segments: [(Pos2::ZERO, Pos2::ZERO); 5],
            turn_centers: [Pos2::ZERO; 4],
            turn_radii: [0.0; 4],
        }
    }
}

#[allow(clippy::too_many_lines)]
fn wire_axis_aligned(corner_radius: f32, frame_size: f32, from: Pos2, to: Pos2) -> AxisAlignedWire {
    let corner_radius = corner_radius.max(0.0);

    let half_height = f32::abs(from.y - to.y) / 2.0;
    let max_radius = (half_height / 2.0).min(corner_radius);

    let frame_size = frame_size.max(max_radius * 2.0);

    let zero_segment = (Pos2::ZERO, Pos2::ZERO);

    if from.x + frame_size <= to.x - frame_size {
        if f32::abs(from.y - to.y) < 1.0 {
            // Single segment case.
            AxisAlignedWire {
                aabb: Rect::from_two_pos(from, to),
                segments: [
                    (from, to),
                    zero_segment,
                    zero_segment,
                    zero_segment,
                    zero_segment,
                ],
                turns: 0,
                turn_centers: [Pos2::ZERO; 4],
                turn_radii: [f32::NAN; 4],
            }
        } else {
            // Two turns case.
            let mid_x = f32::midpoint(from.x, to.x);
            let half_width = (to.x - from.x) / 2.0;

            let turn_radius = max_radius.min(half_width);

            let turn_vert_len = if from.y < to.y {
                turn_radius
            } else {
                -turn_radius
            };

            let segments = [
                (from, pos2(mid_x - turn_radius, from.y)),
                (
                    pos2(mid_x, from.y + turn_vert_len),
                    pos2(mid_x, to.y - turn_vert_len),
                ),
                (pos2(mid_x + turn_radius, to.y), to),
                zero_segment,
                zero_segment,
            ];

            let turn_centers = [
                pos2(mid_x - turn_radius, from.y + turn_vert_len),
                pos2(mid_x + turn_radius, to.y - turn_vert_len),
                Pos2::ZERO,
                Pos2::ZERO,
            ];

            let turn_radii = [turn_radius, turn_radius, f32::NAN, f32::NAN];

            AxisAlignedWire {
                aabb: Rect::from_two_pos(from, to),
                turns: 2,
                segments,
                turn_centers,
                turn_radii,
            }
        }
    } else {
        // Four turns case.
        let mid = f32::midpoint(from.y, to.y);

        let right = from.x + frame_size;
        let left = to.x - frame_size;

        let half_width = f32::abs(right - left) / 2.0;

        let ends_turn_radius = max_radius;
        let middle_turn_radius = max_radius.min(half_width);

        let ends_turn_vert_len = if from.y < to.y {
            ends_turn_radius
        } else {
            -ends_turn_radius
        };

        let middle_turn_vert_len = if from.y < to.y {
            middle_turn_radius
        } else {
            -middle_turn_radius
        };

        let segments = [
            (from, pos2(right - ends_turn_radius, from.y)),
            (
                pos2(right, from.y + ends_turn_vert_len),
                pos2(right, mid - middle_turn_vert_len),
            ),
            (
                pos2(right - middle_turn_radius, mid),
                pos2(left + middle_turn_radius, mid),
            ),
            (
                pos2(left, mid + middle_turn_vert_len),
                pos2(left, to.y - ends_turn_vert_len),
            ),
            (pos2(left + ends_turn_radius, to.y), to),
        ];

        let turn_centers = [
            pos2(right - ends_turn_radius, from.y + ends_turn_vert_len),
            pos2(right - middle_turn_radius, mid - middle_turn_vert_len),
            pos2(left + middle_turn_radius, mid + middle_turn_vert_len),
            pos2(left + ends_turn_radius, to.y - ends_turn_vert_len),
        ];

        let turn_radii = [
            ends_turn_radius,
            middle_turn_radius,
            middle_turn_radius,
            ends_turn_radius,
        ];

        AxisAlignedWire {
            aabb: Rect::from_min_max(
                pos2(f32::min(left, from.x), f32::min(from.y, to.y)),
                pos2(f32::max(right, to.x), f32::max(from.y, to.y)),
            ),
            turns: 4,
            segments,
            turn_centers,
            turn_radii,
        }
    }
}

/// triq: the way a wire is taken that goes back, from an output to an input that is not to
/// the right of it. Drawn as any other, such a wire turns back right behind its output and
/// passes behind the node it leaves and the node it comes to, so that neither end of it is
/// seen. Taken round, it goes out to the right of the one, across between the two or past
/// them both, and into the other from its left: every part of it clear of the two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Around {
    /// How far right it goes before it turns: right of the node it leaves.
    pub right: f32,
    /// How far left it goes before it turns in: left of the node it comes to.
    pub left: f32,
    /// How high its stretch across is.
    pub lane: f32,
    /// How round its corners are.
    pub corner: f32,
}

/// triq: the five stretches of a wire that is taken a way round, from its output to its input.
pub fn stretches(from: Pos2, to: Pos2, way: &Around) -> [(Pos2, Pos2); 5] {
    let corners = [
        from,
        pos2(way.right, from.y),
        pos2(way.right, way.lane),
        pos2(way.left, way.lane),
        pos2(way.left, to.y),
        to,
    ];
    std::array::from_fn(|stretch| (corners[stretch], corners[stretch + 1]))
}

/// triq: whether two stretches would be drawn as one line: both level or both upright,
/// nearer to each other than `apart`, and beside each other for some of their length. Two
/// that cross are not, nor are two in one line of which one ends before the other begins.
#[allow(clippy::float_cmp)] // A stretch is level when both its ends were given one height.
fn shares(one: (Pos2, Pos2), other: (Pos2, Pos2), apart: f32) -> bool {
    let level = |(start, end): (Pos2, Pos2)| start.y == end.y;
    let beside = |one: (f32, f32), other: (f32, f32)| {
        one.0.min(one.1) < other.0.max(other.1) && other.0.min(other.1) < one.0.max(one.1)
    };
    match (level(one), level(other)) {
        (true, true) => {
            (one.0.y - other.0.y).abs() < apart
                && beside((one.0.x, one.1.x), (other.0.x, other.1.x))
        }
        (false, false) => {
            (one.0.x - other.0.x).abs() < apart
                && beside((one.0.y, one.1.y), (other.0.y, other.1.y))
        }
        _ => false,
    }
}

/// triq: the way round for the wire from `from`, on the right edge of the node at `source`,
/// to `to`, on the left edge of the node at `target`; or none for a wire that does not go
/// back: one whose input is to the right of its output, with room to turn. `cards` is every
/// node there is, `taken` the stretches of the wires that have their ways already, and
/// `clearance` how far the wire keeps from the two nodes and from those wires.
///
/// With one node above the other it goes across between them: half way, or as near to that
/// as no other node lies under it. With the two side by side, for a wire from a node to
/// itself, and where a node lies under every place between the two, it goes round both: over
/// them or under them, whichever is nearer its ends, and over or under whatever else is in
/// its way there. No stretch of it is where a stretch of another wire is: it goes across
/// beside the others, and up and down beyond them.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn round(
    from: Pos2,
    to: Pos2,
    source: Rect,
    target: Rect,
    cards: &[Rect],
    taken: &[(Pos2, Pos2)],
    clearance: f32,
) -> Option<Around> {
    if to.x - from.x >= 2.0 * clearance {
        return None;
    }
    let between = if source.bottom() <= target.top() {
        Some((source.bottom(), target.top()))
    } else if target.bottom() <= source.top() {
        Some((target.bottom(), source.top()))
    } else {
        None
    };
    // How high it may go across, the places nearest to where it would go alone first; and
    // how far right and left it goes at the least. Between the two nodes, if it may:
    if let Some((upper, lower)) = between {
        let middle = f32::midpoint(upper, lower);
        let steps = ((lower - upper) / clearance) as usize;
        let aside = (1..=steps).flat_map(|step| [-(step as f32), step as f32]);
        let beside = aside
            .map(|step| step.mul_add(clearance, middle))
            .filter(|lane| upper < *lane && *lane < lower);
        let lanes: Vec<f32> = std::iter::once(middle).chain(beside).collect();
        let ends = (from.x + clearance, to.x - clearance);
        let way = chosen(from, to, ends, &lanes, cards, taken, clearance, true);
        if way.is_some() {
            return way;
        }
    }
    // and round both, if not.
    let over = source.top().min(target.top()) - clearance;
    let under = source.bottom().max(target.bottom()) + clearance;
    let far = |lane: &f32| (from.y - lane).abs() + (to.y - lane).abs();
    let outwards = (0..32).map(|step| step as f32 * clearance);
    let mut lanes: Vec<f32> = outwards.flat_map(|out| [over - out, under + out]).collect();
    lanes.sort_by(|one, other| far(one).total_cmp(&far(other)));
    let right = source.right().max(target.right()) + clearance;
    let left = source.left().min(target.left()) - clearance;
    chosen(
        from,
        to,
        (right, left),
        &lanes,
        cards,
        taken,
        clearance,
        false,
    )
}

/// triq: of the places a wire may go across, the first that no node lies under and that is
/// not where another wire goes across; and how far right and left it goes up and down, which
/// is beyond the wires that do so there already, and for a wire that goes back beyond a node
/// that it would pass behind there. Where every place across has a node under it, the wire
/// takes the first that is no other wire's, unless it `must_be_clear`: then it has no way.
#[allow(clippy::too_many_arguments, clippy::cast_precision_loss)]
fn chosen(
    from: Pos2,
    to: Pos2,
    (right, left): (f32, f32),
    lanes: &[f32],
    cards: &[Rect],
    taken: &[(Pos2, Pos2)],
    clearance: f32,
    must_be_clear: bool,
) -> Option<Around> {
    // Whether a node lies under a stretch across that is so high, or nearly; and whether a
    // stretch is where one of another wire is.
    let in_the_way = |lane: f32| {
        let under = |card: &Rect| card.left() < right.max(left) && right.min(left) < card.right();
        let near = |card: &Rect| {
            card.top() - clearance / 2.0 < lane && lane < card.bottom() + clearance / 2.0
        };
        cards.iter().any(|card| under(card) && near(card))
    };
    let is_taken =
        |stretch: (Pos2, Pos2)| taken.iter().any(|other| shares(stretch, *other, clearance));
    let free = |lane: &f32| !is_taken((pos2(right, *lane), pos2(left, *lane)));
    let clear = lanes
        .iter()
        .copied()
        .find(|lane| free(lane) && !in_the_way(*lane));
    let lane = match clear {
        Some(lane) => lane,
        None if must_be_clear => return None,
        None => lanes
            .iter()
            .copied()
            .find(free)
            .or(lanes.first().copied())?,
    };
    // Up and down it goes beyond the wires that go up and down there already. One that goes
    // back does so beside nodes that may be wider than its own: it goes beyond those too.
    let behind = |x: f32, end: f32| {
        let beside =
            |card: &Rect| card.left() - clearance / 2.0 < x && x < card.right() + clearance / 2.0;
        let passed = |card: &Rect| card.top() < end.max(lane) && end.min(lane) < card.bottom();
        left < right && cards.iter().any(|card| beside(card) && passed(card))
    };
    let beyond = |x: f32, outwards: f32, end: f32| {
        let places = || (0..32).map(|step| (outwards * step as f32).mul_add(clearance, x));
        let free = |x: &f32| !is_taken((pos2(*x, end), pos2(*x, lane)));
        places()
            .find(|x| free(x) && !behind(*x, end))
            .or_else(|| places().find(free))
            .unwrap_or(x)
    };
    Some(Around {
        right: beyond(right, 1.0, from.y),
        left: beyond(left, -1.0, to.y),
        lane,
        corner: clearance * 0.6,
    })
}

/// triq: whether a wire drawn as a curve from `from` to `to` would pass behind a node on its
/// way: one that is neither the node it leaves nor the node it comes to.
#[allow(clippy::too_many_arguments)]
pub fn hidden(
    frame_size: f32,
    upscale: bool,
    downscale: bool,
    from: Pos2,
    to: Pos2,
    source: Rect,
    target: Rect,
    cards: &[Rect],
) -> bool {
    let frame_size = adjust_frame_size(frame_size, upscale, downscale, from, to);
    let curve = wire_bezier_5(frame_size, from, to);
    let others = || {
        cards
            .iter()
            .filter(|card| **card != source && **card != target)
    };
    (1..32u8)
        .map(|step| sample_bezier(&curve, f32::from(step) / 32.0))
        .any(|at| others().any(|card| card.shrink(2.0).contains(at)))
}

/// triq: the stretch that a wire drawn as a curve from `from` to `to` is, where it goes
/// forward with its two ends at one height, or nearer to that than wires keep from each
/// other: such a curve is a level line, and no wire that is taken a way goes along it.
pub fn level(from: Pos2, to: Pos2, clearance: f32) -> Option<(Pos2, Pos2)> {
    let height = f32::midpoint(from.y, to.y);
    (from.x < to.x && (from.y - to.y).abs() < clearance)
        .then_some((pos2(from.x, height), pos2(to.x, height)))
}

/// triq: the way for a wire that goes forward, to an input to the right of its output, and
/// would pass behind a node on its way: out to the right, across where no node lies under
/// it, as near to the straight way as that is and beside the wires that go across there
/// already, and in from the left. None, where there is no such place across.
#[allow(clippy::cast_precision_loss)]
pub fn past(
    from: Pos2,
    to: Pos2,
    cards: &[Rect],
    taken: &[(Pos2, Pos2)],
    clearance: f32,
) -> Option<Around> {
    let middle = f32::midpoint(from.y, to.y);
    let aside = (1..=32).flat_map(|step| [-(step as f32), step as f32]);
    let lanes: Vec<f32> = std::iter::once(middle)
        .chain(aside.map(|step| step.mul_add(clearance, middle)))
        .collect();
    let ends = (from.x + clearance, to.x - clearance);
    chosen(from, to, ends, &lanes, cards, taken, clearance, true)
}

/// triq: the wire that is taken so: five stretches, level and upright in turn, with a rounded
/// turn between each and the next, no rounder than the stretches on either side of it have
/// room for.
fn wire_around(from: Pos2, to: Pos2, way: Around) -> AxisAlignedWire {
    let Around {
        right,
        left,
        lane,
        corner,
    } = way;
    // Which way the first upright stretch goes, and the second: down the screen is 1.
    let (first, second) = (
        if lane < from.y { -1.0 } else { 1.0 },
        if to.y < lane { -1.0 } else { 1.0 },
    );
    let (rise, fall, across) = (
        (lane - from.y).abs() / 2.0,
        (to.y - lane).abs() / 2.0,
        (right - left).abs() / 2.0,
    );
    // Which way it goes across: to the left for a wire that goes back, which is -1.
    let on = if left < right { -1.0 } else { 1.0 };
    let radii = [
        corner.min(right - from.x).min(rise),
        corner.min(rise).min(across),
        corner.min(across).min(fall),
        corner.min(fall).min(to.x - left),
    ]
    .map(|radius| radius.max(0.0));
    let segments = [
        (from, pos2(right - radii[0], from.y)),
        (
            pos2(right, from.y + first * radii[0]),
            pos2(right, lane - first * radii[1]),
        ),
        (
            pos2(right + on * radii[1], lane),
            pos2(left - on * radii[2], lane),
        ),
        (
            pos2(left, lane + second * radii[2]),
            pos2(left, to.y - second * radii[3]),
        ),
        (pos2(left + radii[3], to.y), to),
    ];
    let turn_centers = [
        pos2(right - radii[0], from.y + first * radii[0]),
        pos2(right + on * radii[1], lane - first * radii[1]),
        pos2(left - on * radii[2], lane + second * radii[2]),
        pos2(left + radii[3], to.y - second * radii[3]),
    ];
    AxisAlignedWire {
        aabb: Rect::from_points(&[from, to, pos2(right, lane), pos2(left, lane)]),
        turns: 4,
        segments,
        turn_centers,
        turn_radii: radii,
    }
}

fn hit_wire_axis_aligned(
    ctx: &Context,
    wire: WireId,
    args: WireArgs,
    pos: Pos2,
    hit_threshold: f32,
) -> bool {
    let aawire = ctx.memory_mut(|m| {
        let cache = m.caches.cache::<WiresCache>().get_aa(wire, args);

        cache.aawire
    });

    // Check AABB first
    if !aawire.aabb.expand(hit_threshold).contains(pos) {
        return false;
    }

    // Check all straight segments first
    // Number of segments is number of turns + 1
    for i in 0..aawire.turns + 1 {
        let (start, end) = aawire.segments[i];

        // Segments are always axis aligned
        // So we can use AABB for checking
        if Rect::from_two_pos(start, end)
            .expand(hit_threshold)
            .contains(pos)
        {
            return true;
        }
    }

    // Check all turns
    for i in 0..aawire.turns {
        if aawire.turn_radii[i] > 0.0 {
            let turn = aawire.turn_centers[i];
            let turn_aabb = Rect::from_two_pos(aawire.segments[i].1, aawire.segments[i + 1].0);
            if !turn_aabb.contains(pos) {
                continue;
            }

            // Avoid sqrt
            let dist2 = (turn - pos).length_sq();
            let min = aawire.turn_radii[i] - hit_threshold;
            let max = aawire.turn_radii[i] + hit_threshold;

            if dist2 <= max * max && dist2 >= min * min {
                return true;
            }
        }
    }

    false
}

fn turn_samples_number(radius: f32, threshold: f32) -> usize {
    #![allow(clippy::cast_sign_loss)]
    #![allow(clippy::cast_possible_truncation)]
    #![allow(clippy::cast_precision_loss)]

    if threshold / radius >= 1.0 {
        return 2;
    }

    let a: f32 = (1.0 - threshold / radius).acos();
    let samples = (std::f32::consts::PI / (4.0 * a) + 1.0)
        .min(MAX_CURVE_SAMPLES as f32)
        .ceil() as usize;

    samples.clamp(2, MAX_CURVE_SAMPLES)
}

#[allow(clippy::too_many_arguments)]
fn draw_axis_aligned(
    ui: &Ui,
    wire: WireId,
    args: WireArgs,
    stroke: Stroke,
    threshold: f32,
    shapes: &mut Vec<Shape>,
) {
    debug_assert!(ui.is_visible(), "Must be checked earlier");

    let clip_rect = ui.clip_rect();
    ui.memory_mut(|m| {
        let cached = m.caches.cache::<WiresCache>().get_aa(wire, args);

        if cached.aawire.aabb.intersects(clip_rect) {
            shapes.push(Shape::line(cached.line(threshold), stroke));
        }
    });
}

/// Very basic lower-bound algorithm
/// Finds the smallest number in range [min, max) that satisfies the predicate
/// If no such number exists, returns max
///
/// For the algorithm to work, the predicate must be monotonic
/// i.e. if f(i) is true, then f(j) is true for all j within (i, max)
/// and if f(i) is false, then f(j) is false for all j within [min, i)
fn lower_bound(min: usize, max: usize, f: impl Fn(usize) -> bool) -> usize {
    #![allow(clippy::similar_names)]

    let mut min = min;
    let mut max = max;

    while min < max {
        let mid = usize::midpoint(min, max);
        if f(mid) {
            max = mid;
        } else {
            min = mid + 1;
        }
    }

    max

    // for i in min..max {
    //     if f(i) {
    //         return i;
    //     }
    // }
    // max
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // The ways are made of the numbers they are given, added and halved.
mod tests {
    use super::*;

    const CLEAR: f32 = 18.0;

    /// The corners of the way a wire is taken, from its output to its input.
    fn corners(way: &Around, from: Pos2, to: Pos2) -> [Pos2; 6] {
        [
            from,
            pos2(way.right, from.y),
            pos2(way.right, way.lane),
            pos2(way.left, way.lane),
            pos2(way.left, to.y),
            to,
        ]
    }

    /// Whether a way passes behind a card: one of its stretches lies in it.
    fn behind(way: &Around, from: Pos2, to: Pos2, card: Rect) -> bool {
        let stretches = corners(way, from, to);
        stretches.windows(2).any(|ends| {
            card.shrink(1.0)
                .intersects(Rect::from_two_pos(ends[0], ends[1]))
        })
    }

    #[test]
    fn a_wire_that_goes_back_is_taken_between_two_cards_of_which_one_is_above_the_other() {
        // A card up on the right, with its output on its right edge; a card down on the left,
        // with its input on its left edge.
        let (source, target) = (
            Rect::from_min_max(pos2(946.0, 258.0), pos2(1457.0, 388.0)),
            Rect::from_min_max(pos2(50.0, 668.0), pos2(766.0, 838.0)),
        );
        let (from, to) = (pos2(1457.0, 320.0), pos2(50.0, 771.0));
        let way =
            round(from, to, source, target, &[source, target], &[], CLEAR).expect("it goes back");
        // Out to the right of the one, across half way between them, and in from the left of the other.
        assert_eq!(
            (way.right, way.lane, way.left),
            (1457.0 + CLEAR, 528.0, 50.0 - CLEAR)
        );
        assert!(!behind(&way, from, to, source) && !behind(&way, from, to, target));

        // Another card lies half way between them: the wire is taken across where none lies,
        // as near to half way as that is, in steps of the room a wire keeps.
        let other = Rect::from_min_max(pos2(300.0, 500.0), pos2(600.0, 560.0));
        let way = round(
            from,
            to,
            source,
            target,
            &[source, other, target],
            &[],
            CLEAR,
        )
        .expect("it goes back");
        assert_eq!(way.lane, 528.0 - 3.0 * CLEAR);
        assert!(
            ![source, other, target]
                .into_iter()
                .any(|card| behind(&way, from, to, card))
        );
        // A card that is not under the stretch across is not in its way.
        let aside = Rect::from_min_max(pos2(1600.0, 500.0), pos2(1800.0, 560.0));
        assert_eq!(
            round(
                from,
                to,
                source,
                target,
                &[source, aside, target],
                &[],
                CLEAR
            )
            .map(|way| way.lane),
            Some(528.0)
        );

        // The other way up, the card it leaves below the one it comes to: the same.
        let (source, target) = (target, source);
        let (from, to) = (pos2(766.0, 730.0), pos2(946.0, 320.0));
        assert_eq!(
            round(from, to, source, target, &[source, target], &[], CLEAR),
            None,
            "its input is to the right: it does not go back"
        );
        let (from, to) = (pos2(1457.0, 730.0), pos2(946.0, 320.0));
        let source = Rect::from_min_max(pos2(1000.0, 668.0), pos2(1457.0, 838.0));
        let way =
            round(from, to, source, target, &[source, target], &[], CLEAR).expect("it goes back");
        assert_eq!(way.lane, 528.0);
        assert!(!behind(&way, from, to, source) && !behind(&way, from, to, target));
    }

    #[test]
    fn a_wire_that_goes_back_is_taken_round_two_cards_that_are_side_by_side_and_round_one_it_comes_back_to()
     {
        // The card it leaves on the right and the one it comes to on the left, at one height:
        // nothing is between them to go across in. It goes over both, which is nearer than under.
        let (source, target) = (
            Rect::from_min_max(pos2(400.0, 100.0), pos2(600.0, 300.0)),
            Rect::from_min_max(pos2(100.0, 120.0), pos2(300.0, 260.0)),
        );
        let (from, to) = (pos2(600.0, 150.0), pos2(100.0, 200.0));
        let way =
            round(from, to, source, target, &[source, target], &[], CLEAR).expect("it goes back");
        assert_eq!(
            (way.right, way.lane, way.left),
            (600.0 + CLEAR, 100.0 - CLEAR, 100.0 - CLEAR)
        );
        assert!(!behind(&way, from, to, source) && !behind(&way, from, to, target));
        // With its ends low on the cards it goes under them.
        let (from, to) = (pos2(600.0, 280.0), pos2(100.0, 250.0));
        let way =
            round(from, to, source, target, &[source, target], &[], CLEAR).expect("it goes back");
        assert_eq!(way.lane, 300.0 + CLEAR);

        // A wire from a card to the same card goes round it.
        let card = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 200.0));
        let (from, to) = (pos2(300.0, 120.0), pos2(100.0, 140.0));
        let way = round(from, to, card, card, &[card], &[], CLEAR).expect("it goes back");
        assert_eq!(
            (way.right, way.lane, way.left),
            (300.0 + CLEAR, 100.0 - CLEAR, 100.0 - CLEAR)
        );
        assert!(!behind(&way, from, to, card));

        // An input that is to the right of the output, with room for the wire to turn: that
        // wire does not go back, and is drawn as it was.
        assert_eq!(
            round(
                pos2(300.0, 120.0),
                pos2(300.0 + 2.0 * CLEAR, 400.0),
                card,
                target,
                &[],
                &[],
                CLEAR
            ),
            None
        );
        assert!(
            round(
                pos2(300.0, 120.0),
                pos2(300.0 + CLEAR, 400.0),
                card,
                target,
                &[],
                &[],
                CLEAR
            )
            .is_some()
        );
    }

    #[test]
    fn two_wires_that_are_taken_round_share_no_stretch() {
        // Whether two ways would be drawn as one line somewhere.
        let shared = |one: &[(Pos2, Pos2); 5], other: &[(Pos2, Pos2); 5]| {
            one.iter()
                .any(|stretch| other.iter().any(|taken| shares(*stretch, *taken, CLEAR)))
        };
        // A loop of two cards, one above the other: a wire from the upper to the lower, and
        // one from the lower back to the upper. Both go back, and both across between the two.
        let (upper, lower) = (
            Rect::from_min_max(pos2(946.0, 258.0), pos2(1457.0, 388.0)),
            Rect::from_min_max(pos2(50.0, 668.0), pos2(1200.0, 838.0)),
        );
        let (down, up) = (
            (pos2(1457.0, 320.0), pos2(50.0, 771.0)),
            (pos2(1200.0, 730.0), pos2(946.0, 361.0)),
        );
        let cards = [upper, lower];
        let first = round(down.0, down.1, upper, lower, &cards, &[], CLEAR).expect("it goes back");
        let taken = stretches(down.0, down.1, &first);
        // Asked for alone, the second would be taken across half way too: as one line with the first.
        let alone = round(up.0, up.1, lower, upper, &cards, &[], CLEAR).expect("it goes back");
        assert_eq!((first.lane, alone.lane), (528.0, 528.0));
        assert!(shared(&taken, &stretches(up.0, up.1, &alone)));
        // Told of the first, it keeps the room of a wire from it, and is still between the cards.
        let second = round(up.0, up.1, lower, upper, &cards, &taken, CLEAR).expect("it goes back");
        assert_eq!(second.lane, 528.0 - CLEAR);
        assert!(!shared(&taken, &stretches(up.0, up.1, &second)));

        // Two wires from one card to another: they leave it one beyond the other, cross over
        // one beside the other, and come to the other card one beyond the other.
        let (one, two) = (
            (pos2(1457.0, 300.0), pos2(50.0, 720.0)),
            (pos2(1457.0, 340.0), pos2(50.0, 771.0)),
        );
        let first = round(one.0, one.1, upper, lower, &cards, &[], CLEAR).expect("it goes back");
        let taken = stretches(one.0, one.1, &first);
        let second =
            round(two.0, two.1, upper, lower, &cards, &taken, CLEAR).expect("it goes back");
        assert_eq!(
            (second.right, second.left),
            (first.right + CLEAR, first.left - CLEAR)
        );
        assert!(second.lane != first.lane && !shared(&taken, &stretches(two.0, two.1, &second)));

        // Stretches that cross are not shared, nor are two in one line that are not beside each other.
        let level = (pos2(0.0, 10.0), pos2(100.0, 10.0));
        assert!(!shares(level, (pos2(50.0, 0.0), pos2(50.0, 20.0)), CLEAR));
        assert!(!shares(
            level,
            (pos2(150.0, 10.0), pos2(300.0, 10.0)),
            CLEAR
        ));
        assert!(shares(level, (pos2(300.0, 12.0), pos2(50.0, 12.0)), CLEAR));
    }

    #[test]
    fn a_wire_that_goes_back_goes_round_all_that_lies_between_its_two_cards() {
        // A card down on the right and a card up on the left, and between the two a third
        // that leaves no room to go across over it or under it.
        let (source, target) = (
            Rect::from_min_max(pos2(946.0, 600.0), pos2(1457.0, 700.0)),
            Rect::from_min_max(pos2(50.0, 100.0), pos2(766.0, 200.0)),
        );
        let other = Rect::from_min_max(pos2(300.0, 210.0), pos2(1300.0, 590.0));
        let (from, to) = (pos2(1457.0, 640.0), pos2(50.0, 150.0));
        let cards = [source, other, target];
        // It goes round all three: over them, which is nearer its ends than under.
        let way = round(from, to, source, target, &cards, &[], CLEAR).expect("it goes back");
        assert_eq!(
            (way.right, way.lane, way.left),
            (1457.0 + CLEAR, 100.0 - CLEAR, 50.0 - CLEAR)
        );
        assert!(!cards.into_iter().any(|card| behind(&way, from, to, card)));
    }

    #[test]
    fn a_wire_that_goes_back_goes_up_beyond_a_node_that_is_wider_than_its_own() {
        // Two cards of a column, the upper wider than the lower, and a third up on the left.
        // The wire from the lower to that goes across over the upper: up beside it, not behind it.
        let (source, wider, target) = (
            Rect::from_min_max(pos2(500.0, 460.0), pos2(700.0, 560.0)),
            Rect::from_min_max(pos2(500.0, 300.0), pos2(900.0, 400.0)),
            Rect::from_min_max(pos2(50.0, 100.0), pos2(300.0, 200.0)),
        );
        let (from, to) = (pos2(700.0, 500.0), pos2(50.0, 150.0));
        let cards = [source, wider, target];
        let way = round(from, to, source, target, &cards, &[], CLEAR).expect("it goes back");
        assert!(way.lane < 300.0 && way.right > 900.0, "{way:?}");
        assert!(!cards.into_iter().any(|card| behind(&way, from, to, card)));
    }

    #[test]
    fn no_wire_is_taken_along_a_curve_that_is_level() {
        // A wire that goes forward with its two ends at one height, or nearly, is drawn as
        // a curve that is a level line: it is a stretch as those of a wire taken round are.
        let (from, to) = (pos2(0.0, 520.0), pos2(1500.0, 530.0));
        let stretch = level(from, to, CLEAR).expect("it is level");
        assert_eq!(stretch, (pos2(0.0, 525.0), pos2(1500.0, 525.0)));
        // One whose ends are further apart in height than wires keep from each other is not,
        // nor is a wire that goes back.
        assert_eq!(level(from, pos2(1500.0, 520.0 + CLEAR), CLEAR), None);
        assert_eq!(level(to, from, CLEAR), None);

        // A wire that goes back between two cards would go across half way, where the level
        // one is: told of that one, it keeps the room of a wire from it.
        let (source, target) = (
            Rect::from_min_max(pos2(946.0, 258.0), pos2(1457.0, 388.0)),
            Rect::from_min_max(pos2(50.0, 668.0), pos2(766.0, 838.0)),
        );
        let (out, into) = (pos2(1457.0, 320.0), pos2(50.0, 771.0));
        let cards = [source, target];
        let alone = round(out, into, source, target, &cards, &[], CLEAR).expect("it goes back");
        assert_eq!(alone.lane, 528.0);
        let beside =
            round(out, into, source, target, &cards, &[stretch], CLEAR).expect("it goes back");
        assert!((beside.lane - 525.0).abs() >= CLEAR, "{beside:?}");
    }

    #[test]
    fn a_wire_that_would_pass_behind_a_card_on_its_way_forward_is_taken_past_it() {
        // Two cards side by side with a third between them, right where the wire would go.
        let (source, target) = (
            Rect::from_min_max(pos2(0.0, 80.0), pos2(100.0, 140.0)),
            Rect::from_min_max(pos2(500.0, 80.0), pos2(600.0, 140.0)),
        );
        let between = Rect::from_min_max(pos2(250.0, 60.0), pos2(350.0, 160.0));
        let (from, to) = (pos2(100.0, 100.0), pos2(500.0, 100.0));
        let cards = [source, between, target];
        assert!(hidden(30.0, false, true, from, to, source, target, &cards));
        // It goes out to the right, across over the card in its way, as near to the straight
        // way as is clear of it, and in from the left: behind none of the three.
        let way = past(from, to, &cards, &[], CLEAR).expect("a way past it");
        assert_eq!(
            (way.right, way.lane, way.left),
            (100.0 + CLEAR, 100.0 - 3.0 * CLEAR, 500.0 - CLEAR)
        );
        assert!(!cards.into_iter().any(|card| behind(&way, from, to, card)));
        // Its stretch across runs on from the right of the one card to the left of the other.
        let wire = wire_around(from, to, way);
        assert_eq!(
            (wire.turns, wire.segments[0].0, wire.segments[4].1),
            (4, from, to)
        );
        assert!(wire.segments[2].0.x < wire.segments[2].1.x);
        for turn in 0..4 {
            let (before, after, centre) = (
                wire.segments[turn].1,
                wire.segments[turn + 1].0,
                wire.turn_centers[turn],
            );
            let radius = wire.turn_radii[turn];
            assert!(((before - centre).length() - radius).abs() < 1e-3);
            assert!(((after - centre).length() - radius).abs() < 1e-3);
            assert!((before - centre).dot(after - centre).abs() < 1e-3);
        }
        // A second wire the same way goes across beside the first.
        let taken = stretches(from, to, &way);
        let (low, low_to) = (pos2(100.0, 120.0), pos2(500.0, 120.0));
        let second = past(low, low_to, &cards, &taken, CLEAR).expect("a way past it");
        assert!((second.lane - way.lane).abs() >= CLEAR);
        assert!(
            !cards
                .into_iter()
                .any(|card| behind(&second, low, low_to, card))
        );

        // With nothing between the two, the wire is hidden by nothing and stays a curve.
        let aside = Rect::from_min_max(pos2(250.0, 300.0), pos2(350.0, 400.0));
        assert!(!hidden(
            30.0,
            false,
            true,
            from,
            to,
            source,
            target,
            &[source, aside, target]
        ));
    }

    #[test]
    fn a_wire_taken_round_is_five_stretches_with_a_rounded_turn_between_each_and_the_next() {
        let (from, to) = (pos2(600.0, 150.0), pos2(100.0, 200.0));
        let way = Around {
            right: 618.0,
            left: 82.0,
            lane: 82.0,
            corner: 10.0,
        };
        let wire = wire_around(from, to, way);
        assert_eq!(
            (wire.turns, wire.segments[0].0, wire.segments[4].1),
            (4, from, to)
        );
        // Each stretch is level or upright, and each turn joins the end of one to the start
        // of the next, a corner's radius from both.
        for (start, end) in wire.segments {
            assert!(start.x == end.x || start.y == end.y, "{start:?} to {end:?}");
        }
        for turn in 0..4 {
            let (before, after, centre) = (
                wire.segments[turn].1,
                wire.segments[turn + 1].0,
                wire.turn_centers[turn],
            );
            assert_eq!(wire.turn_radii[turn], 10.0);
            assert!(
                ((before - centre).length() - 10.0).abs() < 1e-3
                    && ((after - centre).length() - 10.0).abs() < 1e-3
            );
            assert!(
                (before - centre).dot(after - centre).abs() < 1e-3,
                "a quarter of a circle"
            );
        }
        // It reaches as far as its way says, and no further.
        assert_eq!(
            wire.aabb,
            Rect::from_min_max(pos2(82.0, 82.0), pos2(618.0, 200.0))
        );
        // Where a stretch is shorter than two corners, its corners are as small as fit.
        let tight = wire_around(from, pos2(100.0, 90.0), way);
        assert!(
            tight.turn_radii[2] <= 4.0 && tight.turn_radii[3] <= 4.0,
            "{:?}",
            tight.turn_radii
        );
    }
}
