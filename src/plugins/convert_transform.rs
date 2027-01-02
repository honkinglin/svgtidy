use crate::math::{atan2, hypot, log10, sin_cos, tan};
use crate::plugins::util::{extra_decimals, round_to, NumberLexer, Scales};
use crate::plugins::Plugin;
use crate::tree::{Document, Node};
use std::f64::consts::PI;

pub struct ConvertTransform {
    pub float_precision: usize,
    pub deg_precision: usize,
}

impl Default for ConvertTransform {
    fn default() -> Self {
        Self {
            float_precision: 3,
            deg_precision: 3,
        }
    }
}

impl ConvertTransform {
    /// Decimals for one column of the scale and skew parts of a matrix. They are multiplied with
    /// coordinates, so an error in them grows with the size of the drawing: small factors get as
    /// many significant digits as large ones, and never become 0.
    ///
    /// `coordinate` is a coordinate that they are likely to be multiplied with.
    fn linear_precision(&self, x: f64, y: f64, coordinate: f64) -> usize {
        // The error should not be much larger than that of the offsets.
        let magnitude = if coordinate.is_finite() && coordinate >= 1.0 {
            log10(coordinate) as usize
        } else {
            0
        };
        let decimals = self.float_precision + magnitude.clamp(2, 6);
        let largest = x.abs().max(y.abs());
        if largest == 0.0 || !largest.is_finite() {
            return decimals;
        }
        let significant_digits = decimals.max(4) as i32;
        let needed = significant_digits - 1 - log10(largest).floor() as i32;
        decimals.max(needed.max(0) as usize)
    }
}

impl Plugin for ConvertTransform {
    fn apply(&self, doc: &mut Document) {
        let scales = Scales::collect(&doc.root);
        process_transforms(&mut doc.root, self, &scales, 1.0);
    }
}

fn process_transforms(
    nodes: &mut Vec<Node>,
    opts: &ConvertTransform,
    scales: &Scales,
    parent: f64,
) {
    for node in nodes {
        if let Node::Element(elem) = node {
            let scale = scales.of(elem, parent);
            if let Some(t) = elem.attributes.get_mut("transform") {
                // Offsets are only magnified by the transforms further out.
                let opts = &ConvertTransform {
                    float_precision: opts.float_precision + extra_decimals(parent),
                    deg_precision: opts.deg_precision,
                };
                let new_t = optimize_transform(t, opts);
                if new_t.is_empty() {
                    elem.attributes.shift_remove("transform"); // Remove if identity/empty
                } else {
                    *t = new_t;
                }
            }
            process_transforms(&mut elem.children, opts, scales, scale);
        }
    }
}

// 2D Affine Matrix
// [ a c e ]
// [ b d f ]
// [ 0 0 1 ]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Matrix {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Matrix {
    fn identity() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }

    /// The point that ends up at the origin. Large offsets usually bring a drawing back that is
    /// far away from the origin, so this tells how large the coordinates in it are.
    fn point_at_origin(&self) -> (f64, f64) {
        let det = self.a * self.d - self.b * self.c;
        (
            (self.c * self.f - self.d * self.e) / det,
            (self.b * self.e - self.a * self.f) / det,
        )
    }

    fn multiply(&self, other: &Matrix) -> Matrix {
        // Self * Other (Order depends on pre/post mult convention. SVG is post-mult: P' = M * P)
        Matrix {
            a: self.a * other.a + self.c * other.b,
            b: self.b * other.a + self.d * other.b,
            c: self.a * other.c + self.c * other.d,
            d: self.b * other.c + self.d * other.d,
            e: self.a * other.e + self.c * other.f + self.e,
            f: self.b * other.e + self.d * other.f + self.f,
        }
    }
}

