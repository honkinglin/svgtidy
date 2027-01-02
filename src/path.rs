//! Path data: parsing, the geometry of its commands, and writing it in its shortest form.

use crate::math::{atan2, hypot, power_of_ten, sin_cos};
use crate::plugins::convert_transform::Matrix;
use crate::plugins::util::{push_number, round_to, NumberLexer};

/// A path command with absolute coordinates. `H` and `V` are stored as `Line`, `S` and `T` as
/// `Curve` and `Quad` with the control point they imply.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Command {
    Move(f64, f64),
    Line(f64, f64),
    Curve(f64, f64, f64, f64, f64, f64), // x1 y1 x2 y2 x y
    Quad(f64, f64, f64, f64),            // x1 y1 x y
    Arc(f64, f64, f64, bool, bool, f64, f64),
    Close,
}

/// Parses path data, or returns `None` if it has a syntax error.
pub(crate) fn parse_path_data(d: &str) -> Option<Vec<Command>> {
    let mut lexer = NumberLexer::new(d);
    let mut commands = Vec::new();

    // Current point, and the start of the current subpath, where Z returns to.
    let (mut x, mut y) = (0.0, 0.0);
    let (mut start_x, mut start_y) = (0.0, 0.0);
    // The command that further numbers without a letter belong to.
    let mut implied: Option<u8> = None;

    loop {
        lexer.skip_ws_comma();
        let letter = match lexer.peek() {
            None => break,
            Some(c) if c.is_ascii_alphabetic() => {
                lexer.pos += 1;
                c
            }
            Some(_) => implied?,
        };
        if commands.is_empty() && !matches!(letter, b'M' | b'm') {
            return None;
        }

        // Relative coordinates are relative to the point where the command starts.
        let (base_x, base_y) = if letter.is_ascii_lowercase() {
            (x, y)
        } else {
            (0.0, 0.0)
        };
        let command = match letter.to_ascii_uppercase() {
            b'M' => {
                let (px, py) = lexer.read_point(base_x, base_y)?;
                (start_x, start_y) = (px, py);
                Command::Move(px, py)
            }
            b'L' => {
                let (px, py) = lexer.read_point(base_x, base_y)?;
                Command::Line(px, py)
            }
            b'H' => Command::Line(base_x + lexer.read_number()?, y),
            b'V' => Command::Line(x, base_y + lexer.read_number()?),
            b'C' => {
                let (x1, y1) = lexer.read_point(base_x, base_y)?;
                let (x2, y2) = lexer.read_point(base_x, base_y)?;
                let (px, py) = lexer.read_point(base_x, base_y)?;
                Command::Curve(x1, y1, x2, y2, px, py)
            }
            b'S' => {
                let (x2, y2) = lexer.read_point(base_x, base_y)?;
                let (px, py) = lexer.read_point(base_x, base_y)?;
                let (x1, y1) = match commands.last() {
                    Some(Command::Curve(_, _, cx, cy, ..)) => (2.0 * x - cx, 2.0 * y - cy),
                    _ => (x, y),
                };
                Command::Curve(x1, y1, x2, y2, px, py)
            }
            b'Q' => {
                let (x1, y1) = lexer.read_point(base_x, base_y)?;
                let (px, py) = lexer.read_point(base_x, base_y)?;
                Command::Quad(x1, y1, px, py)
            }
            b'T' => {
                let (px, py) = lexer.read_point(base_x, base_y)?;
                let (x1, y1) = match commands.last() {
                    Some(Command::Quad(cx, cy, ..)) => (2.0 * x - cx, 2.0 * y - cy),
                    _ => (x, y),
                };
                Command::Quad(x1, y1, px, py)
            }
            b'A' => {
                let rx = lexer.read_number()?;
                let ry = lexer.read_number()?;
                let rotation = lexer.read_number()?;
                let large_arc = lexer.read_flag()?;
                let sweep = lexer.read_flag()?;
                let (px, py) = lexer.read_point(base_x, base_y)?;
                Command::Arc(rx, ry, rotation, large_arc, sweep, px, py)
            }
            b'Z' => Command::Close,
            _ => return None,
        };

        (x, y) = command.end().unwrap_or((start_x, start_y));
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        commands.push(command);
        implied = match letter {
            b'M' => Some(b'L'),
            b'm' => Some(b'l'),
            b'Z' | b'z' => None,
            other => Some(other),
        };
    }

    Some(commands)
}

