//! Packing of pieces into raw beams. All sizes are in holes, so the packing is in integers.
//!
//! A beam is a count vector over the piece types. `size[t]` is the size of a piece of type `t` with the gap after
//! it, `d[t]` is the demand, `cap` is the size of one raw beam with one gap more.

/// The most states of the exact search. A larger demand keeps the first fit plan.
pub const EXACT_LIMIT: u64 = 1_000_000;

/// First fit decreasing: each piece goes into the first beam with room. The types are longest first.
pub fn first_fit(size: &[u32], d: &[u32], cap: u32) -> Vec<Vec<u32>> {
    let mut out: Vec<(u32, Vec<u32>)> = Vec::new();
    for t in 0..size.len() {
        for _ in 0..d[t] {
            let i = match out.iter().position(|(free, _)| *free >= size[t]) {
                Some(i) => i,
                None => {
                    out.push((cap, vec![0; size.len()]));
                    out.len() - 1
                }
            };
            out[i].0 -= size[t];
            out[i].1[t] += 1;
        }
    }
    out.into_iter().map(|(_, v)| v).collect()
}

/// Fullest beam first: each beam takes the pieces left that fill it the most. On a tie, the longest pieces win.
pub fn fullest(size: &[u32], d: &[u32], cap: u32) -> Vec<Vec<u32>> {
    let types = size.len();
    let mut left = d.to_vec();
    let mut out = Vec::new();
    while left.iter().any(|&x| x > 0) {
        let mut search = Fullest {
            size,
            left: &left,
            cap,
            a: vec![0; types],
            best_fill: -1,
            best: vec![0; types],
        };
        search.run(0, cap);
        let best = search.best;
        if best.iter().all(|&x| x == 0) {
            break;
        }
        for t in 0..types {
            left[t] -= best[t];
        }
        out.push(best);
    }
    out
}

struct Fullest<'a> {
    size: &'a [u32],
    left: &'a [u32],
    cap: u32,
    a: Vec<u32>,
    best_fill: i64,
    best: Vec<u32>,
}

impl Fullest<'_> {
    fn run(&mut self, t: usize, rem: u32) {
        if self.best_fill == self.cap as i64 {
            return;
        }
        if t == self.size.len() {
            let fill = (self.cap - rem) as i64;
            if fill > self.best_fill {
                self.best_fill = fill;
                self.best = self.a.clone();
            }
            return;
        }
        let most = self.left[t].min(rem / self.size[t]);
        for k in (0..=most).rev() {
            self.a[t] = k;
            self.run(t + 1, rem - k * self.size[t]);
        }
        self.a[t] = 0;
    }
}

/// The least beams for the demand: dynamic programming over the demand that is left, one beam for each step.
/// Each step takes a full beam that holds the longest piece left. Gives `None` when the demand has more than
/// [`EXACT_LIMIT`] states.
pub fn exact(size: &[u32], d: &[u32], cap: u32) -> Option<Vec<Vec<u32>>> {
    let types = size.len();
    let mut mul = Vec::with_capacity(types);
    let mut states: u64 = 1;
    for &q in d {
        mul.push(states as usize);
        states = states.checked_mul(q as u64 + 1)?;
        if states > EXACT_LIMIT {
            return None;
        }
    }
    // Full beams: no piece of a type with demand left still fits.
    let mut pats = Vec::new();
    patterns(size, d, 0, cap, &mut vec![0; types], &mut pats);
    let mut solver = Exact {
        size,
        cap,
        mul,
        pats,
        best: vec![-1; states as usize],
        pick: vec![0; states as usize],
    };
    let mut v = d.to_vec();
    let mut key: usize = d
        .iter()
        .zip(&solver.mul)
        .map(|(&q, &m)| q as usize * m)
        .sum();
    solver.solve(&v, key);
    let mut out = Vec::new();
    while key != 0 {
        let p = &solver.pats[solver.pick[key]];
        let mut b = vec![0; types];
        for t in 0..types {
            let take = p[t].min(v[t]);
            b[t] = take;
            v[t] -= take;
            key -= take as usize * solver.mul[t];
        }
        out.push(b);
    }
    Some(out)
}

fn patterns(
    size: &[u32],
    d: &[u32],
    t: usize,
    rem: u32,
    a: &mut Vec<u32>,
    out: &mut Vec<Vec<u32>>,
) {
    if t == size.len() {
        let some = a.iter().any(|&x| x > 0);
        let full = (0..size.len()).all(|i| a[i] == d[i] || rem < size[i]);
        if some && full {
            out.push(a.clone());
        }
        return;
    }
    let most = d[t].min(rem / size[t]);
    for k in (0..=most).rev() {
        a[t] = k;
        patterns(size, d, t + 1, rem - k * size[t], a, out);
    }
    a[t] = 0;
}

struct Exact<'a> {
    size: &'a [u32],
    cap: u32,
    mul: Vec<usize>,
    pats: Vec<Vec<u32>>,
    best: Vec<i32>,
    pick: Vec<usize>,
}

impl Exact<'_> {
    fn low(&self, v: &[u32]) -> i32 {
        let total: u64 = v
            .iter()
            .zip(self.size)
            .map(|(&q, &s)| q as u64 * s as u64)
            .sum();
        total.div_ceil(self.cap as u64) as i32
    }

    fn solve(&mut self, v: &[u32], key: usize) -> i32 {
        if key == 0 {
            return 0;
        }
        if self.best[key] >= 0 {
            return self.best[key];
        }
        let Some(t0) = v.iter().position(|&x| x > 0) else {
            return 0;
        };
        let lo = self.low(v);
        let mut bv = i32::MAX;
        let mut bp = 0;
        let mut i = 0;
        while i < self.pats.len() && bv > lo {
            if self.pats[i][t0] > 0 {
                let mut w = v.to_vec();
                let mut k = key;
                for (t, wt) in w.iter_mut().enumerate() {
                    let take = self.pats[i][t].min(*wt);
                    *wt -= take;
                    k -= take as usize * self.mul[t];
                }
                let r = self.solve(&w, k).saturating_add(1);
                if r < bv {
                    bv = r;
                    bp = i;
                }
            }
            i += 1;
        }
        self.best[key] = bv;
        self.pick[key] = bp;
        bv
    }
}
