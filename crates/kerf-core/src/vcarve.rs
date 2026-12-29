//! V-carving: the cutter follows the region's medial axis, at the depth where the V touches both walls.
use crate::geom::{self, Contour, Walls};
use geo::MultiPolygon;
use kurbo::Point;
use rayon::prelude::*;
use spade::{DelaunayTriangulation, HasPosition, Point2, Triangulation};
use std::collections::HashMap;

struct Site { p: Point2<f64>, ring: usize, at: f64 }
impl HasPosition for Site { type Scalar = f64; fn position(&self) -> Point2<f64> { self.p } }

/// Medial-axis polylines as (point, distance to wall).
pub fn medial(mp: &MultiPolygon<f64>) -> Vec<Vec<(Point, f64)>> {
    let rings = geom::rings(mp);
    if rings.is_empty() { return vec![] }
    let lens: Vec<f64> = rings.iter().map(|r| r.length()).collect();
    let step = (lens.iter().sum::<f64>() / 12000.0).clamp(0.08, 2.0);
    let mut sites = vec![];
    for (ring, c) in rings.iter().enumerate() {
        let (n, mut at) = (c.pts.len(), 0.0);
        for i in 0..n {
            let (a, b) = (c.pts[i], c.pts[(i + 1) % n]);
            let l = a.distance(b);
            let k = (l / step).ceil().max(1.0) as usize;
            for j in 0..k { let t = j as f64 / k as f64; let p = a.lerp(b, t); sites.push(Site { p: Point2::new(p.x, p.y), ring, at: at + l * t }) }
            at += l;
        }
    }
    let Ok(tri) = DelaunayTriangulation::<Site>::bulk_load(sites) else { return vec![] };
    let walls = Walls::new(&rings);
    let faces: Vec<(usize, Point)> = tri.inner_faces().map(|f| { let c = f.circumcenter(); (f.fix().index(), Point::new(c.x, c.y)) }).collect();
    let info: HashMap<usize, (Point, f64)> = faces.par_iter()
        .filter(|(_, p)| p.x.is_finite() && p.y.is_finite() && geom::inside(mp, *p))
        .map(|(i, p)| (*i, (*p, walls.dist(*p)))).collect();
    let mut adj: HashMap<usize, Vec<usize>> = HashMap::new();
    for e in tri.undirected_edges() {
        let d = e.as_directed();
        let (Some(f), Some(g)) = (d.face().as_inner(), d.rev().face().as_inner()) else { continue };
        let (f, g) = (f.fix().index(), g.fix().index());
        let (Some(a), Some(b)) = (info.get(&f), info.get(&g)) else { continue };
        let (u, v) = (d.from(), d.to());
        let (u, v) = (u.data(), v.data());
        if u.ring == v.ring { let s = (u.at - v.at).abs(); if s.min(lens[u.ring] - s) < 1.5 * step { continue } }
        // A narrow angle between contact points is flattening noise, not a real ridge.
        let chord = u.p.distance_2(v.p).sqrt();
        if chord < 2.0 * a.1.max(b.1) * (0.35f64 / 2.0).sin() { continue }
        adj.entry(f).or_default().push(g);
        adj.entry(g).or_default().push(f);
    }
    if adj.is_empty() {
        // Round regions collapse to one point.
        return info.values().max_by(|a, b| a.1.total_cmp(&b.1)).map(|p| vec![vec![*p]]).unwrap_or_default();
    }
    // Sampling leaves the points slightly off-centre, which would carve sharp tips too shallow.
    let info: HashMap<usize, (Point, f64)> = adj.par_iter().map(|(k, _)| (*k, centre(&walls, info[k].0, step))).collect();
    let mut starts: Vec<usize> = adj.keys().copied().collect();
    starts.sort_by_key(|k| (adj[k].len() == 2, *k));
    let corners: Vec<Point> = rings.iter().flat_map(|r| r.pts.iter().copied()).collect();
    let mut used = std::collections::HashSet::new();
    let mut out = vec![];
    for s in starts {
        for &first in &adj[&s] {
            if !used.insert((s.min(first), s.max(first))) { continue }
            let (mut ids, mut cur) = (vec![s, first], first);
            while adj[&cur].len() == 2 {
                let Some(&n) = adj[&cur].iter().find(|n| !used.contains(&(cur.min(**n), cur.max(**n)))) else { break };
                used.insert((cur.min(n), cur.max(n)));
                ids.push(n);
                cur = n;
            }
            let mut line: Vec<(Point, f64)> = ids.iter().map(|i| info[i]).collect();
            // Carry the ridge up into the sharp corner it was heading for.
            for end in [false, true] {
                if adj[if end { &cur } else { &s }].len() != 1 { continue }
                let (p, r) = if end { *line.last().unwrap() } else { line[0] };
                let Some(c) = corners.iter().min_by(|a, b| a.distance(p).total_cmp(&b.distance(p))) else { continue };
                if c.distance(p) < 4.0 * step + 3.0 * r && r < 3.0 * step { if end { line.push((*c, 0.0)) } else { line.insert(0, (*c, 0.0)) } }
            }
            // Long links get intermediate depths measured from the walls.
            let mut fine = vec![line[0]];
            for w in line.windows(2) {
                let k = (w[0].0.distance(w[1].0) / (step * 2.0)).ceil().clamp(1.0, 5000.0) as usize;
                for j in 1..k { let p = w[0].0.lerp(w[1].0, j as f64 / k as f64); fine.push(centre(&walls, p, step)) }
                fine.push(w[1]);
            }
            out.push(simplify(&fine, 0.01));
        }
    }
    out
}