impl Command {
    /// The point where the command ends, or `None` for `Close`.
    pub(crate) fn end(&self) -> Option<(f64, f64)> {
        match *self {
            Command::Move(x, y)
            | Command::Line(x, y)
            | Command::Curve(_, _, _, _, x, y)
            | Command::Quad(_, _, x, y)
            | Command::Arc(_, _, _, _, _, x, y) => Some((x, y)),
            Command::Close => None,
        }
    }

    pub(crate) fn rounded(&self, p: usize) -> Command {
        let r = |n: f64| round_to(n, p);
        match *self {
            Command::Move(x, y) => Command::Move(r(x), r(y)),
            Command::Line(x, y) => Command::Line(r(x), r(y)),
            Command::Curve(x1, y1, x2, y2, x, y) => {
                Command::Curve(r(x1), r(y1), r(x2), r(y2), r(x), r(y))
            }
            Command::Quad(x1, y1, x, y) => Command::Quad(r(x1), r(y1), r(x), r(y)),
            Command::Arc(rx, ry, rotation, large_arc, sweep, x, y) => {
                Command::Arc(r(rx), r(ry), r(rotation), large_arc, sweep, r(x), r(y))
            }
            Command::Close => Command::Close,
        }
    }

    /// Every way to write the command when the pen is at `(x, y)`: letter and arguments.
    /// The first of the shortest forms is used, so relative ones come first.
    ///
    /// `S` and `T` are offered if the control point they imply (`smooth`) is at most `tolerance`
    /// away from the real one.
    fn forms(&self, state: &State, tolerance: f64) -> Vec<(char, Vec<f64>)> {
        let State { x, y, smooth, .. } = *state;
        let is_implied = |cx: f64, cy: f64, (ix, iy): (f64, f64)| {
            (cx - ix).abs() <= tolerance && (cy - iy).abs() <= tolerance
        };
        let points = |upper: char, coords: &[f64]| {
            let relative = coords
                .chunks(2)
                .flat_map(|point| [point[0] - x, point[1] - y])
                .collect();
            vec![
                (upper.to_ascii_lowercase(), relative),
                (upper, coords.to_vec()),
            ]
        };
        match *self {
            Command::Move(px, py) => {
                let mut forms = points('M', &[px, py]);
                forms.reverse(); // on a tie, M reads better than m
                forms
            }
            Command::Line(px, py) => {
                let mut forms = Vec::with_capacity(4);
                if py == y {
                    forms.extend([('h', vec![px - x]), ('H', vec![px])]);
                }
                if px == x {
                    forms.extend([('v', vec![py - y]), ('V', vec![py])]);
                }
                forms.extend(points('L', &[px, py]));
                forms
            }
            Command::Curve(x1, y1, x2, y2, px, py) => {
                if is_implied(x1, y1, smooth.curve(x, y)) {
                    points('S', &[x2, y2, px, py])
                } else {
                    points('C', &[x1, y1, x2, y2, px, py])
                }
            }
            Command::Quad(x1, y1, px, py) => {
                if is_implied(x1, y1, smooth.quad(x, y)) {
                    points('T', &[px, py])
                } else {
                    points('Q', &[x1, y1, px, py])
                }
            }
            Command::Arc(rx, ry, rotation, large_arc, sweep, px, py) => {
                let flags = [large_arc, sweep].map(|flag| f64::from(u8::from(flag)));
                let shape = [rx, ry, rotation, flags[0], flags[1]];
                points('A', &[px, py])
                    .into_iter()
                    .map(|(letter, end)| (letter, [&shape[..], &end[..]].concat()))
                    .collect()
            }
            Command::Close => vec![('z', Vec::new())],
        }
    }
}

