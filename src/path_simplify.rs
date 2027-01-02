//! Replaces path commands with shorter ones that draw the same, within the precision asked for.

use crate::math::{atan2, hypot};
use crate::path::{arc_shape, stringify, unit, Command};
use crate::plugins::util::round_to;

type Point = (f64, f64);

/// What is known about how the path is painted.
#[derive(Debug, Clone, Copy)]
pub struct Painting {
    /// Line caps and joins may be visible.
    pub stroke: bool,
    /// Markers may be drawn at each vertex, so their number and direction matter.
    pub markers: bool,
}

/// Writes rounded commands in the shortest way found. `p` is the number of decimals to write,
/// and `target` the one asked for, which decides how much the shape may change.
pub fn write_shortest(
    commands: Vec<Command>,
    p: usize,
    target: usize,
    painting: Painting,
) -> String {
    if painting.markers {
        return stringify(&commands, p, unit(target));
    }
    let unit = unit(target);
    let lines = straighten(&commands, unit);
    let clean = remove_redundant(&lines, painting);

    let arcs = round_radii(fit_arcs(&clean, target, unit), target, unit);
    let quads = fit_quads(&arcs, target, unit);
    let mut candidates = vec![stringify(&arcs, p, unit)];
    // A quadratic curve is shorter by itself, but may keep the next curve from being an `S`.
    if quads != arcs {
        candidates.push(stringify(&quads, p, unit));
    }
    if arcs != clean {
        candidates.push(stringify(&clean, p, unit));
    }
    candidates
        .into_iter()
        .min_by_key(String::len)
        .expect("there is a candidate")
}

/// Calls `f` for each command with the point where it starts.
fn map_with_start(
    commands: &[Command],
    mut f: impl FnMut(&Command, Point) -> Command,
) -> Vec<Command> {
    let (mut from, mut start) = ((0.0, 0.0), (0.0, 0.0));
    commands
        .iter()
        .map(|command| {
            let new = f(command, from);
            from = command.end().unwrap_or(start);
            if let Command::Move(..) = command {
                start = from;
            }
            new
        })
        .collect()
}

fn distance(a: Point, b: Point) -> f64 {
    hypot(a.0 - b.0, a.1 - b.1)
}

/// Turns curves and arcs that are straight into lines.
fn straighten(commands: &[Command], unit: f64) -> Vec<Command> {
    map_with_start(commands, |command, from| {
        let (is_straight, end) = match *command {
            Command::Curve(x1, y1, x2, y2, x, y) => {
                let end = (x, y);
                let on_line = [(x1, y1), (x2, y2)]
                    .iter()
                    .all(|&control| is_on_segment(control, from, end, unit));
                (on_line, end)
            }
            Command::Quad(x1, y1, x, y) => {
                let end = (x, y);
                (is_on_segment((x1, y1), from, end, unit), end)
            }
            Command::Arc(rx, ry, _, large_arc, _, x, y) => {
                let half = distance(from, (x, y)) / 2.0;
                let r = rx.abs().min(ry.abs());
                // A radius of 0 means a line; otherwise compare the height of the arc.
                let is_flat = !large_arc
                    && half > 0.0
                    && (r == 0.0 || (r > half && r - (r * r - half * half).sqrt() <= unit / 2.0));
                (is_flat, (x, y))
            }
            _ => return command.clone(),
        };
        if is_straight {
            Command::Line(end.0, end.1)
        } else {
            command.clone()
        }
    })
}

/// True if a control point is on the way from `a` to `b`.
fn is_on_segment(point: Point, a: Point, b: Point, tolerance: f64) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = hypot(dx, dy);
    if length == 0.0 {
        return false;
    }
    let (px, py) = (point.0 - a.0, point.1 - a.1);
    let along = (px * dx + py * dy) / length;
    let across = (px * dy - py * dx) / length;
    across.abs() <= tolerance && (0.0..=length).contains(&along)
}