fn simplify(v: &[(Point, f64)], tol: f64) -> Vec<(Point, f64)> {
    let mut keep = vec![false; v.len()];
    keep[0] = true;
    *keep.last_mut().unwrap() = true;
    let mut stack = vec![(0, v.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        if b < a + 2 { continue }
        let d = v[b].0 - v[a].0;
        let l2 = d.hypot2();
        let (mut worst, mut at) = (tol, 0);
        for i in a + 1..b {
            let t = if l2 > 0.0 { ((v[i].0 - v[a].0).dot(d) / l2).clamp(0.0, 1.0) } else { 0.0 };
            let e = v[i].0.distance(v[a].0 + d * t).max((v[i].1 - (v[a].1 + (v[b].1 - v[a].1) * t)).abs());
            if e > worst { worst = e; at = i }
        }
        if at > 0 { keep[at] = true; stack.push((a, at)); stack.push((at, b)) }
    }
    v.iter().zip(keep).filter(|x| x.1).map(|x| *x.0).collect()
}

/// Splits ridges where they exceed `max`, keeping the parts within it.
pub fn clip(lines: Vec<Vec<(Point, f64)>>, max: f64) -> Vec<Vec<(Point, f64)>> {
    let mut out = vec![];
    for l in lines {
        if l.len() == 1 { if l[0].1 <= max { out.push(l) } continue }
        let mut cur = vec![];
        for (i, &(p, r)) in l.iter().enumerate() {
            if i > 0 && (l[i - 1].1 <= max) != (r <= max) {
                let (q, s) = l[i - 1];
                cur.push((q.lerp(p, (max - s) / (r - s)), max));
                if r > max { out.push(std::mem::take(&mut cur)) }
            }
            if r <= max { cur.push((p, r)) }
        }
        if cur.len() > 1 { out.push(cur) }
    }
    out
}

/// Rings that finish the walls of areas too wide for the V, then clear their floor.
pub fn floor_rings(mp: &MultiPolygon<f64>, max: f64, mut step: f64) -> Vec<Contour> {
    let mut out = vec![];
    let mut d = max;
    for _ in 0..5000 {
        let r = geom::rings(&geom::offset(mp, -d));
        if r.is_empty() {
            // Tighter last rings so no peak is left in the middle.
            step /= 2.0;
            if step < 0.05 || d == max { break }
            d -= step;
            continue;
        }
        out.extend(r);
        d += step;
    }
    out.reverse();
    out
}

/// Moves a point near the medial axis onto it: the largest circle that still touches the same wall
/// at the same place without crossing another.
fn centre(walls: &Walls, p: Point, step: f64) -> (Point, f64) {
    let d = walls.dist(p);
    let near: Vec<(Point, Point)> = walls.0.iter().filter(|s| geom::seg_dist(p, s.0, s.1) < d + 5.0 * step).copied().collect();
    let Some(s) = near.iter().min_by(|a, b| geom::seg_dist(p, a.0, a.1).total_cmp(&geom::seg_dist(p, b.0, b.1))) else { return (p, d) };
    let ab = s.1 - s.0;
    let t = if ab.hypot2() > 0.0 { ((p - s.0).dot(ab) / ab.hypot2()).clamp(0.0, 1.0) } else { 0.0 };
    let foot = s.0 + ab * t;
    if d < 1e-6 { return (p, d) }
    let dir = (p - foot) / d;
    let near = Walls(near);
    let ok = |r: f64| near.dist(foot + dir * r) >= r - 1e-7;
    let (mut lo, mut hi) = (d, d + 2.0 * step);
    if ok(hi) { return (p, d) }
    for _ in 0..24 { let m = (lo + hi) / 2.0; if ok(m) { lo = m } else { hi = m } }
    (foot + dir * lo, lo)
}