/// What was written last. Decides whether a number needs a separator in front of it.
#[derive(Clone, Copy, PartialEq)]
enum Last {
    Letter,
    Integer,
    /// A number with a decimal point: a second point starts a new number (`1.5.5`).
    Decimal,
}

/// The last control point written, which `S` and `T` mirror.
#[derive(Clone, Copy)]
enum Smooth {
    None,
    Curve(f64, f64),
    Quad(f64, f64),
}

impl Smooth {
    /// The first control point of an `S` at `(x, y)`.
    fn curve(self, x: f64, y: f64) -> (f64, f64) {
        match self {
            Smooth::Curve(cx, cy) => (2.0 * x - cx, 2.0 * y - cy),
            _ => (x, y),
        }
    }

    /// The control point of a `T` at `(x, y)`.
    fn quad(self, x: f64, y: f64) -> (f64, f64) {
        match self {
            Smooth::Quad(cx, cy) => (2.0 * x - cx, 2.0 * y - cy),
            _ => (x, y),
        }
    }

    /// The state after a command was written with this letter at `(x, y)`.
    fn after(self, command: &Command, letter: char, x: f64, y: f64) -> Smooth {
        match *command {
            Command::Curve(_, _, x2, y2, ..) => Smooth::Curve(x2, y2),
            Command::Quad(x1, y1, ..) => {
                // `T` draws with the mirrored point, not with the one it stands for.
                let is_smooth = letter.eq_ignore_ascii_case(&'t');
                let (cx, cy) = if is_smooth { self.quad(x, y) } else { (x1, y1) };
                Smooth::Quad(cx, cy)
            }
            _ => Smooth::None,
        }
    }
}

/// What the output so far means for the next command.
#[derive(Clone, Copy)]
struct State {
    x: f64,
    y: f64,
    smooth: Smooth,
    /// The command that arguments without a letter would continue.
    implied: Option<char>,
    last: Last,
}

/// Writes commands whose coordinates are already rounded, to at most `p` decimals. `unit` is how
/// far off a mirrored control point may be.
pub(crate) fn stringify(commands: &[Command], p: usize, unit: f64) -> String {
    // Rounding the points moves a mirrored control point by up to two units.
    let tolerance = 2.01 * unit;
    let mut out = String::new();
    let mut state = State {
        x: 0.0,
        y: 0.0,
        smooth: Smooth::None,
        implied: None,
        last: Last::Letter,
    };
    let mut start = (0.0, 0.0);

    for (i, command) in commands.iter().enumerate() {
        // M and m decide whether a following L or l needs a letter, so look one command ahead.
        let next = match (command, commands.get(i + 1)) {
            (Command::Move(..), Some(next @ Command::Line(..))) => Some(next),
            _ => None,
        };
        let (_, letter, text, implied, last) = command
            .forms(&state, tolerance)
            .into_iter()
            .map(|(letter, args)| {
                let (text, implied, last) = write_form(letter, &args, state, p);
                let mut cost = text.len();
                if let (Some(next), Some((x, y))) = (next, command.end()) {
                    let after = State {
                        x,
                        y,
                        smooth: Smooth::None,
                        implied,
                        last,
                    };
                    cost += next
                        .forms(&after, tolerance)
                        .iter()
                        .map(|(letter, args)| write_form(*letter, args, after, p).0.len())
                        .min()
                        .unwrap_or(0);
                }
                (cost, letter, text, implied, last)
            })
            .min_by_key(|(cost, ..)| *cost)
            .expect("every command has at least one form");

        out.push_str(&text);
        if let Command::Move(x, y) = command {
            start = (*x, *y);
        }
        let smooth = state.smooth.after(command, letter, state.x, state.y);
        let (x, y) = command.end().unwrap_or(start);
        state = State {
            x,
            y,
            smooth,
            implied,
            last,
        };
    }

    out
}

