use crate::{cam::Toolpath, geom::{self, Contour}, relief::Relief, text::TextSpec, tools::{self, Tool}};
use kurbo::{Affine, BezPath, Point, Rect, Shape as _};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Units { Mm, Inch }
impl Units {
    pub fn scale(self) -> f64 { if self == Units::Mm { 1.0 } else { 25.4 } }
    pub fn label(self) -> &'static str { if self == Units::Mm { "mm" } else { "in" } }
}
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum ZZero { StockTop, MachineBed }
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Origin { LowerLeft, LowerRight, UpperLeft, UpperRight, Centre }
impl Origin {
    pub const ALL: [Origin; 5] = [Origin::LowerLeft, Origin::LowerRight, Origin::UpperLeft, Origin::UpperRight, Origin::Centre];
    pub fn label(self) -> &'static str { ["Lower left", "Lower right", "Upper left", "Upper right", "Centre"][self as usize] }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job { pub width: f64, pub height: f64, pub thickness: f64, pub units: Units, pub z_zero: ZZero, pub origin: Origin, pub safe_z: f64 }
impl Default for Job {
    fn default() -> Self { Job { width: 300.0, height: 200.0, thickness: 18.0, units: Units::Mm, z_zero: ZZero::StockTop, origin: Origin::LowerLeft, safe_z: 5.0 } }
}
impl Job {
    pub fn origin_xy(&self) -> Point {
        let (w, h) = (self.width, self.height);
        match self.origin {
            Origin::LowerLeft => Point::ZERO, Origin::LowerRight => Point::new(w, 0.0), Origin::UpperLeft => Point::new(0.0, h),
            Origin::UpperRight => Point::new(w, h), Origin::Centre => Point::new(w / 2.0, h / 2.0),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Layer { pub name: String, pub color: [u8; 3], pub visible: bool, pub locked: bool }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Shape { pub id: u64, pub name: String, pub layer: usize, pub path: BezPath, #[serde(default)] pub text: Option<TextSpec> }
impl Shape {
    pub fn bounds(&self) -> Rect { self.path.bounding_box() }
    pub fn contours(&self) -> Vec<Contour> { geom::flatten(&self.path, geom::TOL) }
    pub fn transform(&mut self, a: Affine) {
        self.path.apply_affine(a);
        if let Some(t) = &mut self.text { t.placement = (a * Affine::new(t.placement)).as_coeffs() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Document {
    pub version: u32, pub job: Job, pub layers: Vec<Layer>, pub shapes: Vec<Shape>, pub relief: Relief,
    pub tools: Vec<Tool>, pub toolpaths: Vec<Toolpath>, pub next_id: u64,
}
impl Default for Document {
    fn default() -> Self {
        Document { version: 1, job: Job::default(), layers: vec![Layer { name: "Layer 1".into(), color: [94, 200, 190], visible: true, locked: false }],
            shapes: vec![], relief: Relief::default(), tools: tools::library(), toolpaths: vec![], next_id: 1 }
    }
}
impl Document {
    pub fn add(&mut self, name: &str, path: BezPath, layer: usize) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.shapes.push(Shape { id, name: format!("{name} {id}"), layer, path, text: None });
        id
    }
    pub fn shape(&self, id: u64) -> Option<&Shape> { self.shapes.iter().find(|s| s.id == id) }
    pub fn shape_mut(&mut self, id: u64) -> Option<&mut Shape> { self.shapes.iter_mut().find(|s| s.id == id) }
    pub fn bounds(&self, ids: &[u64]) -> Option<Rect> {
        self.shapes.iter().filter(|s| ids.contains(&s.id)).map(|s| s.bounds()).reduce(|a, b| a.union(b))
    }
    pub fn job_rect(&self) -> Rect { Rect::new(0.0, 0.0, self.job.width, self.job.height) }
    pub fn contours(&self, ids: &[u64]) -> Vec<Contour> {
        self.shapes.iter().filter(|s| ids.contains(&s.id)).flat_map(|s| s.contours()).collect()
    }
    pub fn save(&self, p: &std::path::Path) -> anyhow::Result<()> {
        // Write beside the target first so a failed save cannot damage an existing project.
        let tmp = p.with_extension("kerf.tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(&tmp, p)?;
        Ok(())
    }
    pub fn load(p: &std::path::Path) -> anyhow::Result<Self> {
        let d: Document = serde_json::from_slice(&std::fs::read(p)?)?;
        anyhow::ensure!(d.version == 1, "This project was made by a newer version of Kerfwright.");
        anyhow::ensure!(!d.layers.is_empty() && !d.tools.is_empty(), "The project has no layers or tools.");
        anyhow::ensure!(d.job.width > 0.0 && d.job.height > 0.0 && d.job.thickness > 0.0, "The stock size is not valid.");
        anyhow::ensure!(d.shapes.iter().all(|s| s.layer < d.layers.len()) && d.toolpaths.iter().all(|t| t.tool < d.tools.len()), "The project refers to a missing layer or tool.");
        Ok(d)
    }
}

pub mod make {
    use kurbo::{BezPath, Circle, Ellipse, Point, Rect, RoundedRect, Shape};
    use std::f64::consts::{FRAC_PI_2, TAU};
    pub fn rect(r: Rect, radius: f64) -> BezPath {
        if radius > 0.0 { RoundedRect::from_rect(r, radius).to_path(0.01) } else { r.to_path(0.01) }
    }
    pub fn circle(c: Point, r: f64) -> BezPath { Circle::new(c, r).to_path(0.001) }
    pub fn ellipse(r: Rect) -> BezPath { Ellipse::from_rect(r).to_path(0.001) }
    /// A regular polygon, or a star when `inner` is below 1.
    pub fn star(c: Point, r: f64, n: usize, inner: f64) -> BezPath {
        let star = inner < 1.0;
        let k = if star { n * 2 } else { n };
        let mut p = BezPath::new();
        for i in 0..k {
            let a = FRAC_PI_2 + TAU * i as f64 / k as f64;
            let q = if star && i % 2 == 1 { r * inner } else { r };
            let pt = Point::new(c.x + q * a.cos(), c.y + q * a.sin());
            if i == 0 { p.move_to(pt) } else { p.line_to(pt) }
        }
        p.close_path();
        p
    }
}
