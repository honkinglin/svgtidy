//! Math functions that give the same result everywhere. Those of the standard library come from the
//! operating system and can differ in the last digit, which is enough for another choice between
//! two ways to write a path. The output should not depend on where svgtidy runs, for example for
//! `--check` in CI.

pub use libm::{atan2, log10, tan};

pub fn hypot(x: f64, y: f64) -> f64 {
    let result = (x * x + y * y).sqrt();
    if result.is_normal() {
        result
    } else {
        // The squares are too large or too small.
        libm::hypot(x, y)
    }
}

pub fn sin_cos(angle: f64) -> (f64, f64) {
    libm::sincos(angle)
}

/// 10 to the power of `exponent`.
pub fn power_of_ten(exponent: i32) -> f64 {
    const EXACT: [f64; 16] = [
        1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15,
    ];
    match EXACT.get(exponent.unsigned_abs() as usize) {
        Some(power) if exponent >= 0 => *power,
        Some(power) => 1.0 / power,
        None => libm::pow(10.0, f64::from(exponent)),
    }
}