/// Removes commands that draw nothing, and joins lines that continue in the same direction.
fn remove_redundant(commands: &[Command], painting: Painting) -> Vec<Command> {
    let mut out: Vec<Command> = Vec::with_capacity(commands.len());
    // For each command in `out`, where it starts.
    let mut starts: Vec<Point> = Vec::with_capacity(commands.len());
    let (mut from, mut start) = ((0.0, 0.0), (0.0, 0.0));

    for (i, command) in commands.iter().enumerate() {
        let end = command.end().unwrap_or(start);
        match *command {
            // Only the last of several moves counts.
            Command::Move(..) => {
                start = end;
                if let Some(Command::Move(..)) = out.last() {
                    out.pop();
                    starts.pop();
                }
            }
            Command::Close => {
                let last_start = starts.last().copied();
                match out.last() {
                    // Closing draws this line anyway.
                    Some(Command::Line(..)) if from == start => {
                        let has_more =
                            out.len() >= 2 && !matches!(out[out.len() - 2], Command::Move(..));
                        if has_more {
                            out.pop();
                            starts.pop();
                            from = last_start.unwrap_or(from);
                        }
                    }
                    // Without a stroke, closing a subpath that is back at its start does
                    // nothing, unless the next one starts there without a move.
                    Some(Command::Curve(..) | Command::Quad(..) | Command::Arc(..))
                        if from == start
                            && !painting.stroke
                            && matches!(commands.get(i + 1), None | Some(Command::Move(..))) =>
                    {
                        continue;
                    }
                    _ => {}
                }
            }
            // With a stroke, a subpath without length draws a dot if it has line caps.
            Command::Line(..) if end == from && (!painting.stroke || is_drawing(out.last())) => {
                continue;
            }
            Command::Curve(x1, y1, x2, y2, ..)
                if end == from
                    && (x1, y1) == from
                    && (x2, y2) == from
                    && (!painting.stroke || is_drawing(out.last())) =>
            {
                continue;
            }
            Command::Line(x, y) => {
                if let (Some(Command::Line(..)), Some(&previous)) = (out.last(), starts.last()) {
                    let (ax, ay) = (from.0 - previous.0, from.1 - previous.1);
                    let (bx, by) = (x - from.0, y - from.1);
                    let is_straight = (ax * by - ay * bx).abs() <= 1e-9 && ax * bx + ay * by > 0.0;
                    if is_straight {
                        out.pop();
                        starts.pop();
                        from = previous;
                    }
                }
            }
            _ => {}
        }
        out.push(command.clone());
        starts.push(from);
        from = end;
    }
    // A move at the end draws nothing.
    while out.len() > 1 && matches!(out.last(), Some(Command::Move(..))) {
        out.pop();
    }
    out
}

fn is_drawing(command: Option<&Command>) -> bool {
    !matches!(command, None | Some(Command::Move(..) | Command::Close))
}

/// Turns cubic curves into quadratic ones where they have the same shape.
fn fit_quads(commands: &[Command], p: usize, unit: f64) -> Vec<Command> {
    map_with_start(commands, |command, (x0, y0)| {
        let Command::Curve(x1, y1, x2, y2, x, y) = *command else {
            return command.clone();
        };
        let control = |start: f64, c1: f64, c2: f64, end: f64| {
            round_to((3.0 * (c1 + c2) - start - end) / 4.0, p)
        };
        let (qx, qy) = (control(x0, x1, x2, x), control(y0, y1, y2, y));
        let is_same = [(x0, qx, x1), (y0, qy, y1), (x, qx, x2), (y, qy, y2)]
            .iter()
            .all(|(end, q, c)| (end + (q - end) * 2.0 / 3.0 - c).abs() <= unit);
        if is_same {
            Command::Quad(qx, qy, x, y)
        } else {
            command.clone()
        }
    })
}

/// Points on a curve, without its start.
fn sample((x0, y0): Point, curve: &Command) -> Option<[Point; 8]> {
    let Command::Curve(x1, y1, x2, y2, x, y) = *curve else {
        return None;
    };
    let mut points = [(x, y); 8];
    for (i, point) in points.iter_mut().enumerate().take(7) {
        let t = (i + 1) as f64 / 8.0;
        let s = 1.0 - t;
        let (a, b, c, d) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
        *point = (
            a * x0 + b * x1 + c * x2 + d * x,
            a * y0 + b * y1 + c * y2 + d * y,
        );
    }
    Some(points)
}

/// The circle through three points.
fn circle(a: Point, b: Point, c: Point) -> Option<(Point, f64)> {
    let (bx, by) = (b.0 - a.0, b.1 - a.1);
    let (cx, cy) = (c.0 - a.0, c.1 - a.1);
    let det = 2.0 * (bx * cy - by * cx);
    if det.abs() < 1e-12 {
        return None;
    }
    let (b2, c2) = (bx * bx + by * by, cx * cx + cy * cy);
    let (x, y) = ((cy * b2 - by * c2) / det, (bx * c2 - cx * b2) / det);
    Some(((a.0 + x, a.1 + y), hypot(x, y)))
}

/// How much an arc may deviate from a curve it replaces, which turns by `sweep`.
///
/// The usual approximation of a quarter circle is off by 0.027% of the radius, and meant to be a
/// circle at any size. For smaller angles the error shrinks with the sixth power.
fn arc_tolerance(r: f64, sweep: f64, unit: f64) -> f64 {
    let quarters = (sweep.abs() / std::f64::consts::FRAC_PI_2).min(1.0);
    let cube = quarters * quarters * quarters;
    (2.5 * unit).max(0.0003 * r * cube * cube).min(0.005 * r)
}

