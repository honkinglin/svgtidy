use crate::plugins::util::{extra_decimals, format_number, round_to, NumberLexer, Scales};
use crate::plugins::Plugin;
use crate::tree::{Document, Node};

pub struct ConvertPathData {
    pub float_precision: usize,
    pub leading_zero: bool,
    // Add more opts as needed
}

impl Default for ConvertPathData {
    fn default() -> Self {
        Self {
            float_precision: 3,
            leading_zero: true,
        }
    }
}

impl Plugin for ConvertPathData {
    fn apply(&self, doc: &mut Document) {
        let scales = Scales::collect(&doc.root);
        process_paths(&mut doc.root, self, &scales, 1.0);
    }
}

fn process_paths(nodes: &mut Vec<Node>, opts: &ConvertPathData, scales: &Scales, parent: f64) {
    for node in nodes {
        if let Node::Element(elem) = node {
            let scale = scales.of(elem, parent);
            if elem.name == "path" {
                let opts = &ConvertPathData {
                    float_precision: opts.float_precision + extra_decimals(scale),
                    leading_zero: opts.leading_zero,
                };
                if let Some(d) = elem.attributes.get_mut("d") {
                    let new_d = optimize_path_data(d, opts);
                    *d = new_d;
                }
            }
            process_paths(&mut elem.children, opts, scales, scale);
        }
    }
}

/// Rewrites path data in its shortest form. Data with a syntax error is returned unchanged:
/// browsers draw such a path up to the error, which is not worth imitating.
fn optimize_path_data(d: &str, opts: &ConvertPathData) -> String {
    match parse_path_data(d) {
        Some(commands) => {
            let p = opts.float_precision;
            // Some arcs need more decimals than the rest, see `rounded_arc`.
            let commands = (p..p + MAX_EXTRA_PRECISION)
                .find_map(|p| Some((round_commands(&commands, p, opts.float_precision)?, p)))
                .unwrap_or_else(|| (commands, 15));
            let optimized = stringify(&commands.0, commands.1);
            if optimized.len() <= d.len() {
                optimized
            } else {
                d.to_string()
            }
        }
        None => d.to_string(),
    }
}

/// How many more decimals than asked for a path with a delicate arc may get.
const MAX_EXTRA_PRECISION: usize = 5;

/// Rounds all coordinates to `p` decimals. Relative coordinates are computed from the rounded
/// ones later, so rounding errors do not add up along the path.
///
/// Returns `None` if this would visibly move an arc, by more than about ten units in the last of
/// `target` decimals.
fn round_commands(commands: &[Command], p: usize, target: usize) -> Option<Vec<Command>> {
    let tolerance = 10f64.powi(1 - target.min(300) as i32);
    let mut rounded = Vec::with_capacity(commands.len());
    // The current point and the start of the subpath, exact and rounded.
    let (mut from, mut rounded_from) = ((0.0, 0.0), (0.0, 0.0));
    let (mut start, mut rounded_start) = (from, rounded_from);
    for command in commands {
        let new = match command {
            Command::Arc(..) => rounded_arc(command, from, rounded_from, p, tolerance)?,
            _ => command.rounded(p),
        };
        from = command.end().unwrap_or(start);
        rounded_from = new.end().unwrap_or(rounded_start);
        if let Command::Move(..) = command {
            (start, rounded_start) = (from, rounded_from);
        }
        rounded.push(new);
    }
    Some(rounded)
}

/// Rounds an arc, or returns `None` if `p` decimals are not enough for it.
///
/// The center of an arc is not stored but follows from its end points and radii. In a half circle
/// or an almost closed circle, a tiny change of those moves the center a lot. Rounding a radius
/// down instead of to the nearest number often avoids that, because a radius that is too short
/// for a half circle is scaled up to fit.
fn rounded_arc(
    arc: &Command,
    from: (f64, f64),
    rounded_from: (f64, f64),
    p: usize,
    tolerance: f64,
) -> Option<Command> {
    let Command::Arc(rx, ry, rotation, large_arc, sweep, ..) = *arc else {
        return None;
    };
    let nearest = arc.rounded(p);
    let Some(exact) = arc_shape(arc, from) else {
        return Some(nearest); // drawn as a line
    };
    let error = |candidate: &Command| match arc_shape(candidate, rounded_from) {
        Some(shape) => (0..shape.len())
            .map(|i| (shape[i] - exact[i]).abs())
            .fold(0.0, f64::max),
        None => f64::INFINITY,
    };
    if error(&nearest) <= tolerance {
        return Some(nearest);
    }

    let (x, y) = nearest.end()?;
    let unit = 10f64.powi(-(p.min(300) as i32));
    let down = |r: f64| {
        let rounded = round_to(r, p);
        if rounded > r {
            round_to(rounded - unit, p)
        } else {
            rounded
        }
    };
    let rotation = round_to(rotation, p);
    let shorter = Command::Arc(down(rx), down(ry), rotation, large_arc, sweep, x, y);
    (error(&shorter) <= tolerance).then_some(shorter)
}

