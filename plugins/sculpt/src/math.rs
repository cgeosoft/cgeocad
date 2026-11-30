//! Vectors and functions that give the same bits on all targets.
//!
//! The `sin`, `cos`, `exp` and `ln` of the standard library can differ in the last bit between systems and
//! WebAssembly. A step must give the same mesh in the app and in the module, so the plugin uses these
//! polynomials. `sqrt` and `floor` are exact in IEEE 754 and come from the standard library.

/// A point or a direction.
pub type V3 = [f64; 3];

/// `a + b`.
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// `a - b`.
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// `a * k`.
pub fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// The dot product.
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The cross product.
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The length.
pub fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// `a` with the length 1, or zero when `a` is zero.
pub fn unit(a: V3) -> V3 {
    let l = len(a);
    if l > 0.0 { mul(a, 1.0 / l) } else { [0.0; 3] }
}

/// The point between `a` and `b`: `a` for `t = 0`, `b` for `t = 1`.
pub fn lerp(a: V3, b: V3, t: f64) -> V3 {
    add(a, mul(sub(b, a), t))
}

/// 0 below `0`, 1 above `1`, and a smooth curve between them.
pub fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

const PI: f64 = std::f64::consts::PI;
const FRAC_PI_2: f64 = std::f64::consts::FRAC_PI_2;
const LN_2: f64 = std::f64::consts::LN_2;

/// Sine and cosine of `x` in radians.
pub fn sin_cos(x: f64) -> (f64, f64) {
    if !x.is_finite() {
        return (f64::NAN, f64::NAN);
    }
    // Quadrant of x, and a rest in [-pi/4, pi/4]. pi/2 in three parts of 33 bits (as in fdlibm): the products
    // with k are exact for |k| below 2^20.
    let k = (x / FRAC_PI_2 + 0.5).floor();
    const P1: f64 = 1.570_796_326_734_125_6;
    const P2: f64 = 6.077_100_506_303_966e-11;
    const P3: f64 = 2.022_266_248_795_950_6e-21;
    let r = ((x - k * P1) - k * P2) - k * P3;
    let r2 = r * r;
    // Taylor series to the power 19 (sine) and 18 (cosine): the error is below 1e-18 for |r| <= pi/4. The first
    // turn of the loop only sets the start value.
    let mut s = 0.0;
    let mut c = 0.0;
    for n in (1..=10).rev() {
        let n = n as f64;
        s = 1.0 - s * r2 / ((2.0 * n) * (2.0 * n + 1.0));
        c = 1.0 - c * r2 / ((2.0 * n - 1.0) * (2.0 * n));
    }
    let s = s * r;
    match (k as i64).rem_euclid(4) {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

/// The angle in degrees as radians.
pub fn radians(deg: f64) -> f64 {
    deg * (PI / 180.0)
}

/// `e` to the power `x`.
pub fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 709.0 {
        return f64::INFINITY;
    }
    if x < -745.0 {
        return 0.0;
    }
    let k = (x / LN_2 + 0.5).floor();
    let r = x - k * LN_2;
    let mut sum = 1.0;
    for n in (1..=20).rev() {
        sum = 1.0 + sum * r / n as f64;
    }
    sum * pow2(k as i32)
}

/// 2 to the power `k`, also for the small numbers below the normal range.
fn pow2(k: i32) -> f64 {
    if k > 1023 {
        f64::INFINITY
    } else if k >= -1022 {
        f64::from_bits(((k + 1023) as u64) << 52)
    } else if k < -1074 {
        0.0
    } else {
        pow2(k + 64) * pow2(-64)
    }
}

/// The natural logarithm. `NaN` for a negative number.
pub fn ln(x: f64) -> f64 {
    if x.is_nan() || x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return f64::NEG_INFINITY;
    }
    if x.is_infinite() {
        return x;
    }
    let mut m = x;
    let mut e = 0i32;
    while m >= 2.0 {
        m *= 0.5;
        e += 1;
    }
    while m < 1.0 {
        m *= 2.0;
        e -= 1;
    }
    if m > std::f64::consts::SQRT_2 {
        m *= 0.5;
        e += 1;
    }
    // ln(m) = 2 atanh(s) with s = (m - 1) / (m + 1), |s| <= 0.172.
    let s = (m - 1.0) / (m + 1.0);
    let s2 = s * s;
    let mut sum = 0.0;
    for n in (0..=20).rev() {
        sum = 1.0 / (2 * n + 1) as f64 + sum * s2;
    }
    2.0 * s * sum + e as f64 * LN_2
}

/// `x` to the power `y`. Integer powers are exact products.
pub fn pow(x: f64, y: f64) -> f64 {
    if y == y.floor() && y.abs() <= 64.0 {
        let mut out = 1.0;
        for _ in 0..(y.abs() as u32) {
            out *= x;
        }
        return if y < 0.0 { 1.0 / out } else { out };
    }
    if x < 0.0 {
        return f64::NAN;
    }
    if x == 0.0 {
        return if y > 0.0 { 0.0 } else { f64::INFINITY };
    }
    exp(y * ln(x))
}