fn optimize_transform(transform_str: &str, opts: &ConvertTransform) -> String {
    // A list with an error is ignored as a whole: leave it as it is.
    let Some(optimized) = optimize_transform_combined(transform_str, opts) else {
        return transform_str.to_string();
    };
    if optimized.is_empty() {
        return optimized;
    }

    // Combining into one matrix is not always shorter (`rotate(30 5 5)` would become a
    // six-number matrix), so keep the original, minified, when it wins.
    let original = minify_transform_list(transform_str);
    if original.len() <= optimized.len() {
        original
    } else {
        optimized
    }
}

/// Minifies a transform list without changing its meaning: collapses whitespace and commas and
/// drops the spaces around parentheses.
fn minify_transform_list(transform_str: &str) -> String {
    let mut out = String::with_capacity(transform_str.len());
    let mut pending_space = false;
    for c in transform_str.trim().chars() {
        if c.is_whitespace() || c == ',' {
            pending_space = true;
            continue;
        }
        if pending_space {
            let prev = out.chars().last();
            if !matches!(prev, Some('(') | Some(')') | None) && c != ')' && c != '(' {
                out.push(' ');
            }
            pending_space = false;
        }
        out.push(c);
    }
    out
}

/// A pure rotation, `rotate(angle)` or `rotate(angle cx cy)`, if the matrix is one.
fn rotation_string(m: &Matrix, opts: &ConvertTransform) -> Option<String> {
    let is_rotation =
        is_approx(m.a, m.d) && is_approx(m.b, -m.c) && (m.a * m.a + m.b * m.b - 1.0).abs() < 1e-9;
    if !is_rotation {
        return None;
    }

    let (sin, cos) = (m.b, m.a);
    let angle = format_num(atan2(m.b, m.a) * 180.0 / PI, opts.deg_precision);
    if is_approx(m.e, 0.0) && is_approx(m.f, 0.0) {
        return Some(format!("rotate({})", angle));
    }

    // Rotation about (cx, cy): e = cx(1 - cos) + cy sin, f = cy(1 - cos) - cx sin.
    let det = 2.0 - 2.0 * cos;
    if det.abs() < 1e-12 {
        return None;
    }
    let cx = ((1.0 - cos) * m.e - sin * m.f) / det;
    let cy = (sin * m.e + (1.0 - cos) * m.f) / det;
    Some(format!(
        "rotate({} {} {})",
        angle,
        format_num(cx, opts.float_precision),
        format_num(cy, opts.float_precision)
    ))
}

fn optimize_transform_combined(transform_str: &str, opts: &ConvertTransform) -> Option<String> {
    // 1. Parse into list of matrices
    let matrices = parse_transform(transform_str)?;
    if matrices.is_empty() {
        return Some(String::new());
    }

    // 2. Multiply all into one
    let mut combined = Matrix::identity();
    for m in matrices {
        combined = combined.multiply(&m);
    }

    // 3. Decompose / Stringify
    // Classify what will be written: rounding can turn the matrix into a simpler one.
    let exact = combined;
    let (x, y) = exact.point_at_origin();
    let p1 = opts.linear_precision(exact.a, exact.b, x.abs());
    let p2 = opts.linear_precision(exact.c, exact.d, y.abs());
    let offset = |n| round_to(n, opts.float_precision);
    let combined = Matrix {
        a: round_to(exact.a, p1),
        b: round_to(exact.b, p1),
        c: round_to(exact.c, p2),
        d: round_to(exact.d, p2),
        e: offset(exact.e),
        f: offset(exact.f),
    };
    if is_identity(&combined) {
        return Some(String::new());
    }

    // Check for simple cases to stringify compactly
    // 1. Translate only (a=1, d=1, b=0, c=0)
    if is_approx(combined.a, 1.0)
        && is_approx(combined.d, 1.0)
        && is_approx(combined.b, 0.0)
        && is_approx(combined.c, 0.0)
    {
        return Some(format!(
            "translate({} {})",
            format_num(combined.e, opts.float_precision),
            format_num(combined.f, opts.float_precision)
        ));
    }

    // 2. Scale only (b=0, c=0, e=0, f=0)
    if is_approx(combined.b, 0.0)
        && is_approx(combined.c, 0.0)
        && is_approx(combined.e, 0.0)
        && is_approx(combined.f, 0.0)
    {
        if combined.a == combined.d {
            return Some(format!("scale({})", format_num(combined.a, p1)));
        }
        return Some(format!(
            "scale({} {})",
            format_num(combined.a, p1),
            format_num(combined.d, p2)
        ));
    }

    let matrix = format!(
        "matrix({} {} {} {} {} {})",
        format_num(combined.a, p1),
        format_num(combined.b, p1),
        format_num(combined.c, p2),
        format_num(combined.d, p2),
        format_num(combined.e, opts.float_precision),
        format_num(combined.f, opts.float_precision)
    );

    // A rotation is usually shorter, and keeps the angle exact rather than rounding sin/cos.
    Some(match rotation_string(&exact, opts) {
        Some(rotate) if rotate.len() <= matrix.len() => rotate,
        _ => matrix,
    })
}