/// The center and the radii an arc is drawn with, or `None` if it is drawn as a line or not at
/// all. See https://www.w3.org/TR/SVG2/implnote.html#ArcImplementationNotes.
fn arc_shape(arc: &Command, (x1, y1): (f64, f64)) -> Option<[f64; 4]> {
    let Command::Arc(rx, ry, rotation, large_arc, sweep, x2, y2) = *arc else {
        return None;
    };
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || (x1, y1) == (x2, y2) {
        return None;
    }
    let (sin, cos) = rotation.to_radians().sin_cos();
    let (dx, dy) = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
    let (px, py) = (cos * dx + sin * dy, cos * dy - sin * dx);
    let lambda = (px / rx).powi(2) + (py / ry).powi(2);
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

/// A path command with absolute coordinates. `H` and `V` are stored as `Line`.
#[derive(Debug, Clone, PartialEq)]
enum Command {
    Move(f64, f64),
    Line(f64, f64),
    Curve(f64, f64, f64, f64, f64, f64), // x1 y1 x2 y2 x y
    SmoothCurve(f64, f64, f64, f64),     // x2 y2 x y
    Quad(f64, f64, f64, f64),            // x1 y1 x y
    SmoothQuad(f64, f64),                // x y
    Arc(f64, f64, f64, bool, bool, f64, f64),
    Close,
}

/// Parses path data, or returns `None` if it has a syntax error.
fn parse_path_data(d: &str) -> Option<Vec<Command>> {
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
                Command::SmoothCurve(x2, y2, px, py)
            }
            b'Q' => {
                let (x1, y1) = lexer.read_point(base_x, base_y)?;
                let (px, py) = lexer.read_point(base_x, base_y)?;
                Command::Quad(x1, y1, px, py)
            }
            b'T' => {
                let (px, py) = lexer.read_point(base_x, base_y)?;
                Command::SmoothQuad(px, py)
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
    fn end(&self) -> Option<(f64, f64)> {
        match *self {
            Command::Move(x, y)
            | Command::Line(x, y)
            | Command::Curve(_, _, _, _, x, y)
            | Command::SmoothCurve(_, _, x, y)
            | Command::Quad(_, _, x, y)
            | Command::SmoothQuad(x, y)
            | Command::Arc(_, _, _, _, _, x, y) => Some((x, y)),
            Command::Close => None,
        }
    }

    fn rounded(&self, p: usize) -> Command {
        let r = |n: f64| round_to(n, p);
        match *self {
            Command::Move(x, y) => Command::Move(r(x), r(y)),
            Command::Line(x, y) => Command::Line(r(x), r(y)),
            Command::Curve(x1, y1, x2, y2, x, y) => {
                Command::Curve(r(x1), r(y1), r(x2), r(y2), r(x), r(y))
            }
            Command::SmoothCurve(x2, y2, x, y) => Command::SmoothCurve(r(x2), r(y2), r(x), r(y)),
            Command::Quad(x1, y1, x, y) => Command::Quad(r(x1), r(y1), r(x), r(y)),
            Command::SmoothQuad(x, y) => Command::SmoothQuad(r(x), r(y)),
            Command::Arc(rx, ry, rotation, large_arc, sweep, x, y) => {
                Command::Arc(r(rx), r(ry), r(rotation), large_arc, sweep, r(x), r(y))
            }
            Command::Close => Command::Close,
        }
    }

    /// Every way to write the command when the pen is at `(x, y)`: letter and arguments.
    /// The first of the shortest forms is used, so relative ones come first.
    fn forms(&self, x: f64, y: f64) -> Vec<(char, Vec<f64>)> {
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
            Command::Curve(x1, y1, x2, y2, px, py) => points('C', &[x1, y1, x2, y2, px, py]),
            Command::SmoothCurve(x2, y2, px, py) => points('S', &[x2, y2, px, py]),
            Command::Quad(x1, y1, px, py) => points('Q', &[x1, y1, px, py]),
            Command::SmoothQuad(px, py) => points('T', &[px, py]),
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

/// What the output so far means for the next command.
#[derive(Clone, Copy)]
struct State {
    x: f64,
    y: f64,
    /// The command that arguments without a letter would continue.
    implied: Option<char>,
    last: Last,
}

/// Writes commands whose coordinates are already rounded to `p` decimals.
fn stringify(commands: &[Command], p: usize) -> String {
    let mut out = String::new();
    let mut state = State {
        x: 0.0,
        y: 0.0,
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
        let (_, text, implied, last) = command
            .forms(state.x, state.y)
            .into_iter()
            .map(|(letter, args)| {
                let (text, implied, last) = write_form(letter, &args, state, p);
                let mut cost = text.len();
                if let (Some(next), Some((x, y))) = (next, command.end()) {
                    let after = State {
                        x,
                        y,
                        implied,
                        last,
                    };
                    cost += next
                        .forms(x, y)
                        .iter()
                        .map(|(letter, args)| write_form(*letter, args, after, p).0.len())
                        .min()
                        .unwrap_or(0);
                }
                (cost, text, implied, last)
            })
            .min_by_key(|(cost, ..)| *cost)
            .expect("every command has at least one form");

        out.push_str(&text);
        if let Command::Move(x, y) = command {
            start = (*x, *y);
        }
        let (x, y) = command.end().unwrap_or(start);
        state = State {
            x,
            y,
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
        let number = format_number(*arg, p, true);
        let needs_space = match last {
            Last::Letter => false,
            Last::Integer => !number.starts_with('-'),
            Last::Decimal => !number.starts_with(['-', '.']),
        };
        if needs_space {
            text.push(' ');
        }
        last = if number.contains('.') {
            Last::Decimal
        } else {
            Last::Integer
        };
        text.push_str(&number);
    }
    let implied = match letter {
        'M' => Some('L'),
        'm' => Some('l'),
        'z' => None,
        other => Some(other),
    };
    (text, implied, last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_optimize_line_rel() {
        // M 10 10 L 11 11
        // L 11 11 (7 chars)
        // l 1 1 (5 chars) -> Wins
        let input = "M 10 10 L 11 11";
        let out = optimize_path_data(input, &ConvertPathData::default());
        assert_eq!(out, "M10 10l1 1");
    }

    #[test]
    fn test_optimize_line_hz() {
        // M 10 10 L 20 10
        // L 20 10 (7)
        // l 10 0 (6)
        // H 20 / h 10 are both 3 chars, prefer relative on ties.
        let input = "M 10 10 L 20 10";
        let out = optimize_path_data(input, &ConvertPathData::default());
        assert_eq!(out, "M10 10h10");
    }

    #[test]
    fn test_optimize_line_run_after_move() {
        let input = "M2 2L10 10L18 2";
        let out = optimize_path_data(input, &ConvertPathData::default());
        assert_eq!(out, "M2 2l8 8 8-8");
    }

    #[test]
    fn test_optimize_arc() {
        // Circle path from convert_shape_to_path
        let input = "M0 50A50 50 0 1 0 100 50A50 50 0 1 0 0 50z";
        let out = optimize_path_data(input, &ConvertPathData::default());
        println!("Optimized Arc: '{}'", out);
        // Should not lose the arcs!
        assert!(
            out.contains("A") || out.contains("a"),
            "Output was: {}",
            out
        );
    }

    fn optimize(d: &str) -> String {
        optimize_path_data(d, &ConvertPathData::default())
    }

    #[test]
    fn test_implicit_lineto_after_moveto() {
        // Extra pairs after M/m are line segments, not moves.
        assert_eq!(optimize("M10 10 20 20 30 10"), "M10 10l10 10 10-10");
        assert_eq!(optimize("m10 10 5 5 5 -5"), "M10 10l5 5 5-5");
    }

    #[test]
    fn test_close_returns_to_subpath_start() {
        // After z the pen is back at (10, 10), so m5 5 lands on (15, 15).
        assert_eq!(optimize("M10 10 l5 0 z m5 5 l1 1"), "M10 10h5zm5 5 1 1");
        assert_eq!(optimize("M10 10 l5 0 z M15 15 l1 1"), "M10 10h5zm5 5 1 1");
    }

    #[test]
    fn test_repeated_commands_drop_the_letter() {
        assert_eq!(
            optimize("M0 0c1 1 2 2 3 3c1 1 2 2 9 7"),
            "M0 0c1 1 2 2 3 3 1 1 2 2 9 7"
        );
        assert_eq!(optimize("M0 0h1v1h.5h.5"), "M0 0h1v1h.5.5");
        assert_eq!(optimize("M0 0zzm1 1"), "M0 0zzM1 1");
    }

    #[test]
    fn test_syntax_errors_keep_the_path() {
        // The first of these used to hang.
        for d in [
            "M0 0h1z5 5",
            "M0 0L1 1#",
            "M0 0L1",
            "M0 0L1 foo",
            "L1 1",
            "5 5",
            "none",
            "M0 0\u{a0}L1 1",
            "M0 0L1e999 1",
        ] {
            assert_eq!(optimize(d), d);
        }
    }

    #[test]
    fn test_rounding_errors_do_not_add_up() {
        // 1000 steps of 0.0014 end at 1.4; rounding each step alone would end at 1.
        let d = format!("M0 0{}", "l.0014 1".repeat(1000));
        let Some(commands) = parse_path_data(&optimize(&d)) else {
            panic!("invalid output");
        };
        let (x, _) = commands.last().unwrap().end().unwrap();
        assert!((x - 1.4).abs() < 0.001, "ends at {x}");
    }

    #[test]
    fn test_output_is_idempotent() {
        for d in [
            "M10 10 20 20 30 10",
            "M10 10 l5 0 z m5 5 l1 1",
            "M0 0L10 0L10 10Z L 5 5",
            "M1e-5 2E2L-.5-.5 1.5e2 3e-2Z",
            "M0 0C1 1 2 2 3 3S5 5 6 6Q7 7 8 8T9 9A1 1 0 0 1 10 10",
        ] {
            let once = optimize(d);
            assert_eq!(optimize(&once), once, "not idempotent for {d}");
        }
    }
}
