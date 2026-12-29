use geo::{Area, BooleanOps, Buffer, Contains, Coord, LineString, MultiPolygon, Polygon};
use geo::algorithm::buffer::{BufferStyle, LineJoin};
use kurbo::{BezPath, PathEl, Point};
use rayon::prelude::*;

pub const TOL: f64 = 0.02;

#[derive(Clone, Debug, PartialEq)]
pub struct Contour { pub pts: Vec<Point>, pub closed: bool }

impl Contour {
    pub fn length(&self) -> f64 {
        let open: f64 = self.pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        match (self.closed, self.pts.first(), self.pts.last()) {
            (true, Some(a), Some(b)) => open + a.distance(*b),
            _ => open,
        }
    }
    pub fn signed_area(&self) -> f64 {
        let n = self.pts.len();
        (0..n).map(|i| { let (a, b) = (self.pts[i], self.pts[(i + 1) % n]); a.x * b.y - b.x * a.y }).sum::<f64>() / 2.0
    }
}

/// Flattens a Bezier path. Closing points are not repeated.
pub fn flatten(path: &BezPath, tol: f64) -> Vec<Contour> {
    let mut out: Vec<Contour> = vec![];
    let mut cur: Vec<Point> = vec![];
    fn finish(cur: &mut Vec<Point>, mut closed: bool, out: &mut Vec<Contour>) {
        cur.dedup_by(|a, b| a.distance(*b) < 1e-7);
        if cur.len() > 2 && cur[0].distance(*cur.last().unwrap()) < 1e-6 { cur.pop(); closed = true; }
        if cur.len() > 1 { out.push(Contour { pts: std::mem::take(cur), closed: closed }); }
        cur.clear();
    }
    kurbo::flatten(path.iter(), tol, |el| match el {
        PathEl::MoveTo(p) => { finish(&mut cur, false, &mut out); cur.push(p) }
        PathEl::LineTo(p) => cur.push(p),
        PathEl::ClosePath => finish(&mut cur, true, &mut out),
        _ => {}
    });
    finish(&mut cur, false, &mut out);
    out
}

pub fn to_path(cs: &[Contour]) -> BezPath {
    let mut p = BezPath::new();
    for c in cs.iter().filter(|c| c.pts.len() > 1) {
        p.move_to(c.pts[0]);
        c.pts[1..].iter().for_each(|q| p.line_to(*q));
        if c.closed { p.close_path() }
    }
    p
}

fn poly(c: &Contour) -> MultiPolygon<f64> {
    let ring = LineString(c.pts.iter().map(|p| Coord { x: p.x, y: p.y }).collect());
    MultiPolygon(vec![Polygon::new(ring, vec![])])
}

/// Even-odd region of all closed contours, so nested outlines become holes.
pub fn region(cs: &[Contour]) -> MultiPolygon<f64> {
    fn fold(v: &[&Contour]) -> MultiPolygon<f64> {
        match v.len() {
            0 => MultiPolygon(vec![]),
            1 => poly(v[0]),
            n => fold(&v[..n / 2]).xor(&fold(&v[n / 2..])),
        }
    }
    let v: Vec<_> = cs.iter().filter(|c| c.closed && c.pts.len() > 2 && c.signed_area().abs() > 1e-6).collect();
    // A union with nothing also resolves self-intersections of a single outline.
    fold(&v).union(&MultiPolygon(vec![]))
}

pub fn offset(mp: &MultiPolygon<f64>, d: f64) -> MultiPolygon<f64> {
    if d.abs() < 1e-9 || mp.0.is_empty() { return mp.clone() }
    mp.buffer_with_style(BufferStyle::new(d).line_join(LineJoin::Round(0.12)))
}

pub fn area(mp: &MultiPolygon<f64>) -> f64 { mp.unsigned_area() }
pub fn inside(mp: &MultiPolygon<f64>, p: Point) -> bool { mp.contains(&geo::Point::new(p.x, p.y)) }

/// Rings of a region: outlines anticlockwise, holes clockwise.
pub fn rings(mp: &MultiPolygon<f64>) -> Vec<Contour> {
    let conv = |l: &LineString<f64>, ccw: bool| {
        let mut pts: Vec<Point> = l.0.iter().map(|c| Point::new(c.x, c.y)).collect();
        pts.dedup_by(|a, b| a.distance(*b) < 1e-7);
        if pts.len() > 1 && pts[0].distance(*pts.last().unwrap()) < 1e-7 { pts.pop(); }
        let mut c = Contour { pts, closed: true };
        if (c.signed_area() > 0.0) != ccw { c.pts.reverse() }
        c
    };
    mp.0.iter().flat_map(|p| std::iter::once(conv(p.exterior(), true)).chain(p.interiors().iter().map(move |i| conv(i, false))))
        .filter(|c| c.pts.len() > 2).collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bool { Union, Subtract, Intersect }

pub fn boolean(items: &[Vec<Contour>], op: Bool) -> MultiPolygon<f64> {
    let mut it = items.iter().map(|c| region(c));
    let Some(first) = it.next() else { return MultiPolygon(vec![]) };
    it.fold(first, |a, b| match op {
        Bool::Union => a.union(&b),
        Bool::Subtract => a.difference(&b),
        Bool::Intersect => a.intersection(&b),
    })
}

pub fn seg_dist(p: Point, a: Point, b: Point) -> f64 {
    let ab = b - a;
    let l = ab.hypot2();
    let t = if l > 0.0 { ((p - a).dot(ab) / l).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}

/// Boundary segments, used for exact wall distances.
pub struct Walls(pub Vec<(Point, Point)>);
impl Walls {
    pub fn new(cs: &[Contour]) -> Self {
        Walls(cs.iter().flat_map(|c| {
            let n = c.pts.len();
            (0..if c.closed { n } else { n - 1 }).map(move |i| (c.pts[i], c.pts[(i + 1) % n]))
        }).collect())
    }
    pub fn dist(&self, p: Point) -> f64 { self.0.iter().map(|s| seg_dist(p, s.0, s.1)).fold(f64::MAX, f64::min) }
}

/// Joins open contours whose ends touch within `tol`, closing loops where possible.
pub fn join(cs: Vec<Contour>, tol: f64) -> Vec<Contour> {
    let (mut done, mut open): (Vec<_>, Vec<_>) = cs.into_iter().partition(|c| c.closed);
    while let Some(mut c) = open.pop() {
        loop {
            let (s, e) = (c.pts[0], *c.pts.last().unwrap());
            if c.pts.len() > 2 && s.distance(e) <= tol { c.pts.pop(); c.closed = true; break }
            let hit = open.iter().position(|o| [o.pts[0], *o.pts.last().unwrap()].iter().any(|p| p.distance(e) <= tol || p.distance(s) <= tol));
            let Some(i) = hit else { break };
            let mut o = open.swap_remove(i);
            let (os, oe) = (o.pts[0], *o.pts.last().unwrap());
            if os.distance(e) > tol && oe.distance(e) > tol { c.pts.reverse() }
            let e = *c.pts.last().unwrap();
            if os.distance(e) > tol { o.pts.reverse() }
            c.pts.extend(o.pts.into_iter().skip(1));
        }
        done.push(c);
    }
    done
}

/// Signed distance of a grid of points into the region (positive inside).
pub fn inside_distance(mp: &MultiPolygon<f64>, pts: &[Point]) -> Vec<f64> {
    let walls = Walls::new(&rings(mp));
    pts.par_iter().map(|p| if inside(mp, *p) { walls.dist(*p) } else { -1.0 }).collect()
}