fn is_approx(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-10
}

fn is_identity(m: &Matrix) -> bool {
    is_approx(m.a, 1.0)
        && is_approx(m.b, 0.0)
        && is_approx(m.c, 0.0)
        && is_approx(m.d, 1.0)
        && is_approx(m.e, 0.0)
        && is_approx(m.f, 0.0)
}

fn format_num(n: f64, p: usize) -> String {
    crate::plugins::util::format_number(n, p, true)
}

/// How much a transform list magnifies at most; 1 if it is invalid and has no effect.
pub(crate) fn transform_scale(transform: &str) -> f64 {
    let Some(m) = transform_matrix(transform) else {
        return 1.0;
    };
    hypot(m.a, m.b).max(hypot(m.c, m.d))
}

/// A transform list as one matrix, or `None` if it has a syntax error.
pub(crate) fn transform_matrix(transform: &str) -> Option<Matrix> {
    let matrices = parse_transform(transform)?;
    Some(
        matrices
            .iter()
            .fold(Matrix::identity(), |combined, m| combined.multiply(m)),
    )
}

/// Parses a transform list, or returns `None` if it has a syntax error.
fn parse_transform(s: &str) -> Option<Vec<Matrix>> {
    let mut matrices = Vec::new();
    let mut lexer = NumberLexer::new(s);

    loop {
        lexer.skip_ws_comma();
        if lexer.peek().is_none() {
            return Some(matrices);
        }

        let rest = &s[lexer.pos..];
        let open = rest.find('(')?;
        let name = rest[..open].trim();
        lexer.pos += open + 1;

        let mut args = Vec::new();
        loop {
            lexer.skip_ws_comma();
            if lexer.peek()? == b')' {
                lexer.pos += 1;
                break;
            }
            args.push(lexer.read_number()?);
        }
        let valid = match name {
            "translate" | "scale" => matches!(args.len(), 1 | 2),
            "rotate" => matches!(args.len(), 1 | 3),
            "skewX" | "skewY" => args.len() == 1,
            "matrix" => args.len() == 6,
            _ => false,
        };
        if !valid {
            return None;
        }

        match name {
            "translate" => {
                let tx = *args.get(0).unwrap_or(&0.0);
                let ty = *args.get(1).unwrap_or(&0.0);
                matrices.push(Matrix {
                    a: 1.0,
                    b: 0.0,
                    c: 0.0,
                    d: 1.0,
                    e: tx,
                    f: ty,
                });
            }
            "scale" => {
                let sx = *args.get(0).unwrap_or(&1.0);
                let sy = *args.get(1).unwrap_or(&sx); // if 1 arg, scale(s, s)
                matrices.push(Matrix {
                    a: sx,
                    b: 0.0,
                    c: 0.0,
                    d: sy,
                    e: 0.0,
                    f: 0.0,
                });
            }
            "rotate" => {
                let angle = *args.get(0).unwrap_or(&0.0);
                // cx, cy optional
                let cx = *args.get(1).unwrap_or(&0.0);
                let cy = *args.get(2).unwrap_or(&0.0);

                let rad = angle * PI / 180.0;
                let (s, c) = sin_cos(rad);

                // define rotate(a, cx, cy) as translate(cx, cy) rotate(a) translate(-cx, -cy)
                let mut m = Matrix::identity();
                if cx != 0.0 || cy != 0.0 {
                    m = m.multiply(&Matrix {
                        a: 1.0,
                        b: 0.0,
                        c: 0.0,
                        d: 1.0,
                        e: cx,
                        f: cy,
                    });
                }
                m = m.multiply(&Matrix {
                    a: c,
                    b: s,
                    c: -s,
                    d: c,
                    e: 0.0,
                    f: 0.0,
                });
                if cx != 0.0 || cy != 0.0 {
                    m = m.multiply(&Matrix {
                        a: 1.0,
                        b: 0.0,
                        c: 0.0,
                        d: 1.0,
                        e: -cx,
                        f: -cy,
                    });
                }
                matrices.push(m);
            }
            "skewX" => {
                let a = *args.get(0).unwrap_or(&0.0);
                let rad = a * PI / 180.0;
                matrices.push(Matrix {
                    a: 1.0,
                    b: 0.0,
                    c: tan(rad),
                    d: 1.0,
                    e: 0.0,
                    f: 0.0,
                });
            }
            "skewY" => {
                let a = *args.get(0).unwrap_or(&0.0);
                let rad = a * PI / 180.0;
                matrices.push(Matrix {
                    a: 1.0,
                    b: tan(rad),
                    c: 0.0,
                    d: 1.0,
                    e: 0.0,
                    f: 0.0,
                });
            }
            "matrix" => {
                matrices.push(Matrix {
                    a: args[0],
                    b: args[1],
                    c: args[2],
                    d: args[3],
                    e: args[4],
                    f: args[5],
                });
            }
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_large_coordinates_keep_more_decimals() {
        let opts = ConvertTransform::default();
        let output = |transform| optimize_transform(transform, &opts);
        // Layers of Inkscape files: the drawing is around (1625, 2450).
        assert_eq!(
            output("matrix(0.26458333,0,0,0.26458333,-429.99512,-648.19612)"),
            "matrix(.264583 0 0 .264583 -429.995 -648.196)"
        );
        assert_eq!(
            output("matrix(0.26458333,0,0,0.26458333,-4.29512,-6.19612)"),
            "matrix(.26458 0 0 .26458 -4.295 -6.196)"
        );
    }

    #[test]
    fn test_translate_merge() {
        // translate(10) translate(20) -> translate(30 0)
        let input = "translate(10) translate(20)";
        let opts = ConvertTransform::default();
        let out = optimize_transform(input, &opts);

        // translate(30 0) vs translate(30).
        assert!(out.contains("translate(30 0)"));
    }

    #[test]
    fn test_scale_merge() {
        let input = "scale(2) scale(3)";
        let opts = ConvertTransform::default();
        let out = optimize_transform(input, &opts);
        // 2*3 = 6
        assert!(out.contains("scale(6)"));
    }

    #[test]
    fn test_identity() {
        let input = "translate(0) scale(1)";
        let opts = ConvertTransform::default();
        let out = optimize_transform(input, &opts);
        assert_eq!(out, "");
    }

    fn optimize(t: &str) -> String {
        optimize_transform(t, &ConvertTransform::default())
    }

    #[test]
    fn test_never_longer_than_original() {
        assert_eq!(optimize("rotate(30, 5, 5)"), "rotate(30 5 5)");
        assert_eq!(
            optimize(" translate(10, 10)  skewX(5) "),
            "translate(10 10)skewX(5)"
        );
    }

    #[test]
    fn test_combined_rotation_is_written_as_rotate() {
        assert_eq!(optimize("rotate(10) rotate(20)"), "rotate(30)");
        assert_eq!(
            optimize("translate(5 5) rotate(90) translate(-5 -5)"),
            "rotate(90 5 5)"
        );
    }
}
