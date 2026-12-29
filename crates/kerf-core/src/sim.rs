use crate::{cam::{Kind, Move}, doc::Job, relief::Field, tools::{Cutter, Tool}};
use kurbo::Point;

/// Removes material along the moves. Rapids through stock also cut, so mistakes show up.
pub fn cut(f: &mut Field, moves: &[Move], t: &Tool) {
    let (r, c) = (t.radius(), f.cell);
    for w in moves.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a.z.min(b.z) >= 0.0 && b.kind == Kind::Rapid { continue }
        let (p, q) = (Point::new(a.x, a.y), Point::new(b.x, b.y));
        let d = q - p;
        let l2 = d.hypot2();
        let lim = |lo: f64, hi: f64, n: usize| (((lo - r) / c - 0.5).ceil().max(0.0) as usize, (((hi + r) / c - 0.5).floor() + 1.0).clamp(0.0, n as f64) as usize);
        let ((x0, x1), (y0, y1)) = (lim(p.x.min(q.x), p.x.max(q.x), f.nx), lim(p.y.min(q.y), p.y.max(q.y), f.ny));
        for y in y0..y1 { for x in x0..x1 {
            let i = y * f.nx + x;
            let s = f.pos(i);
            let (k, z) = if l2 > 1e-12 {
                // On a slope the lowest contact is not the nearest point, so solve for it.
                let (len, m) = (l2.sqrt(), (b.z - a.z) / l2.sqrt());
                let (at, h) = ((s - p).dot(d) / len, (s - p).cross(d).abs() / len);
                let half = (r * r - h * h).max(0.0).sqrt();
                let (lo, hi) = ((at - half).max(0.0), (at + half).min(len));
                if h > r || lo > hi { continue }
                let u = (at - m.signum() * lowest(t, h, m.abs())).clamp(lo, hi);
                ((h * h + (u - at) * (u - at)).sqrt(), a.z + m * u)
            } else { (s.distance(p), a.z.min(b.z)) };
            if k > r + 1e-9 { continue }
            f.z[i] = f.z[i].min((z + t.height(k)) as f32);
        } }
    }
}

pub fn stock(job: &Job, cell: f64) -> Field { Field::new(job.width, job.height, cell, 0.0) }

/// Distance along a move of slope `m` from the nearest point to the point that cuts deepest,
/// for a cell `h` to the side of the line.
fn lowest(t: &Tool, h: f64, m: f64) -> f64 {
    let half = (t.radius().powi(2) - h * h).max(0.0).sqrt();
    if m == 0.0 { return 0.0 }
    match t.cutter {
        Cutter::EndMill => half,
        Cutter::BallNose => m * half / (1.0 + m * m).sqrt(),
        Cutter::VBit { .. } | Cutter::Drill => { let k = t.height(1.0); if m >= k { half } else { h * m / (k * k - m * m).sqrt() } }
    }
}