/// Turns runs of curves that follow a circle into arcs, where that is shorter.
fn fit_arcs(commands: &[Command], p: usize, unit: f64) -> Vec<Command> {
    let mut out = Vec::with_capacity(commands.len());
    let (mut from, mut start) = ((0.0, 0.0), (0.0, 0.0));
    let mut i = 0;
    while i < commands.len() {
        if let Some((arc, count)) = fit_arc(&commands[i..], from, p, unit) {
            from = arc.end().unwrap_or(from);
            out.push(arc);
            i += count;
            continue;
        }
        from = commands[i].end().unwrap_or(start);
        if let Command::Move(..) = commands[i] {
            start = from;
        }
        out.push(commands[i].clone());
        i += 1;
    }
    out
}

/// An arc for the longest run of curves at the start of `commands`, and the length of the run.
fn fit_arc(commands: &[Command], from: Point, p: usize, unit: f64) -> Option<(Command, usize)> {
    let first = sample(from, commands.first()?)?;
    let (center, r) = circle(from, first[3], first[7])?;
    let angle = |point: Point| atan2(point.1 - center.1, point.0 - center.0);

    let mut points = Vec::new();
    let mut count = 0;
    let mut sweep = 0.0f64;
    let (mut previous, mut curve_start) = (angle(from), from);
    'curves: for command in commands {
        let Some(samples) = sample(curve_start, command) else {
            break;
        };
        // Most curves are no arcs: find that out before computing angles.
        let is_off = |point: &Point, sweep: f64| {
            (distance(*point, center) - r).abs() > arc_tolerance(r, sweep, unit)
        };
        if samples
            .iter()
            .any(|point| is_off(point, std::f64::consts::PI))
        {
            break;
        }
        let (mut new_sweep, mut new_previous) = (sweep, previous);
        for point in samples {
            let next = angle(point);
            let mut step = next - new_previous;
            if step > std::f64::consts::PI {
                step -= std::f64::consts::TAU;
            } else if step < -std::f64::consts::PI {
                step += std::f64::consts::TAU;
            }
            // All in one direction.
            if step == 0.0 || step * new_sweep < 0.0 {
                break 'curves;
            }
            new_sweep += step;
            new_previous = next;
        }
        // The ends of an almost full circle are too close to each other to be exact.
        if new_sweep.abs() > 5.8 {
            break;
        }
        let curve_sweep = new_sweep - sweep;
        if samples.iter().any(|point| is_off(point, curve_sweep)) {
            break;
        }
        let tolerance = arc_tolerance(r, curve_sweep, unit);
        (sweep, previous) = (new_sweep, new_previous);
        curve_start = samples[7];
        points.extend(samples.map(|point| (point, tolerance)));
        count += 1;
    }
    if count == 0 {
        return None;
    }

    let end = curve_start;
    let large_arc = sweep.abs() > std::f64::consts::PI;
    let arc = (0..=p).find_map(|decimals| {
        let r = round_to(r, decimals);
        let arc = Command::Arc(r, r, 0.0, large_arc, sweep > 0.0, end.0, end.1);
        let [cx, cy, drawn, _] = arc_shape(&arc, from)?;
        let fits = points
            .iter()
            .all(|&(point, tolerance)| (distance(point, (cx, cy)) - drawn).abs() <= tolerance);
        fits.then_some(arc)
    })?;

    // Compare as they would be written after a move.
    let length = |commands: &[Command]| {
        let mut path = vec![Command::Move(from.0, from.1)];
        path.extend_from_slice(commands);
        stringify(&path, p, unit).len()
    };
    (length(std::slice::from_ref(&arc)) < length(&commands[..count])).then_some((arc, count))
}

/// Drops decimals of the radii of circular arcs as long as that does not visibly move them.
fn round_radii(commands: Vec<Command>, target: usize, unit: f64) -> Vec<Command> {
    map_with_start(&commands, |command, from| {
        let Command::Arc(rx, ry, _, large_arc, sweep, x, y) = *command else {
            return command.clone();
        };
        if rx != ry {
            return command.clone();
        }
        let mut current = Command::Arc(rx, rx, 0.0, large_arc, sweep, x, y);
        let Some(mut shape) = arc_shape(&current, from) else {
            return current;
        };
        // Each step is compared with the one before, so that doing it all again changes nothing.
        for decimals in (0..target).rev() {
            let r = round_to(rx, decimals);
            let candidate = Command::Arc(r, r, 0.0, large_arc, sweep, x, y);
            let Some(new) = arc_shape(&candidate, from) else {
                break;
            };
            let moved = distance((new[0], new[1]), (shape[0], shape[1]));
            let change = if large_arc {
                moved + (new[2] - shape[2]).abs()
            } else {
                // The two arcs are furthest apart in the middle, where moving the center makes
                // up for most of the change of the radius.
                (moved - (new[2] - shape[2]).abs()).abs()
            };
            if change <= unit {
                (current, shape) = (candidate, new);
            }
        }
        current
    })
}
