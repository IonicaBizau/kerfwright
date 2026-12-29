use crate::{doc::Document, geom::{self, Contour, Walls}, relief, tools::{Cutter, Tool}, vcarve};
use anyhow::{Result, bail, ensure};
use geo::{BooleanOps, MultiPolygon};
use kurbo::{Affine, Point, Shape as _};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Rapid, Plunge, Cut }
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move { pub x: f64, pub y: f64, pub z: f64, pub kind: Kind }
type P3 = (Point, f64);
/// Highest ridge a V-bit may leave on a flat floor.
pub const MAX_RIDGE: f64 = 0.25;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Side { Outside, Inside, On }
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Fill { Offset, Raster }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Operation {
    Profile { side: Side, start: f64, depth: f64, climb: bool, allowance: f64, ramp: f64, tabs: u32, tab_len: f64, tab_height: f64 },
    Pocket { start: f64, depth: f64, fill: Fill, angle: f64, climb: bool, allowance: f64,
        /// Pass over areas too tight for the tool instead of refusing; another cutter finishes them.
        #[serde(default)] skip_tight: bool },
    VCarve {
        start: f64, flat_depth: Option<f64>,
        /// Material above the start depth is still there, so step down through it.
        #[serde(default)] from_surface: bool,
        /// Diameter of the end mill that already cleared the flat areas.
        #[serde(default)] cleared_by: Option<f64>,
    },
    Engrave { start: f64, depth: f64 },
    Drill { start: f64, depth: f64, peck: f64 },
    ReliefRough { allowance: f64 },
    ReliefFinish { along_y: bool },
}
impl Operation {
    pub fn label(&self) -> &'static str {
        match self {
            Operation::Profile { .. } => "Profile", Operation::Pocket { .. } => "Pocket", Operation::VCarve { .. } => "V-Carve", Operation::Engrave { .. } => "Engrave",
            Operation::Drill { .. } => "Drill", Operation::ReliefRough { .. } => "3D Roughing", Operation::ReliefFinish { .. } => "3D Finishing",
        }
    }
    pub fn needs_vectors(&self) -> bool { !matches!(self, Operation::ReliefRough { .. } | Operation::ReliefFinish { .. }) }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Toolpath {
    pub name: String, pub op: Operation, pub tool: usize, pub sources: Vec<u64>, pub visible: bool,
    /// Rebuilt after loading.
    #[serde(skip)] pub moves: Arc<Vec<Move>>,
    /// Set when the drawing, tool or stock changed after calculation.
    #[serde(skip, default = "yes")] pub stale: bool,
}
fn yes() -> bool { true }

pub struct Stats { pub cut: f64, pub rapid: f64, pub seconds: f64, pub deepest: f64 }
impl Toolpath {
    pub fn stats(&self, t: &Tool) -> Stats {
        let mut s = Stats { cut: 0.0, rapid: 0.0, seconds: 0.0, deepest: 0.0 };
        for w in self.moves.windows(2) {
            let d = ((w[1].x - w[0].x).powi(2) + (w[1].y - w[0].y).powi(2) + (w[1].z - w[0].z).powi(2)).sqrt();
            let f = match w[1].kind { Kind::Rapid => { s.rapid += d; 5000.0 } Kind::Plunge => { s.cut += d; t.plunge } Kind::Cut => { s.cut += d; t.feed } };
            s.seconds += d / f * 60.0;
            s.deepest = s.deepest.min(w[1].z);
        }
        s
    }
}

struct Out { moves: Vec<Move>, safe: f64 }
impl Out {
    fn pos(&self) -> Option<P3> { self.moves.last().map(|m| (Point::new(m.x, m.y), m.z)) }
    fn push(&mut self, p: Point, z: f64, kind: Kind) { self.moves.push(Move { x: p.x, y: p.y, z, kind }) }
    fn lift(&mut self) { if let Some((p, z)) = self.pos() { if z < self.safe { self.push(p, self.safe, Kind::Rapid) } } }
    /// Cuts a path, retracting first unless it carries on from the current position.
    fn cut(&mut self, pts: &[P3]) {
        let Some(&(p, z)) = pts.first() else { return };
        let joined = self.pos().is_some_and(|(q, h)| q.distance(p) < 1e-6 && h < self.safe && h >= z - 1e-9);
        if !joined { self.lift(); self.push(p, self.safe, Kind::Rapid) }
        self.feed(pts);
    }
    fn feed(&mut self, pts: &[P3]) {
        for &(p, z) in pts {
            let Some((q, h)) = self.pos() else { continue };
            let xy = q.distance(p);
            if xy < 1e-9 && (h - z).abs() < 1e-9 { continue }
            self.push(p, z, if z < h && xy < (h - z) { Kind::Plunge } else { Kind::Cut });
        }
    }
}

pub fn levels(start: f64, depth: f64, step: f64) -> Vec<f64> {
    let n = ((depth / step.max(0.01)) - 1e-9).ceil().max(1.0) as usize;
    (1..=n).map(|i| -(start + depth * i as f64 / n as f64)).collect()
}

/// Greedy nearest-neighbour order; closed paths start at their closest vertex.
fn order(mut cs: Vec<Contour>, from: Point) -> Vec<Contour> {
    let (mut at, mut out) = (from, vec![]);
    while !cs.is_empty() {
        let near = |c: &Contour| -> (f64, usize) {
            let ends = [0, c.pts.len() - 1];
            let it: Box<dyn Iterator<Item = usize>> = if c.closed { Box::new(0..c.pts.len()) } else { Box::new(ends.into_iter()) };
            it.map(|i| (c.pts[i].distance(at), i)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
        };
        let (i, (_, k)) = cs.iter().map(near).enumerate().min_by(|a, b| a.1.0.total_cmp(&b.1.0)).unwrap();
        let mut c = cs.swap_remove(i);
        if c.closed { c.pts.rotate_left(k) } else if k > 0 { c.pts.reverse() }
        at = if c.closed { c.pts[0] } else { *c.pts.last().unwrap() };
        out.push(c);
    }
    out
}

struct Tabs { n: u32, width: f64, top: f64 }

/// One lap at `z`, entering along a ramp from `z0`, with tabs lifted to `tabs.top`.
fn lap(c: &Contour, z0: f64, z: f64, ramp: f64, tabs: &Tabs) -> Vec<P3> {
    let total = c.length();
    let ramp = if c.closed { ramp.min(total) } else { 0.0 };
    let tab = |s: f64| tabs.n > 0 && { let g = total / tabs.n as f64; let u = s.rem_euclid(g) - g / 2.0; u.abs() < tabs.width / 2.0 - 1e-7 };
    let height = |s: f64| { let b = if s < ramp { z0 + (z - z0) * s / ramp } else { z }; if tab(s) { b.max(tabs.top) } else { b } };
    let mut stops = vec![0.0];
    let end = total + ramp;
    let mut s = 0.0;
    let n = c.pts.len();
    let mut knots = vec![(0.0, c.pts[0])];
    for i in 1..if c.closed { n + 1 } else { n } { s += c.pts[i - 1].distance(c.pts[i % n]); knots.push((s, c.pts[i % n])) }
    for k in 0..2 { stops.extend(knots.iter().map(|q| q.0 + total * k as f64)) }
    stops.push(ramp); stops.push(end);
    if tabs.n > 0 {
        let g = total / tabs.n as f64;
        for i in 0..tabs.n * 2 { for d in [-0.5, 0.5] { stops.push(g * (i as f64 + 0.5) + d * tabs.width) } }
    }
    stops.retain(|v| (0.0..=end + 1e-9).contains(v));
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
    let at = |s: f64| {
        let u = if s > total + 1e-9 { s - total } else { s.min(total) };
        let i = knots.partition_point(|k| k.0 < u).clamp(1, knots.len() - 1);
        let (a, b) = (knots[i - 1], knots[i]);
        if b.0 > a.0 { a.1.lerp(b.1, (u - a.0) / (b.0 - a.0)) } else { b.1 }
    };
    let mut out = vec![];
    if stops.len() < 2 { return out }
    for w in stops.windows(2) {
        // Sample just inside each span so vertical tab walls stay vertical.
        let e = (w[1] - w[0]) * 1e-6;
        out.push((at(w[0]), height(w[0] + e)));
        out.push((at(w[1]), height(w[1] - e)));
    }
    out
}

fn flat(c: &Contour, z: f64) -> Vec<P3> {
    let mut v: Vec<P3> = c.pts.iter().map(|p| (*p, z)).collect();
    if c.closed { v.push(v[0]) }
    v
}

fn direct(mut c: Contour, reverse: bool) -> Contour { if reverse && c.closed { c.pts.reverse() } c }

fn pocket(out: &mut Out, area: &MultiPolygon<f64>, t: &Tool, start: f64, depth: f64, fill: Fill, angle: f64, climb: bool, allowance: f64) -> Result<()> {
    let first = geom::offset(area, -(t.radius() + allowance));
    let wall = geom::rings(&first);
    if wall.is_empty() { bail!("{} is too large to fit inside the selected vectors.", t.name) }
    let step = (t.diameter * t.stepover).max(0.05);
    let limit = Walls::new(&geom::rings(area));
    // Rings run outside-in, so cutting starts from the middle.
    let mut nest = vec![wall.clone()];
    if fill == Fill::Offset {
        let (mut d, mut s) = (step, step);
        while nest.len() < 5000 {
            let r = geom::rings(&geom::offset(&first, -d));
            if r.is_empty() { s /= 2.0; if s < t.radius() / 4.0 { break } d -= s; } else { nest.push(r); d += s }
        }
    }
    let lines: Vec<Contour> = if fill == Fill::Raster { hatch(&first, step, angle) } else { vec![] };
    for z in levels(start, depth, t.pass_depth) {
        let mut at = out.pos().map_or(Point::ZERO, |p| p.0);
        for l in order(lines.clone(), at) { link(out, &flat(&l, z), t, &limit, allowance) }
        for r in nest.iter().rev() {
            for c in order(r.iter().map(|c| direct(c.clone(), !climb)).collect(), at) { at = c.pts[0]; link(out, &flat(&c, z), t, &limit, allowance) }
        }
    }
    Ok(())
}

/// Moves straight to the next path when that stays inside the pocket, otherwise retracts.
fn link(out: &mut Out, pts: &[P3], t: &Tool, walls: &Walls, allowance: f64) {
    if let Some((p, z)) = out.pos() {
        let (q, l) = (pts[0].0, p.distance(pts[0].0));
        // Shorter than the cutter, so it cannot have crossed a wall between two valid positions.
        let safe = l < t.diameter && (z - pts[0].1).abs() < 1e-9
            && (0..=8).all(|i| walls.dist(p.lerp(q, i as f64 / 8.0)) >= t.radius() + allowance - 0.01);
        if safe { out.feed(pts); return }
    }
    out.cut(pts);
}

pub fn hatch(mp: &MultiPolygon<f64>, step: f64, angle: f64) -> Vec<Contour> {
    let rot = Affine::rotate(-angle.to_radians());
    let segs: Vec<(Point, Point)> = Walls::new(&geom::rings(mp)).0.iter().map(|s| (rot * s.0, rot * s.1)).collect();
    let (lo, hi) = segs.iter().fold((f64::MAX, f64::MIN), |a, s| (a.0.min(s.0.y), a.1.max(s.0.y)));
    let n = ((hi - lo) / step).ceil().max(1.0) as usize;
    let mut out = vec![];
    for i in 0..n {
        let y = lo + (hi - lo) * (i as f64 + 0.5) / n as f64;
        let mut xs: Vec<f64> = segs.iter().filter(|(a, b)| (a.y <= y) != (b.y <= y)).map(|(a, b)| a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x)).collect();
        xs.sort_by(f64::total_cmp);
        for w in xs.chunks_exact(2) { if w[1] - w[0] > 1e-6 { out.push(Contour { pts: w.iter().map(|x| rot.inverse() * Point::new(*x, y)).collect(), closed: false }) } }
    }
    out
}

/// Checks settings and computes the cutter moves for one toolpath.
pub fn calculate(doc: &Document, op: &Operation, tool: usize, sources: &[u64]) -> Result<Vec<Move>> {
    let t = doc.tools.get(tool).ok_or_else(|| anyhow::anyhow!("Choose a tool."))?;
    ensure!(t.diameter > 0.0 && t.pass_depth > 0.0 && t.feed > 0.0 && t.plunge > 0.0, "{} needs a diameter, pass depth and feed rates above zero.", t.name);
    ensure!(t.stepover > 0.0 && t.stepover <= 1.0, "{} needs a stepover between 0 and 100%.", t.name);
    if let Cutter::VBit { angle } = t.cutter { ensure!(angle > 1.0 && angle < 179.0, "{} needs an angle between 1 and 179 degrees.", t.name) }
    ensure!(doc.job.safe_z > 0.0, "The safe height must be above the stock.");
    let cs = doc.contours(sources);
    if op.needs_vectors() { ensure!(!cs.is_empty(), "Select one or more vectors first.") }
    let closed: Vec<Contour> = cs.iter().filter(|c| c.closed).cloned().collect();
    let area = || -> Result<MultiPolygon<f64>> { ensure!(!closed.is_empty(), "This toolpath needs closed vectors."); Ok(geom::region(&closed)) };
    // Cutting slightly past the bottom is normal; far past it is a mistake.
    let check = |start: f64, depth: f64| -> Result<()> {
        ensure!(start >= 0.0 && depth > 0.0, "The start depth cannot be negative and the cut depth must be above zero.");
        ensure!(start + depth <= doc.job.thickness + 2.0, "The cut goes {:.1} mm below the stock.", start + depth - doc.job.thickness);
        Ok(())
    };
    let mut out = Out { moves: vec![], safe: doc.job.safe_z };
    match *op {
        Operation::Profile { side, start, depth, climb, allowance, ramp, tabs, tab_len, tab_height } => {
            check(start, depth)?;
            let d = t.radius() + allowance;
            let paths = match side {
                Side::On => cs.clone(),
                Side::Outside => geom::rings(&geom::offset(&area()?, d)),
                Side::Inside => geom::rings(&geom::offset(&area()?, -d)),
            };
            ensure!(!paths.is_empty(), "{} is too large to fit inside the selected vectors.", t.name);
            // With a clockwise spindle, climb milling runs outside profiles clockwise.
            let paths: Vec<Contour> = paths.into_iter().map(|c| direct(c, (side == Side::Outside) == climb && side != Side::On)).collect();
            // Inner cut-outs first, while the part is still held by its surroundings.
            let (inner, outer): (Vec<_>, Vec<_>) = paths.into_iter().partition(|c| { let a = c.signed_area(); (a > 0.0) != ((side == Side::Outside) != climb) && side != Side::On });
            for group in [inner, outer] {
                for c in order(group, out.pos().map_or(Point::ZERO, |p| p.0)) {
                    let bottom = -(start + depth);
                    let mut prev = -start;
                    for z in levels(start, depth, t.pass_depth) {
                        let tb = Tabs { n: if z < bottom + tab_height { tabs } else { 0 }, width: tab_len + t.diameter, top: bottom + tab_height };
                        out.cut(&lap(&c, prev, z, ramp, &tb));
                        prev = z;
                    }
                }
            }
        }
        Operation::Pocket { start, depth, fill, angle, climb, allowance, skip_tight } => {
            check(start, depth)?;
            ensure!(!matches!(t.cutter, Cutter::VBit { .. } | Cutter::Drill), "Pockets need an end mill or ball nose.");
            let a = area()?;
            // Each island of the region is cleared on its own to avoid needless travel.
            for p in a.0 {
                let p = MultiPolygon(vec![p]);
                if skip_tight && geom::rings(&geom::offset(&p, -(t.radius() + allowance))).is_empty() { continue }
                pocket(&mut out, &p, t, start, depth, fill, angle, climb, allowance)?
            }
        }
        Operation::VCarve { start, flat_depth, from_surface, cleared_by } => {
            let Cutter::VBit { angle } = t.cutter else { bail!("V-carving needs a V-bit.") };
            let tan = (angle.to_radians() / 2.0).tan();
            if let Some(f) = flat_depth { check(start, f)? }
            let max = flat_depth.map_or(f64::MAX, |f| f * tan).min(t.radius()).min((doc.job.thickness - start).max(0.0) * tan);
            ensure!(max > 0.0, "There is no material below the start depth.");
            if from_surface { ensure!(start * tan + max <= t.radius() + 1e-9, "{} is too small for this depth.", t.name) }
            // How much of the start depth still has to be cut through.
            let lead = if from_surface { start } else { 0.0 };
            let a = area()?;
            for p in a.0 {
                let p = MultiPolygon(vec![p]);
                let ridges = vcarve::clip(vcarve::medial(&p), max);
                // A pointed cutter leaves ridges between passes; keep them low.
                let step = (t.diameter * t.stepover).min(2.0 * tan * MAX_RIDGE).max(0.05);
                let rings = match cleared_by {
                    Some(d) => {
                        // Only the wall pass and the corners the end mill could not reach.
                        let floor = geom::offset(&p, -max);
                        let done = geom::offset(&geom::offset(&p, -(max + d / 2.0)), d / 2.0 - 0.1);
                        let mut v = vcarve::floor_rings(&floor.difference(&done), 0.0, step);
                        v.extend(geom::rings(&floor));
                        v
                    }
                    None => vcarve::floor_rings(&p, max, step),
                };
                let deepest = if rings.is_empty() { ridges.iter().flatten().map(|q| q.1).fold(0.0, f64::max) } else { max } / tan;
                if deepest <= 0.0 { continue }
                let mut above = 0.0;
                for z in levels(0.0, deepest + lead, t.pass_depth) {
                    for r in &rings { out.cut(&flat(r, z - start + lead)) }
                    let mut todo: Vec<&Vec<P3>> = ridges.iter().filter(|r| r.iter().any(|q| q.1 / tan + lead > above + 1e-9)).collect();
                    while !todo.is_empty() {
                        let at = out.pos().map_or(Point::ZERO, |p| p.0);
                        let (i, rev) = todo.iter().enumerate().flat_map(|(i, r)| [(i, false, r[0].0.distance(at)), (i, true, r.last().unwrap().0.distance(at))])
                            .min_by(|a, b| a.2.total_cmp(&b.2)).map(|b| (b.0, b.1)).unwrap();
                        let mut path: Vec<P3> = todo.swap_remove(i).iter().map(|q| (q.0, (-q.1 / tan - lead).max(z) - start + lead)).collect();
                        if rev { path.reverse() }
                        if out.pos().is_some_and(|(q, h)| q.distance(path[0].0) < 1e-6 && h < out.safe) { out.feed(&path) } else { out.cut(&path) }
                    }
                    above = -z;
                }
            }
        }
        Operation::Engrave { start, depth } => {
            check(start, depth)?;
            for c in order(cs, Point::ZERO) { for z in levels(start, depth, t.pass_depth) { out.cut(&flat(&c, z)) } }
        }
        Operation::Drill { start, depth, peck } => {
            check(start, depth)?;
            ensure!(peck > 0.0, "The peck depth must be above zero.");
            let holes: Vec<Contour> = closed.iter().map(|c| Contour { pts: vec![geom::to_path(std::slice::from_ref(c)).bounding_box().center()], closed: false }).collect();
            ensure!(!holes.is_empty(), "Drilling uses the centres of closed vectors.");
            for h in order(holes, Point::ZERO) {
                let p = h.pts[0];
                out.lift();
                out.push(p, out.safe, Kind::Rapid);
                let mut last = None;
                for z in levels(start, depth, peck) {
                    if let Some(l) = last { out.push(p, out.safe, Kind::Rapid); out.push(p, l + 0.5, Kind::Rapid) }
                    out.push(p, z, Kind::Plunge);
                    last = Some(z);
                }
            }
        }
        Operation::ReliefRough { allowance } => {
            let f = relief::surface(doc).ok_or_else(|| anyhow::anyhow!("Add a relief component first."))?;
            let c = f.compensate(t);
            let low = c.z.iter().cloned().fold(0.0, f32::min) as f64 + allowance;
            ensure!(low < -1e-6, "The relief leaves no material to rough out.");
            for z in levels(0.0, -low, t.pass_depth) { relief_pass(&mut out, &c, (t.diameter * t.stepover).max(0.1), false, |h| (h + allowance).min(0.0).max(z), z + t.pass_depth) }
        }
        Operation::ReliefFinish { along_y } => {
            let f = relief::surface(doc).ok_or_else(|| anyhow::anyhow!("Add a relief component first."))?;
            relief_pass(&mut out, &f.compensate(t), (t.diameter * t.stepover).max(0.05), along_y, |h| h.min(0.0), f64::MAX);
        }
    }
    out.lift();
    ensure!(!out.moves.is_empty(), "These settings produce no cutting moves.");
    Ok(out.moves)
}

/// Zigzag over a height field. Parts at or above `skip` were already cleared by the pass before.
fn relief_pass(out: &mut Out, f: &relief::Field, step: f64, along_y: bool, z: impl Fn(f64) -> f64, skip: f64) {
    let (w, h) = (f.nx as f64 * f.cell, f.ny as f64 * f.cell);
    let (long, wide) = if along_y { (h, w) } else { (w, h) };
    let rows = (wide / step).ceil() as usize;
    let cols = (long / f.cell).ceil() as usize;
    for r in 0..=rows {
        let v = wide * r as f64 / rows as f64;
        let mut row: Vec<P3> = (0..=cols).map(|c| {
            let u = long * c as f64 / cols as f64;
            let p = if along_y { Point::new(v, u) } else { Point::new(u, v) };
            (p, z(f.at(p)))
        }).collect();
        if r % 2 == 1 { row.reverse() }
        let mut i = 0;
        while i < row.len() {
            if row[i].1 >= skip - 1e-6 { i += 1; continue }
            let j = (i..row.len()).find(|j| row[*j].1 >= skip - 1e-6).unwrap_or(row.len());
            let run = thin(&row[i..j]);
            // Neighbouring rows join along the edge, no lower than either end.
            let near = out.pos().filter(|(q, h)| *h < out.safe && q.distance(run[0].0) < step * 1.5 + 1e-6 && skip == f64::MAX);
            if let Some((q, h)) = near {
                let top = (0..=6).map(|k| z(f.at(q.lerp(run[0].0, k as f64 / 6.0)))).fold(h.max(run[0].1), f64::max);
                out.feed(&[(q, top), (run[0].0, top)]);
                out.feed(&run);
            } else { out.cut(&run) }
            i = j;
        }
    }
}

/// Drops points on straight runs (within 0.01 mm).
fn thin(v: &[P3]) -> Vec<P3> {
    let mut out = vec![v[0]];
    let (mut a, mut i) = (0, 2);
    while i < v.len() {
        let l = v[a].0.distance(v[i].0);
        let ok = i - a < 60 && (a + 1..i).all(|k| { let t = v[a].0.distance(v[k].0) / l; (v[a].1 + (v[i].1 - v[a].1) * t - v[k].1).abs() < 0.01 });
        if !ok { a = i - 1; out.push(v[a]) }
        i += 1;
    }
    if v.len() > 1 { out.push(*v.last().unwrap()) }
    out
}
