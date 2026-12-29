//! True-shape nesting. Parts are drawn onto a bit grid, grown by half the gap plus the grid's own
//! error, so parts that share no cell are always at least the gap apart.
use crate::geom::{self, Contour};
use geo::{MultiPolygon, Polygon};
use kurbo::{Affine, Point, Rect};
use rayon::prelude::*;

#[derive(Clone, Debug)]
pub struct Options { pub width: f64, pub height: f64, pub gap: f64, pub margin: f64, /// Evenly spaced angles to try: 1, 2, 4 or 8.
    pub turns: u32 }

struct Mask { rows: Vec<Vec<u64>>, w: usize, h: usize, /// Where the mask's corner sits relative to the rotated part.
    x0: f64, y0: f64 }

fn mask(outline: &[Contour], turn: Affine, grow: f64, cell: f64) -> Option<Mask> {
    let cs: Vec<Contour> = outline.iter().map(|c| Contour { pts: c.pts.iter().map(|p| turn * *p).collect(), closed: true }).collect();
    let mp = geom::offset(&geom::region(&cs), grow);
    let walls = geom::Walls::new(&geom::rings(&mp)).0;
    let b = walls.iter().flat_map(|s| [s.0, s.1]).fold(None, |r: Option<Rect>, p| Some(r.map_or(Rect::from_points(p, p), |r| r.union_pt(p))))?;
    let (w, h) = (((b.width() / cell).ceil() as usize).max(1), ((b.height() / cell).ceil() as usize).max(1));
    let rows = (0..h).map(|j| {
        let y = b.y0 + (j as f64 + 0.5) * cell;
        let mut xs: Vec<f64> = walls.iter().filter(|(a, c)| (a.y <= y) != (c.y <= y)).map(|(a, c)| a.x + (y - a.y) / (c.y - a.y) * (c.x - a.x)).collect();
        xs.sort_by(f64::total_cmp);
        let mut row = vec![0u64; w.div_ceil(64)];
        for s in xs.chunks_exact(2) {
            let (i, k) = (((s[0] - b.x0) / cell - 0.5).ceil().max(0.0) as usize, (((s[1] - b.x0) / cell - 0.5).floor() + 1.0).clamp(0.0, w as f64) as usize);
            for x in i..k { row[x / 64] |= 1 << (x % 64) }
        }
        row
    }).collect();
    Some(Mask { rows, w, h, x0: b.x0, y0: b.y0 })
}

struct Sheet { rows: Vec<Vec<u64>>, w: usize, h: usize }
impl Sheet {
    fn hits(&self, m: &Mask, x: usize, y: usize) -> bool {
        let (k, s) = (x / 64, x % 64);
        m.rows.iter().zip(&self.rows[y..]).any(|(a, b)| a.iter().enumerate().any(|(i, v)| b[k + i] & (v << s) != 0 || s > 0 && b.get(k + i + 1).is_some_and(|b| b & (v >> (64 - s)) != 0)))
    }
    fn fill(&mut self, m: &Mask, x: usize, y: usize) {
        let (k, s) = (x / 64, x % 64);
        for (a, b) in m.rows.iter().zip(&mut self.rows[y..]) { for (i, v) in a.iter().enumerate() { b[k + i] |= v << s; if s > 0 && v >> (64 - s) != 0 { b[k + i + 1] |= v >> (64 - s) } } }
    }
    /// Lowest, then leftmost, free position whose top edge stays below `best`.
    fn find(&self, m: &Mask, best: usize) -> Option<(usize, usize)> {
        if m.w > self.w || m.h > self.h { return None }
        (0..=self.h - m.h).take_while(|y| y + m.h < best).find_map(|y| (0..=self.w - m.w).find(|x| !self.hits(m, *x, y)).map(|x| (x, y)))
    }
}

/// Places each part (its outlines) on the sheet, largest first. Parts that do not fit give `None`.
pub fn nest(parts: &[Vec<Contour>], o: &Options) -> Vec<Option<Affine>> {
    let cell = (o.width.max(o.height) / 500.0).max(0.2);
    // Mask cells already include half the gap, so the usable sheet grows by the same amount.
    let edge = o.margin - o.gap / 2.0;
    let (w, h) = (((o.width - 2.0 * edge) / cell).floor(), ((o.height - 2.0 * edge) / cell).floor());
    if w < 1.0 || h < 1.0 { return vec![None; parts.len()] }
    let mut sheet = Sheet { w: w as usize, h: h as usize, rows: vec![vec![0; (w as usize).div_ceil(64)]; h as usize] };
    // Interior holes are ignored: a part and everything inside it stay together.
    let solid: Vec<Vec<Contour>> = parts.iter().map(|p| {
        let each: Vec<Vec<Contour>> = p.iter().filter(|c| c.closed).map(|c| vec![c.clone()]).collect();
        let u = geom::boolean(&each, geom::Bool::Union);
        geom::rings(&MultiPolygon(u.0.into_iter().map(|p| Polygon::new(p.exterior().clone(), vec![])).collect()))
    }).collect();
    let size: Vec<f64> = solid.iter().map(|s| geom::area(&geom::region(s))).collect();
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by(|a, b| size[*b].total_cmp(&size[*a]).then(a.cmp(b)));
    let mut out = vec![None; parts.len()];
    let turns = o.turns.clamp(1, 36);
    let mut last: Option<(usize, Vec<(Affine, Mask)>)> = None;
    for i in order {
        if size[i] <= 0.0 { continue }
        // Copies reuse the drawn masks.
        if last.as_ref().is_none_or(|l| solid[l.0] != solid[i]) {
            let m = (0..turns).into_par_iter().filter_map(|k| { let a = Affine::rotate(std::f64::consts::TAU * k as f64 / turns as f64); Some((a, mask(&solid[i], a, o.gap / 2.0 + cell * 0.7072, cell)?)) }).collect();
            last = Some((i, m));
        }
        let masks = &last.as_ref().unwrap().1;
        let best = masks.par_iter().enumerate().filter_map(|(k, (_, m))| sheet.find(m, usize::MAX).map(|(x, y)| (y + m.h, x + m.w, k, x, y))).min();
        let Some((_, _, k, x, y)) = best else { continue };
        let (a, m) = &masks[k];
        sheet.fill(m, x, y);
        out[i] = Some(Affine::translate((edge + x as f64 * cell - m.x0, edge + y as f64 * cell - m.y0)) * *a);
    }
    out
}

/// Groups shapes so anything inside another shape's outline travels with it. Returns index lists, outer shape first.
pub fn group(shapes: &[Vec<Contour>]) -> Vec<Vec<usize>> {
    let areas: Vec<f64> = shapes.iter().map(|s| s.iter().filter(|c| c.closed).map(|c| c.signed_area().abs()).fold(0.0, f64::max)).collect();
    let mut order: Vec<usize> = (0..shapes.len()).collect();
    order.sort_by(|a, b| areas[*b].total_cmp(&areas[*a]).then(a.cmp(b)));
    let mut out: Vec<(Vec<MultiPolygon<f64>>, Vec<usize>)> = vec![];
    for i in order {
        let pts: Vec<Point> = shapes[i].iter().flat_map(|c| c.pts.iter().copied()).collect();
        let host = out.iter_mut().find(|(r, _)| !pts.is_empty() && r.iter().any(|r| pts.iter().all(|p| geom::inside(r, *p))));
        match host {
            Some(h) => h.1.push(i),
            None => out.push((shapes[i].iter().filter(|c| c.closed).map(|c| geom::region(std::slice::from_ref(c))).collect(), vec![i])),
        }
    }
    out.into_iter().map(|g| g.1).collect()
}
