//! Plugins are folders with a `plugin.json`, Rhai scripts and optional SVG/PNG/STL files.
//! Scripts have no file, network or process access and run under an operation limit.
use crate::{doc::Document, geom, io, relief::Raster};
use anyhow::{Context, Result, anyhow, ensure};
use include_dir::{Dir, include_dir};
use kurbo::{Affine, BezPath, Point, Shape as _};
use rayon::prelude::*;
use rhai::{AST, Dynamic, Engine, Scope};
use serde::Deserialize;
use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::{Arc, LazyLock}};

static BUNDLED: Dir = include_dir!("$CARGO_MANIFEST_DIR/../../plugins");

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind { Vector, Heightmap, Gadget }
#[derive(Clone, Debug, Deserialize)]
pub struct Param { pub name: String, pub label: String, pub default: f64, pub min: f64, pub max: f64, #[serde(default)] pub whole: bool }
#[derive(Clone, Deserialize)]
struct Entry {
    kind: ItemKind, category: String, name: String, #[serde(default)] script: Option<String>, #[serde(default)] file: Option<String>,
    #[serde(default)] params: Vec<Param>, /// name -> parameter values
    #[serde(default)] presets: BTreeMap<String, Vec<f64>>,
    #[serde(default = "one")] aspect: f64,
}
fn one() -> f64 { 1.0 }
#[derive(Clone, Deserialize)]
struct Manifest { name: String, #[serde(default)] author: String, #[serde(default)] license: String, items: Vec<Entry> }

enum Code { Script(AST), File(PathBuf) }
/// One library entry: a script or file plus its starting values.
#[derive(Clone)]
pub struct Item { pub kind: ItemKind, pub category: String, pub name: String, pub plugin: String, pub params: Vec<Param>, pub values: Vec<f64>, pub aspect: f64, code: Arc<Code> }
#[derive(Default)]
pub struct Library { pub items: Vec<Item>, pub plugins: Vec<PluginInfo>, pub errors: Vec<String> }
#[derive(Clone)]
pub struct PluginInfo { pub name: String, pub author: String, pub license: String, pub items: usize, pub bundled: bool }

#[derive(Clone, Default)]
struct Pen { path: BezPath }

static ENGINE: LazyLock<Engine> = LazyLock::new(|| {
    let mut e = Engine::new();
    e.set_max_operations(60_000_000);
    e.set_max_call_levels(48);
    e.set_max_expr_depths(128, 64);
    e.set_max_array_size(200_000);
    e.set_max_string_size(100_000);
    e.set_max_map_size(10_000);
    e.register_type_with_name::<Pen>("Pen");
    e.register_fn("pen", Pen::default);
    e.register_fn("move_to", |p: &mut Pen, x: f64, y: f64| p.path.move_to((x, y)));
    e.register_fn("line_to", |p: &mut Pen, x: f64, y: f64| { if p.path.elements().is_empty() { p.path.move_to((x, y)) } else { p.path.line_to((x, y)) } });
    e.register_fn("quad_to", |p: &mut Pen, a: f64, b: f64, x: f64, y: f64| if !p.path.elements().is_empty() { p.path.quad_to((a, b), (x, y)) });
    e.register_fn("curve_to", |p: &mut Pen, a: f64, b: f64, c: f64, d: f64, x: f64, y: f64| if !p.path.elements().is_empty() { p.path.curve_to((a, b), (c, d), (x, y)) });
    e.register_fn("close", |p: &mut Pen| if !p.path.elements().is_empty() { p.path.close_path() });
    e.register_fn("circle", |p: &mut Pen, x: f64, y: f64, r: f64| p.path.extend(kurbo::Circle::new((x, y), r.abs()).to_path(0.0005)));
    e.register_fn("rect", |p: &mut Pen, x: f64, y: f64, w: f64, h: f64| p.path.extend(kurbo::Rect::new(x, y, x + w, y + h).to_path(0.001)));
    // Smooth closed or open curve through [x, y] points.
    e.register_fn("smooth", |p: &mut Pen, pts: rhai::Array, closed: bool| {
        let v: Vec<Point> = pts.iter().filter_map(|q| { let a = q.read_lock::<rhai::Array>()?; Some(Point::new(num(a.first()?)?, num(a.get(1)?)?)) }).collect();
        let n = v.len();
        if n < 2 { return }
        let g = |i: isize| if closed { v[i.rem_euclid(n as isize) as usize] } else { v[i.clamp(0, n as isize - 1) as usize] };
        p.path.move_to(v[0]);
        for i in 0..if closed { n } else { n - 1 } as isize {
            let (a, b, c, d) = (g(i - 1), g(i), g(i + 1), g(i + 2));
            p.path.curve_to(b + (c - a) / 6.0, c - (d - b) / 6.0, c);
        }
        if closed { p.path.close_path() }
    });
    e.register_fn("add", |p: &mut Pen, q: Pen| p.path.extend(q.path));
    e.register_fn("moved", |p: &mut Pen, x: f64, y: f64| Pen { path: Affine::translate((x, y)) * p.path.clone() });
    e.register_fn("rotated", |p: &mut Pen, deg: f64| Pen { path: Affine::rotate(deg.to_radians()) * p.path.clone() });
    e.register_fn("scaled", |p: &mut Pen, x: f64, y: f64| Pen { path: Affine::scale_non_uniform(x, y) * p.path.clone() });
    let op = |o: geom::Bool| move |p: &mut Pen, q: Pen| {
        let f = |b: &BezPath| geom::flatten(b, 0.0008);
        Pen { path: geom::to_path(&geom::rings(&geom::boolean(&[f(&p.path), f(&q.path)], o))) }
    };
    e.register_fn("union", op(geom::Bool::Union));
    e.register_fn("subtract", op(geom::Bool::Subtract));
    e.register_fn("intersect", op(geom::Bool::Intersect));
    e.register_fn("offset", |p: &mut Pen, d: f64| Pen { path: geom::to_path(&geom::rings(&geom::offset(&geom::region(&geom::flatten(&p.path, 0.0008)), d))) });
    e.register_fn("noise", noise);
    e.register_fn("mix", |a: f64, b: f64, t: f64| a + (b - a) * t);
    e.register_fn("clamp", |x: f64, a: f64, b: f64| x.max(a).min(b));
    e.register_fn("smoothstep", |a: f64, b: f64, x: f64| { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) });
    e.register_fn("atan2", |y: f64, x: f64| y.atan2(x));
    e.register_fn("fmod", |a: f64, b: f64| a.rem_euclid(b));
    e
});
fn num(d: &Dynamic) -> Option<f64> { d.as_float().ok().or_else(|| d.as_int().ok().map(|i| i as f64)) }

/// Smooth value noise in 0..1.
fn noise(x: f64, y: f64) -> f64 {
    let h = |a: i64, b: i64| { let mut n = (a.wrapping_mul(374761393)).wrapping_add(b.wrapping_mul(668265263)) as u64; n = (n ^ (n >> 13)).wrapping_mul(1274126177); ((n ^ (n >> 16)) & 0xffff) as f64 / 65535.0 };
    let (i, j) = (x.floor(), y.floor());
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (u, v, i, j) = (s(x - i), s(y - j), i as i64, j as i64);
    (h(i, j) * (1.0 - u) + h(i + 1, j) * u) * (1.0 - v) + (h(i, j + 1) * (1.0 - u) + h(i + 1, j + 1) * u) * v
}
fn script_error(e: impl std::fmt::Display) -> anyhow::Error { anyhow!("Script error: {e}") }

impl Item {
    fn args(&self) -> rhai::Map { self.params.iter().zip(&self.values).map(|(p, v)| (p.name.as_str().into(), if p.whole { Dynamic::from_int(v.round() as i64) } else { Dynamic::from_float(*v) })).collect() }
    /// Outline scaled so its longest side is 1, centred on the origin.
    pub fn vector(&self) -> Result<BezPath> {
        let p = match &*self.code {
            Code::Script(ast) => ENGINE.call_fn::<Pen>(&mut Scope::new(), ast, "draw", (self.args(),)).map_err(script_error)?.path,
            Code::File(f) => { let v = if ext(f) == "dxf" { io::import_dxf(f)? } else { io::import_svg(f)? }; v.into_iter().fold(BezPath::new(), |mut a, b| { a.extend(b); a }) }
        };
        ensure!(p.is_finite() && p.elements().len() > 1, "This item produced no outline.");
        let b = p.bounding_box();
        ensure!(b.width().max(b.height()) > 1e-9, "This item produced no outline.");
        Ok(Affine::scale(1.0 / b.width().max(b.height())) * Affine::translate(-b.center().to_vec2()) * p)
    }
    /// Heights with `size` samples on the longest side.
    pub fn heightmap(&self, size: usize) -> Result<Raster> {
        let ast = match &*self.code {
            Code::File(f) => return if ext(f) == "stl" { Ok(io::import_stl(f)?.0) } else { io::import_image(f) },
            Code::Script(a) => a,
        };
        let (w, h) = if self.aspect >= 1.0 { (size, (size as f64 / self.aspect).round().max(2.0) as usize) } else { ((size as f64 * self.aspect).round().max(2.0) as usize, size) };
        let rows: Result<Vec<Vec<f64>>> = (0..h).into_par_iter().map(|j| {
            let args = Dynamic::from_map(self.args());
            let mut scope = Scope::new();
            (0..w).map(|i| {
                let k = 2.0 / w.max(h) as f64;
                let (x, y) = ((i as f64 + 0.5 - w as f64 / 2.0) * k, (j as f64 + 0.5 - h as f64 / 2.0) * k);
                let v = ENGINE.call_fn::<Dynamic>(&mut scope, ast, "height", (x, y, args.clone())).map_err(script_error)?;
                num(&v).filter(|v| v.is_finite()).context("height() must return a number.")
            }).collect()
        }).collect();
        let z: Vec<f64> = rows?.into_iter().flatten().collect();
        let (lo, hi) = z.iter().fold((0f64, 1e-6f64), |a, v| (a.0.min(*v), a.1.max(*v)));
        Ok(Raster { w, h, px: z.iter().map(|v| ((v - lo) / (hi - lo) * 65535.0) as u16).collect() })
    }
    /// Runs a gadget on the selected outlines and returns new ones, in millimetres.
    pub fn gadget(&self, doc: &Document, selected: &[u64]) -> Result<BezPath> {
        let Code::Script(ast) = &*self.code else { return Err(anyhow!("Gadgets need a script.")) };
        let sel = doc.shapes.iter().filter(|s| selected.contains(&s.id)).fold(BezPath::new(), |mut a, s| { a.extend(s.path.clone()); a });
        let job: rhai::Map = [("width", doc.job.width), ("height", doc.job.height), ("thickness", doc.job.thickness)].map(|(k, v)| (k.into(), Dynamic::from_float(v))).into_iter().collect();
        let p = ENGINE.call_fn::<Pen>(&mut Scope::new(), ast, "run", (self.args(), Pen { path: sel }, job)).map_err(script_error)?.path;
        ensure!(p.is_finite() && !p.is_empty(), "The gadget produced nothing. It may need a selection.");
        Ok(p)
    }
}
fn ext(p: &Path) -> String { p.extension().unwrap_or_default().to_string_lossy().to_lowercase() }

impl Library {
    /// Bundled packs plus every plugin folder inside `user`.
    pub fn load(user: Option<&Path>) -> Library {
        let mut l = Library::default();
        for d in BUNDLED.dirs() {
            let read = |f: &str| d.get_file(d.path().join(f)).and_then(|f| f.contents_utf8()).map(String::from).with_context(|| format!("{f} is missing"));
            if let Err(e) = l.add(read, None) { l.errors.push(format!("{}: {e:#}", d.path().display())) }
        }
        let dirs = user.and_then(|u| std::fs::read_dir(u).ok()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("plugin.json").is_file());
        for d in dirs {
            let read = |f: &str| std::fs::read_to_string(safe(&d, f)?).with_context(|| format!("{f} could not be read"));
            if let Err(e) = l.add(read, Some(&d)) { l.errors.push(format!("{}: {e:#}", d.display())) }
        }
        l
    }
    fn add(&mut self, read: impl Fn(&str) -> Result<String>, dir: Option<&Path>) -> Result<()> {
        let m: Manifest = serde_json::from_str(&read("plugin.json")?).context("plugin.json is not valid")?;
        let mut items = vec![];
        let mut scripts: BTreeMap<String, Arc<Code>> = BTreeMap::new();
        for e in &m.items {
            let code = match (&e.script, &e.file, dir) {
                (Some(s), None, _) => match scripts.get(s) {
                    Some(c) => c.clone(),
                    None => { let c = Arc::new(Code::Script(ENGINE.compile(read(s)?).map_err(|x| anyhow!("{s}: {x}"))?)); scripts.insert(s.clone(), c.clone()); c }
                },
                (None, Some(f), Some(d)) => Arc::new(Code::File(safe(d, f)?)),
                _ => return Err(anyhow!("\"{}\" needs either a script or a file.", e.name)),
            };
            let base: Vec<f64> = e.params.iter().map(|p| p.default).collect();
            let sets = if e.presets.is_empty() { vec![(e.name.clone(), base)] } else { e.presets.iter().map(|(k, v)| (k.clone(), v.clone())).collect() };
            for (name, values) in sets {
                ensure!(values.len() == e.params.len(), "Preset \"{name}\" has the wrong number of values.");
                items.push(Item { kind: e.kind, category: e.category.clone(), name, plugin: m.name.clone(), params: e.params.clone(), values, aspect: e.aspect.clamp(0.05, 20.0), code: code.clone() });
            }
        }
        self.plugins.push(PluginInfo { name: m.name, author: m.author, license: m.license, items: items.len(), bundled: dir.is_none() });
        self.items.extend(items);
        Ok(())
    }
}
/// Keeps manifest paths inside the plugin's own folder.
fn safe(dir: &Path, f: &str) -> Result<PathBuf> {
    let p = Path::new(f);
    ensure!(p.components().all(|c| matches!(c, std::path::Component::Normal(_))), "\"{f}\" points outside the plugin folder.");
    Ok(dir.join(p))
}
