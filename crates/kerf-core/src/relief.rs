use crate::{doc::Document, geom, tools::Tool};
use kurbo::Point;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Profile { Dome, Bevel, Flat }
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Combine { Add, Subtract, Highest, Lowest }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Raster { pub w: usize, pub h: usize, /// 0..=65535, bottom row first.
    pub px: Vec<u16> }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Source {
    Vectors { ids: Vec<u64>, profile: Profile, /// Bevel slope in degrees.
        angle: f64 },
    Image { data: Arc<Raster>, x: f64, y: f64, w: f64, h: f64, invert: bool },
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Component { pub name: String, pub source: Source, pub height: f64, pub base: f64, pub combine: Combine, pub visible: bool }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Relief { pub parts: Vec<Component>, /// How far the relief's zero plane sits below the stock top.
    pub plane: f64, pub cell: f64, pub smooth: u32 }
impl Default for Relief { fn default() -> Self { Relief { parts: vec![], plane: 8.0, cell: 0.5, smooth: 0 } } }

/// Regular height grid; samples sit on cell centres.
#[derive(Clone, Debug)]
pub struct Field { pub nx: usize, pub ny: usize, pub cell: f64, pub z: Vec<f32> }
impl Field {
    pub fn new(w: f64, h: f64, cell: f64, v: f32) -> Self {
        // Limit memory on very large stock.
        let cell = cell.max((w * h / 4.0e6).sqrt()).max(0.02);
        let (nx, ny) = ((w / cell).ceil().max(2.0) as usize, (h / cell).ceil().max(2.0) as usize);
        Field { nx, ny, cell, z: vec![v; nx * ny] }
    }
    pub fn pos(&self, i: usize) -> Point { Point::new(((i % self.nx) as f64 + 0.5) * self.cell, ((i / self.nx) as f64 + 0.5) * self.cell) }
    pub fn at(&self, p: Point) -> f64 {
        let f = |v: f64, n: usize| { let g = (v / self.cell - 0.5).clamp(0.0, (n - 1) as f64); let i = (g as usize).min(n - 2); (i, g - i as f64) };
        let ((x, u), (y, v)) = (f(p.x, self.nx), f(p.y, self.ny));
        let z = |a: usize, b: usize| self.z[b * self.nx + a] as f64;
        (z(x, y) * (1.0 - u) + z(x + 1, y) * u) * (1.0 - v) + (z(x, y + 1) * (1.0 - u) + z(x + 1, y + 1) * u) * v
    }
    /// Lowest tool-tip height at each cell that does not cut below this surface.
    pub fn compensate(&self, t: &Tool) -> Field {
        let k = (t.radius() / self.cell).ceil() as isize;
        let kernel: Vec<(isize, isize, f32)> = (-k..=k).flat_map(|y| (-k..=k).map(move |x| (x, y)))
            .filter_map(|(x, y)| { let r = ((x * x + y * y) as f64).sqrt() * self.cell; (r <= t.radius()).then(|| (x, y, t.height(r) as f32)) }).collect();
        let (nx, ny) = (self.nx as isize, self.ny as isize);
        let z = (0..self.z.len()).into_par_iter().map(|i| {
            let (x, y) = ((i % self.nx) as isize, (i / self.nx) as isize);
            kernel.iter().filter(|(a, b, _)| x + a >= 0 && x + a < nx && y + b >= 0 && y + b < ny)
                .map(|(a, b, h)| self.z[((y + b) * nx + x + a) as usize] - h).fold(f32::MIN, f32::max)
        }).collect();
        Field { z, ..*self }
    }
}

/// Finished surface in stock coordinates (never above 0), or `None` without visible parts.
pub fn surface(doc: &Document) -> Option<Field> {
    let r = &doc.relief;
    if !r.parts.iter().any(|p| p.visible) { return None }
    let mut f = Field::new(doc.job.width, doc.job.height, r.cell, 0.0);
    let pts: Vec<Point> = (0..f.z.len()).map(|i| f.pos(i)).collect();
    for c in r.parts.iter().filter(|c| c.visible) {
        let vals: Vec<Option<f64>> = match &c.source {
            Source::Vectors { ids, profile, angle } => {
                let d = geom::inside_distance(&geom::region(&doc.contours(ids)), &pts);
                let max = d.iter().cloned().fold(1e-6, f64::max);
                d.into_par_iter().map(|d| (d >= 0.0).then(|| match profile {
                    Profile::Flat => c.height,
                    Profile::Bevel => (d * angle.to_radians().tan()).min(c.height),
                    Profile::Dome => { let t = 1.0 - (d / max).min(1.0); c.height * (1.0 - t * t).sqrt() }
                })).collect()
            }
            Source::Image { data, x, y, w, h, invert } => pts.par_iter().map(|p| {
                let (u, v) = ((p.x - x) / w, (p.y - y) / h);
                ((0.0..1.0).contains(&u) && (0.0..1.0).contains(&v)).then(|| {
                    let f = |t: f64, n: usize| { let g = (t * n as f64 - 0.5).clamp(0.0, (n - 1) as f64); (g as usize, (g as usize + 1).min(n - 1), g.fract()) };
                    let ((x0, x1, a), (y0, y1, b)) = (f(u, data.w), f(v, data.h));
                    let q = |i: usize, j: usize| data.px[j * data.w + i] as f64 / 65535.0;
                    let s = (q(x0, y0) * (1.0 - a) + q(x1, y0) * a) * (1.0 - b) + (q(x0, y1) * (1.0 - a) + q(x1, y1) * a) * b;
                    c.height * if *invert { 1.0 - s } else { s }
                })
            }).collect(),
        };
        for (z, v) in f.z.iter_mut().zip(vals) {
            if let Some(v) = v {
                let v = (v + c.base) as f32;
                *z = match c.combine { Combine::Add => *z + v, Combine::Subtract => *z - v, Combine::Highest => z.max(v), Combine::Lowest => z.min(v) };
            }
        }
    }
    for _ in 0..r.smooth {
        let s = f.z.clone();
        let nx = f.nx;
        for y in 1..f.ny - 1 { for x in 1..nx - 1 { let i = y * nx + x; f.z[i] = (s[i] * 4.0 + s[i - 1] + s[i + 1] + s[i - nx] + s[i + nx]) / 8.0 } }
    }
    let (plane, floor) = (r.plane as f32, -doc.job.thickness as f32);
    f.z.iter_mut().for_each(|z| *z = (*z - plane).clamp(floor, 0.0));
    Some(f)
}
