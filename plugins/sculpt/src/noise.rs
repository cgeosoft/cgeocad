//! Gradient noise in 3D (the improved noise of Ken Perlin, 2002) with a seed, and its sum over octaves.
//!
//! The table of each seed comes from a fixed random number function (SplitMix64), so the same seed gives the
//! same surface on all systems.

use crate::math::V3;

/// The noise of one seed.
pub struct Noise {
    perm: [u8; 512],
}

impl Noise {
    /// The noise of a seed.
    pub fn new(seed: u64) -> Noise {
        let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
        let mut next = move || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let mut p: [u8; 256] = std::array::from_fn(|i| i as u8);
        for i in (1..256).rev() {
            let j = (next() % (i as u64 + 1)) as usize;
            p.swap(i, j);
        }
        let mut perm = [0u8; 512];
        for i in 0..512 {
            perm[i] = p[i % 256];
        }
        Noise { perm }
    }

    /// The noise at a point, from about -1 to 1.
    pub fn at(&self, q: V3) -> f64 {
        let fl = q.map(f64::floor);
        let cell = fl.map(|x| (x as i64).rem_euclid(256) as usize);
        let f = [q[0] - fl[0], q[1] - fl[1], q[2] - fl[2]];
        let u = f.map(fade);
        let p = &self.perm;
        let a = p[cell[0]] as usize + cell[1];
        let aa = p[a] as usize + cell[2];
        let ab = p[a + 1] as usize + cell[2];
        let b = p[cell[0] + 1] as usize + cell[1];
        let ba = p[b] as usize + cell[2];
        let bb = p[b + 1] as usize + cell[2];
        let [x, y, z] = f;
        let l = |a: f64, b: f64, t: f64| a + t * (b - a);
        l(
            l(
                l(grad(p[aa], x, y, z), grad(p[ba], x - 1.0, y, z), u[0]),
                l(grad(p[ab], x, y - 1.0, z), grad(p[bb], x - 1.0, y - 1.0, z), u[0]),
                u[1],
            ),
            l(
                l(grad(p[aa + 1], x, y, z - 1.0), grad(p[ba + 1], x - 1.0, y, z - 1.0), u[0]),
                l(
                    grad(p[ab + 1], x, y - 1.0, z - 1.0),
                    grad(p[bb + 1], x - 1.0, y - 1.0, z - 1.0),
                    u[0],
                ),
                u[1],
            ),
            u[2],
        )
    }

    /// The sum of `octaves` layers: each layer has half the size and half the height of the layer before.
    pub fn octaves(&self, q: V3, octaves: u32) -> f64 {
        let mut sum = 0.0;
        let mut amp = 1.0;
        let mut freq = 1.0;
        let mut total = 0.0;
        for _ in 0..octaves.max(1) {
            sum += amp * self.at([q[0] * freq, q[1] * freq, q[2] * freq]);
            total += amp;
            amp *= 0.5;
            freq *= 2.0;
        }
        sum / total
    }
}

fn fade(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn grad(hash: u8, x: f64, y: f64, z: f64) -> f64 {
    let h = hash & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    (if h & 1 == 0 { u } else { -u }) + (if h & 2 == 0 { v } else { -v })
}