/// Writes one form of a command, without its letter if the previous command implies it.
/// Returns the text, the command that further arguments would continue, and what comes last.
fn write_form(letter: char, args: &[f64], state: State, p: usize) -> (String, Option<char>, Last) {
    let mut text = String::new();
    let mut last = state.last;
    if state.implied != Some(letter) {
        text.push(letter);
        last = Last::Letter;
    }
    for arg in args {
        let start = text.len();
        push_number(&mut text, *arg, p, true);
        let number = &text[start..];
        let needs_space = match last {
            Last::Letter => false,
            Last::Integer => !number.starts_with('-'),
            Last::Decimal => !number.starts_with(['-', '.']),
        };
        last = if number.contains('.') {
            Last::Decimal
        } else {
            Last::Integer
        };
        if needs_space {
            text.insert(start, ' ');
        }
    }
    let implied = match letter {
        'M' => Some('L'),
        'm' => Some('l'),
        'z' => None,
        other => Some(other),
    };
    (text, implied, last)
}

/// One unit in the last of `p` decimals.
pub(crate) fn unit(p: usize) -> f64 {
    power_of_ten(-(p.min(300) as i32))
}

/// The center and the radii an arc is drawn with, or `None` if it is drawn as a line or not at
/// all. See https://www.w3.org/TR/SVG2/implnote.html#ArcImplementationNotes.
pub(crate) fn arc_shape(arc: &Command, (x1, y1): (f64, f64)) -> Option<[f64; 4]> {
    let Command::Arc(rx, ry, rotation, large_arc, sweep, x2, y2) = *arc else {
        return None;
    };
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || (x1, y1) == (x2, y2) {
        return None;
    }
    let (sin, cos) = sin_cos(rotation.to_radians());
    let (dx, dy) = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
    let (px, py) = (cos * dx + sin * dy, cos * dy - sin * dx);
    let lambda = (px / rx) * (px / rx) + (py / ry) * (py / ry);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let distance = (1.0 / lambda - 1.0).max(0.0).sqrt();
    let distance = if large_arc == sweep {
        -distance
    } else {
        distance
    };
    let (cx, cy) = (distance * rx * py / ry, -distance * ry * px / rx);
    Some([
        cos * cx - sin * cy + (x1 + x2) / 2.0,
        sin * cx + cos * cy + (y1 + y2) / 2.0,
        rx,
        ry,
    ])
}

/// Points around each subpath: whatever it draws lies within their convex hull.
pub(crate) fn sampled_outline(commands: &[Command]) -> Vec<Vec<(f64, f64)>> {
    let mut outlines: Vec<Vec<(f64, f64)>> = Vec::new();
    let (mut from, mut start) = ((0.0, 0.0), (0.0, 0.0));
    let mut is_open = false;
    for command in commands {
        let end = command.end().unwrap_or(start);
        match *command {
            Command::Move(..) => {
                start = end;
                is_open = false;
                from = end;
                continue;
            }
            Command::Close => {
                is_open = false;
                from = start;
                continue;
            }
            _ => {}
        }
        if !is_open {
            outlines.push(vec![from]);
            is_open = true;
        }
        let Some(points) = outlines.last_mut() else {
            continue;
        };
        match *command {
            Command::Curve(x1, y1, x2, y2, ..) => points.extend([(x1, y1), (x2, y2)]),
            Command::Quad(x1, y1, ..) => points.push((x1, y1)),
            Command::Arc(..) => {
                if let Some([cx, cy, rx, ry]) = arc_shape(command, from) {
                    // A square around the whole ellipse, or for a small arc around that part.
                    let r = rx.max(ry);
                    let half = hypot(end.0 - from.0, end.1 - from.1) / 2.0;
                    let is_small = matches!(command, Command::Arc(_, _, _, false, ..));
                    if is_small && rx == ry && half < r {
                        // The corners of a box around the arc: its ends moved out by its height.
                        let height = r - (r * r - half * half).max(0.0).sqrt();
                        let middle = ((from.0 + end.0) / 2.0, (from.1 + end.1) / 2.0);
                        let (nx, ny) = (middle.0 - cx, middle.1 - cy);
                        let length = hypot(nx, ny);
                        if length > 0.0 {
                            let (dx, dy) = (nx / length * height, ny / length * height);
                            points.push((from.0 + dx, from.1 + dy));
                            points.push((end.0 + dx, end.1 + dy));
                        } else {
                            points.extend(square(cx, cy, r));
                        }
                    } else {
                        points.extend(square(cx, cy, r));
                    }
                }
            }
            _ => {}
        }
        points.push(end);
        from = end;
    }
    outlines
}

fn square(cx: f64, cy: f64, r: f64) -> [(f64, f64); 4] {
    [
        (cx - r, cy - r),
        (cx + r, cy - r),
        (cx + r, cy + r),
        (cx - r, cy + r),
    ]
}

/// The commands as they are drawn with a transform.
pub(crate) fn transformed(commands: &[Command], m: &Matrix) -> Vec<Command> {
    let map = |x: f64, y: f64| (m.a * x + m.c * y + m.e, m.b * x + m.d * y + m.f);
    commands
        .iter()
        .map(|command| match *command {
            Command::Move(x, y) => {
                let (x, y) = map(x, y);
                Command::Move(x, y)
            }
            Command::Line(x, y) => {
                let (x, y) = map(x, y);
                Command::Line(x, y)
            }
            Command::Curve(x1, y1, x2, y2, x, y) => {
                let ((x1, y1), (x2, y2), (x, y)) = (map(x1, y1), map(x2, y2), map(x, y));
                Command::Curve(x1, y1, x2, y2, x, y)
            }
            Command::Quad(x1, y1, x, y) => {
                let ((x1, y1), (x, y)) = (map(x1, y1), map(x, y));
                Command::Quad(x1, y1, x, y)
            }
            Command::Arc(rx, ry, angle, large_arc, sweep, x, y) => {
                let (x, y) = map(x, y);
                let (rx, ry, angle) = transformed_ellipse(rx.abs(), ry.abs(), angle, m);
                // A mirrored arc turns the other way.
                let sweep = sweep != (m.a * m.d - m.b * m.c < 0.0);
                Command::Arc(rx, ry, angle, large_arc, sweep, x, y)
            }
            Command::Close => Command::Close,
        })
        .collect()
}

/// The radii and the angle of an ellipse after a transform: the singular values of the matrix
/// that makes it from the unit circle.
fn transformed_ellipse(rx: f64, ry: f64, angle: f64, m: &Matrix) -> (f64, f64, f64) {
    let (sin, cos) = sin_cos(angle.to_radians());
    let (a, b) = (m.a * cos + m.c * sin, m.b * cos + m.d * sin);
    let (c, d) = (m.c * cos - m.a * sin, m.d * cos - m.b * sin);
    let (a, b, c, d) = (a * rx, b * rx, c * ry, d * ry);

    let (e, f) = ((a + d) / 2.0, (a - d) / 2.0);
    let (g, h) = ((b + c) / 2.0, (b - c) / 2.0);
    let (q, r) = (hypot(e, h), hypot(f, g));
    let (large, small) = (q + r, (q - r).abs());
    // The factors of a transform are rounded, so a circle may not stay an exact one.
    if large - small <= 1e-4 * large {
        let r = (large + small) / 2.0;
        return (r, r, 0.0);
    }
    let mut angle = ((atan2(h, e) + atan2(g, f)) / 2.0).to_degrees();
    if angle > 90.0 {
        angle -= 180.0;
    } else if angle <= -90.0 {
        angle += 180.0;
    }
    if (angle.abs() - 90.0).abs() < 1e-6 {
        (small, large, 0.0)
    } else {
        (large, small, angle)
    }
}
