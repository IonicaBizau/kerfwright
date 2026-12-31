use crate::{library::Shelf, panels::Form, theme::{self, Tool}, view3d::View3d};
use eframe::egui::{self, Key, Modifiers};
use kerf_core::{cam::{self, Move}, doc::*, geom::{self, Contour}, inlay, io, kurbo::{Affine, Point, Rect, Vec2}, nest, post, relief::*, text::{self, TextSpec}};
use std::{path::PathBuf, sync::{Arc, mpsc}};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Views { Flat, Solid, Side, Stack }
/// Tabs of the design panel.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Left { Drawing, Layers, Components, Clipart }
/// What the toolpath panel shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page { List, Form, Preview, Save }
#[derive(Default)]
pub struct Start { pub file: Option<PathBuf>, pub demo: bool, pub stage: Option<String>, pub shot: Option<PathBuf>,
    /// Where preferences are kept. Without it nothing is remembered and no donation prompt appears.
    pub settings: Option<PathBuf> }
pub const DONATE: &str = "https://paypal.me/ionicabizau";
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum After { New, Open, Quit }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dialog { None, Job, Tools, About, Shortcuts, Move, Size, Rotate, Mirror, Align, Array, Ring, Offset, Fillet, Nest, Inlay, Gadgets, Options, /// The reason for asking.
    Donate(&'static str), Unsaved(After) }
impl Dialog {
    /// Windows that block the drawing. Everything else opens in the design panel.
    pub fn modal(self) -> bool { matches!(self, Dialog::Tools | Dialog::About | Dialog::Shortcuts | Dialog::Options | Dialog::Donate(_) | Dialog::Unsaved(_)) }
}
/// Tools being edited, each with its index in the project, so Cancel can discard the changes.
pub struct ToolDraft { pub tools: Vec<(Option<usize>, kerf_core::tools::Tool)>, pub at: usize, pub pick: bool }
pub struct NestForm { pub gap: f64, pub margin: f64, pub turns: u32, pub copies: u32 }
pub struct InlayForm { pub v: bool, pub separate: bool, pub depth: f64, pub gap: f64, pub glue: f64, pub saw: f64, pub mill: usize, pub bit: usize, pub clear: bool }
type Layout = Vec<Option<Affine>>;
/// A nesting run: the revision it started from, its parts as shape ids, and the result.
struct Nesting { rev: u64, parts: Vec<Vec<u64>>, rx: mpsc::Receiver<Layout> }
struct Batch { rev: u64, rx: mpsc::Receiver<(usize, anyhow::Result<Vec<Move>>)>, left: usize }

pub struct App {
    pub doc: Document, pub base: Document, pub undo: Vec<Document>, pub redo: Vec<Document>, pub rev: u64, base_rev: u64, saved_rev: u64,
    pub path: Option<PathBuf>, pub sel: Vec<u64>, pub views: Views, pub left: Left, pub left_open: bool, pub right_open: bool, pub page: Page, pub show_grid: bool, pub show_paths: bool, pub zoom_to: Option<Rect>, pub entry: [f64; 4], pub linked: bool, pub relative: bool, pub angle: f64, pub ring: (u32, f64), pub fillet: f64, pub job_was: Option<Job>, pub draft_tools: Option<ToolDraft>, pub settings: Option<PathBuf>, pub ask_donation: bool, /// A donation prompt waiting until no form is open.
    pub donate: Option<&'static str>, /// The toolpath picked in the list, which may differ from the one in the form.
    pub chosen: Option<usize>, pub naming: Option<(crate::menus::Naming, String)>, /// What was right-clicked in node editing.
    pub node_at: Option<(u64, crate::canvas::Spot)>, pub preview_thanked: bool, pub tool: Tool, pub layer: usize,
    pub status: (String, bool), pub dialog: Dialog, pub shelf: Shelf, pub form: Form, pub view: View3d,
    pub pan: egui::Vec2, pub canvas_centre: egui::Pos2, pub zoom: f32, pub fit: bool, pub snap: bool, pub drag: crate::canvas::Drag, pub draft: Vec<Point>, pub cursor: Option<Point>,
    pub cache: (u64, Vec<(u64, Vec<Contour>)>), pub text: TextSpec, pub fonts: Vec<String>, pub sides: usize, pub inner: f64, pub corner: f64,
    pub array: (u32, u32, f64, f64), pub offset: f64, pub post: usize, pub clip: Vec<Shape>, batch: Option<Batch>, nesting: Option<Nesting>, pub nest: NestForm, pub inlay: InlayForm, quitting: bool, title: String,
    shot: Option<(PathBuf, u32)>,
}

pub fn config_dir() -> Option<PathBuf> { dirs::config_dir().map(|d| d.join("Kerfwright")) }
fn new_doc() -> Document {
    let mut d = Document::default();
    if let Some(t) = config_dir().and_then(|c| std::fs::read(c.join("tools.json")).ok()).and_then(|b| serde_json::from_slice::<Vec<_>>(&b).ok()) { if !t.is_empty() { d.tools = t } }
    d
}

impl App {
    pub fn new(ctx: &egui::Context, start: Start) -> Self {
        theme::apply(ctx);
        let doc = new_doc();
        let fonts = text::families();
        let family = ["Arial", "Helvetica", "DejaVu Sans", "Liberation Sans"].iter().find(|f| fonts.iter().any(|g| g == *f)).map(|s| s.to_string()).or(fonts.first().cloned()).unwrap_or_default();
        let mut a = App {
            base: doc.clone(), doc, undo: vec![], redo: vec![], rev: 1, base_rev: 1, saved_rev: 1, path: None, sel: vec![], views: Views::Flat, left: Left::Drawing, left_open: true, right_open: true, page: Page::List, show_grid: true, show_paths: true, zoom_to: None, entry: [150.0, 100.0, 50.0, 50.0], linked: true, relative: true, angle: 90.0, ring: (6, 360.0), fillet: 5.0, job_was: None, draft_tools: None, settings: start.settings.clone(), ask_donation: true, donate: None, chosen: None, naming: None, node_at: None, preview_thanked: false, tool: Tool::Select, layer: 0,
            status: ("Ready".into(), false), dialog: Dialog::None, shelf: Shelf::new(), form: Form::default(), view: View3d::default(), pan: egui::Vec2::ZERO, canvas_centre: egui::Pos2::ZERO, zoom: 2.0, fit: true, snap: true,
            drag: Default::default(), draft: vec![], cursor: None, cache: (0, vec![]), text: TextSpec { text: "Text".into(), family, size: 30.0, bold: false, spacing: 0.0, placement: Affine::IDENTITY.as_coeffs() }, fonts,
            sides: 6, inner: 0.45, corner: 0.0, array: (3, 2, 50.0, 50.0), offset: 5.0, post: 0, clip: vec![], batch: None, nesting: None, nest: NestForm { gap: 8.0, margin: 8.0, turns: 4, copies: 1 }, inlay: InlayForm { v: true, separate: false, depth: 4.0, gap: 0.1, glue: 0.5, saw: 1.5, mill: 1, bit: 5, clear: true }, quitting: false, title: String::new(), shot: start.shot.map(|p| (p, 0)),
        };
        if start.demo { a.demo() }
        if let Some(f) = start.file { a.load(f) }
        if let Some(p) = &a.settings {
            match std::fs::read(p).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
                Some(v) => a.ask_donation = v["ask_donation"].as_bool().unwrap_or(true),
                None => { a.save_settings(); a.request_donation("Welcome to Kerfwright. It is free to use and paid for by donations.") }
            }
        }
        match start.stage.as_deref() {
            Some("relief") => { a.left = Left::Components; a.views = Views::Side }
            Some("clipart") => a.left = Left::Clipart,
            Some("layers") => { a.left = Left::Layers; a.add_layer(); a.doc.layers[0].locked = true }
            Some("save") => a.open_page(Page::Save),
            Some("form") => { a.edit_toolpath(1) }
            Some("tools") => a.open(Dialog::Tools),
            Some("job") => a.open(Dialog::Job),
            Some("preview") => { a.page = Page::Preview; a.views = Views::Solid; a.view.finish_when_ready = true }
            _ => {}
        }
        a
    }
    /// Opens a form in the design panel, or a window.
    pub fn open(&mut self, d: Dialog) {
        self.status = ("Ready".into(), false);
        self.draft.clear();
        if !d.modal() { self.left_open = true; self.left = Left::Drawing; self.tool = Tool::Select }
        if d == Dialog::Job { self.job_was = Some(self.doc.job.clone()) }
        if d == Dialog::Tools { self.draft_tools = Some(ToolDraft { tools: self.doc.tools.iter().cloned().enumerate().map(|(i, t)| (Some(i), t)).collect(), at: 0, pick: false }) }
        if d == Dialog::Ring { self.entry[0] = self.doc.job.width / 2.0; self.entry[1] = self.doc.job.height / 2.0 }
        self.dialog = d;
    }
    pub fn pick_tool(&mut self, t: Tool) {
        self.tool = t; self.draft.clear();
        if !self.dialog.modal() { self.dialog = Dialog::None }
        if self.views == Views::Solid { self.views = Views::Flat }
        if t != Tool::Select { self.left = Left::Drawing }
    }
    /// Replaces the project's tools with the edited list, keeping toolpaths on the right tool.
    pub fn apply_tools(&mut self) {
        let Some(d) = self.draft_tools.take() else { return };
        let map = |i: usize| d.tools.iter().position(|t| t.0 == Some(i));
        for t in &mut self.doc.toolpaths { t.tool = map(t.tool).unwrap_or(0) }
        self.form.tool = if d.pick { d.at } else { map(self.form.tool).unwrap_or(0) };
        let new: Vec<_> = d.tools.into_iter().map(|t| t.1).collect();
        if new != self.doc.tools { self.doc.tools = new; self.touch(true) }
        for i in [&mut self.inlay.mill, &mut self.inlay.bit] { *i = (*i).min(self.doc.tools.len() - 1) }
    }
    pub fn zoom_selection(&mut self) { self.zoom_to = self.bounds() }
    /// Rounds the corners of each selected closed vector.
    pub fn round_corners(&mut self) {
        let r = self.fillet;
        let mut done = 0;
        for s in self.picked() {
            let c = s.contours();
            if r <= 0.0 || c.iter().any(|c| !c.closed) { continue }
            let a = geom::offset(&geom::offset(&geom::region(&c), -r), 2.0 * r);
            let v = geom::rings(&geom::offset(&a, -r));
            if v.is_empty() { continue }
            let t = self.doc.shape_mut(s.id).unwrap();
            t.path = geom::to_path(&v); t.text = None; done += 1;
        }
        if done == 0 { return self.fail("Select closed vectors wide enough for this radius.") }
        self.touch(true);
        self.say(format!("Rounded {done} vectors."));
    }
    pub fn close_selection(&mut self) {
        let mut n = 0;
        for s in self.picked() { let c = s.contours(); if c.iter().any(|c| !c.closed) {
            let v: Vec<Contour> = c.into_iter().map(|c| Contour { closed: c.pts.len() > 2, pts: c.pts }).collect();
            let t = self.doc.shape_mut(s.id).unwrap(); t.path = geom::to_path(&v); t.text = None; n += 1;
        } }
        if n == 0 { return self.fail("Select open vectors to close.") }
        self.touch(true);
        self.say(format!("Closed {n} vectors."));
    }
    /// Selects vectors that pockets and carving cannot use.
    pub fn check_vectors(&mut self) {
        let open: Vec<u64> = self.doc.shapes.iter().filter(|s| self.doc.layers[s.layer].visible && !self.doc.layers[s.layer].locked && s.contours().iter().any(|c| !c.closed)).map(|s| s.id).collect();
        if open.is_empty() { return self.say("Every vector is closed.") }
        self.say(format!("Selected {} open vectors.", open.len()));
        self.sel = open;
    }
    pub fn make_ring(&mut self) {
        let (n, sweep) = self.ring;
        let src = self.picked();
        if src.is_empty() { return self.fail("Select something to copy.") }
        let c = Point::new(self.entry[0], self.entry[1]);
        let step = if (sweep.abs() - 360.0).abs() < 1e-9 { sweep / n as f64 } else { sweep / (n.max(2) - 1) as f64 };
        let mut all = self.sel.clone();
        for i in 1..n { self.insert(src.clone(), Vec2::ZERO); self.transform(Affine::rotate_about((step * i as f64).to_radians(), c)); all.extend(self.sel.clone()) }
        self.sel = all;
    }
    pub fn say(&mut self, s: impl Into<String>) { self.status = (s.into(), false) }
    pub fn fail(&mut self, e: impl std::fmt::Display) { self.status = (e.to_string(), true) }
    /// Records a change. `cuts` marks toolpaths out of date.
    pub fn touch(&mut self, cuts: bool) {
        self.rev += 1;
        if cuts { self.doc.toolpaths.iter_mut().for_each(|t| t.stale = true); self.view.reset() }
    }
    pub fn dirty(&self) -> bool { self.rev != self.saved_rev }
    fn step(&mut self, back: bool) {
        self.commit();
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(d) = from.pop() else { return };
        to.push(std::mem::replace(&mut self.doc, d));
        self.rev += 1;
        self.base = self.doc.clone();
        self.base_rev = self.rev;
        self.sel.retain(|i| self.doc.shape(*i).is_some());
        self.layer = self.layer.min(self.doc.layers.len() - 1);
        if self.page == Page::Form && self.form.editing.is_some() { self.page = Page::List }
        self.form.editing = None;
        self.chosen = self.chosen(); self.naming = None; self.node_at = None;
        self.view.reset();
    }
    fn commit(&mut self) {
        if self.rev == self.base_rev { return }
        self.undo.push(std::mem::replace(&mut self.base, self.doc.clone()));
        if self.undo.len() > 100 { self.undo.remove(0); }
        self.redo.clear();
        self.base_rev = self.rev;
    }
    fn replace(&mut self, d: Document, path: Option<PathBuf>) {
        self.doc = d; self.path = path; self.undo.clear(); self.redo.clear(); self.rev += 1; self.base = self.doc.clone(); self.base_rev = self.rev; self.saved_rev = self.rev;
        self.sel.clear(); self.layer = 0; self.fit = true; self.view = View3d::default(); self.form = Form::default(); self.batch = None; self.draft.clear(); self.page = Page::List; self.tool = Tool::Select; self.chosen = None; self.naming = None; self.node_at = None;
    }
    fn load(&mut self, p: PathBuf) {
        match Document::load(&p) { Ok(d) => { self.replace(d, Some(p)); self.say("Opened. Toolpaths are being recalculated."); self.recalculate() } Err(e) => self.fail(format!("Could not open the file: {e:#}")) }
    }
    pub fn save(&mut self, ask: bool) -> bool {
        let p = match &self.path { Some(p) if !ask => p.clone(), _ => { let Some(p) = rfd::FileDialog::new().add_filter("Kerfwright project", &["kerf"]).set_file_name("Untitled.kerf").save_file() else { return false }; p } };
        match self.doc.save(&p) { Ok(()) => { self.say(format!("Saved {}", p.display())); self.path = Some(p); self.saved_rev = self.rev; true } Err(e) => { self.fail(format!("Could not save: {e:#}")); false } }
    }
    pub fn guard(&mut self, a: After) { if self.dirty() { self.dialog = Dialog::Unsaved(a) } else { self.proceed(a) } }
    pub fn proceed(&mut self, a: After) {
        self.dialog = Dialog::None;
        match a {
            After::New => { self.replace(new_doc(), None); self.open(Dialog::Job) }
            After::Open => if let Some(p) = rfd::FileDialog::new().add_filter("Kerfwright project", &["kerf"]).pick_file() { self.load(p) },
            After::Quit => self.quitting = true,
        }
    }
    pub fn import(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("Vectors, pictures and models", &["svg", "dxf", "png", "jpg", "jpeg", "bmp", "tif", "tiff", "webp", "stl"]).pick_file() else { return };
        let name = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let e = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        let r = match e.as_str() {
            "svg" | "dxf" => (if e == "svg" { io::import_svg(&p) } else { io::import_dxf(&p) }).map(|v| { let n = v.len(); self.sel = v.into_iter().map(|b| self.doc.add(&name, b, self.layer)).collect(); self.left = Left::Drawing; format!("Imported {n} vectors.") }),
            "stl" => io::import_stl(&p).map(|(r, s)| { self.add_relief(&name, r, Some(s)); "Imported the model as a relief.".into() }),
            _ => io::import_image(&p).map(|r| { self.add_relief(&name, r, None); "Imported the picture as a relief. White is high.".into() }),
        };
        match r { Ok(s) => { self.touch(true); self.say(s) } Err(e) => self.fail(format!("Import failed: {e:#}")) }
    }
    pub fn add_relief(&mut self, name: &str, data: Raster, size: Option<[f64; 3]>) {
        let j = &self.doc.job;
        let a = data.w as f64 / data.h as f64;
        let (w, h) = size.map(|s| (s[0], s[1])).unwrap_or_else(|| { let w = (j.width * 0.8).min(j.height * 0.8 * a); (w, w / a) });
        let height = size.map_or(self.doc.relief.plane, |s| s[2]).min(j.thickness);
        let source = Source::Image { data: Arc::new(data), x: (j.width - w) / 2.0, y: (j.height - h) / 2.0, w, h, invert: false };
        self.doc.relief.parts.push(Component { name: name.into(), source, height, base: 0.0, combine: Combine::Highest, visible: true });
        self.left = Left::Components;
        self.touch(true);
    }
    pub fn export_vectors(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).add_filter("DXF", &["dxf"]).set_file_name("drawing.svg").save_file() else { return };
        let v: Vec<_> = self.doc.shapes.iter().filter(|s| self.sel.is_empty() || self.sel.contains(&s.id)).map(|s| s.path.clone()).collect();
        let r = if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dxf")) { io::export_dxf(&p, &v) } else { io::export_svg(&p, self.doc.job.width, self.doc.job.height, &v) };
        match r { Ok(()) => self.say(format!("Exported {} vectors.", v.len())), Err(e) => self.fail(format!("Export failed: {e:#}")) }
    }
    pub fn export_relief(&mut self) {
        let Some(f) = surface(&self.doc) else { return self.fail("There is no relief to export.") };
        let Some(p) = rfd::FileDialog::new().add_filter("STL", &["stl"]).set_file_name("relief.stl").save_file() else { return };
        match io::export_stl(&p, &f) { Ok(()) => self.say("Exported the relief."), Err(e) => self.fail(format!("Export failed: {e:#}")) }
    }
    pub fn export_gcode(&mut self) {
        let post = &post::POSTS[self.post];
        let v: Vec<_> = self.doc.toolpaths.iter().filter(|t| t.visible).collect();
        match post::gcode(&self.doc, &v, post) {
            Err(e) => self.fail(e),
            Ok(g) => if let Some(p) = rfd::FileDialog::new().add_filter("G-code", &[post.ext]).set_file_name(format!("job.{}", post.ext)).save_file() {
                match std::fs::write(&p, g) { Ok(()) => { self.say(format!("Exported {}", p.display())); self.page = Page::List; self.request_donation("Your G-code is saved. Good luck with the cut!") } Err(e) => self.fail(format!("Export failed: {e}")) }
            },
        }
    }
    pub fn save_settings(&mut self) {
        let Some(p) = &self.settings else { return };
        let r = p.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(p, serde_json::json!({ "ask_donation": self.ask_donation }).to_string()));
        if let Err(e) = r { self.fail(format!("The options were not saved: {e}")) }
    }
    /// Asks for a donation once nothing else is open, unless prompts are switched off.
    pub fn request_donation(&mut self, why: &'static str) { if self.ask_donation && self.settings.is_some() { self.donate = Some(why) } }
    pub fn preview_finished(&mut self) { if !self.preview_thanked { self.preview_thanked = true; self.request_donation("Your preview is ready.") } }
    pub fn save_template(&mut self) {
        match kerf_core::template::save(&self.doc) {
            Err(e) => self.fail(e),
            Ok(b) => if let Some(p) = rfd::FileDialog::new().add_filter("Toolpath template", &["kerftemplate"]).set_file_name("toolpaths.kerftemplate").save_file() {
                match std::fs::write(&p, b) { Ok(()) => self.say(format!("Saved template {}", p.display())), Err(e) => self.fail(format!("The template was not saved: {e}")) }
            },
        }
    }
    pub fn load_template(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("Toolpath template", &["kerftemplate"]).pick_file() else { return };
        match std::fs::read(&p) { Ok(b) => self.apply_template(&b), Err(e) => self.fail(format!("The template could not be opened: {e}")) }
    }
    pub fn apply_template(&mut self, bytes: &[u8]) {
        if self.busy() { return self.fail("Wait for the current calculation to finish.") }
        let sel: Vec<u64> = self.sel.iter().copied().filter(|i| self.doc.shape(*i).is_some()).collect();
        match kerf_core::template::load(&mut self.doc, bytes, &sel) {
            Ok(n) => { self.open_page(Page::List); self.touch(false); self.say(format!("Added {n} toolpaths from the template.")); self.recalculate() }
            Err(e) => self.fail(format!("{e:#}")),
        }
    }
    pub fn job_sheet(&mut self) {
        let name = self.path.as_ref().and_then(|p| p.file_stem()).map_or("Job".into(), |n| n.to_string_lossy().to_string());
        match kerf_core::sheet::html(&self.doc, &name) {
            Err(e) => self.fail(e),
            Ok(h) => if let Some(p) = rfd::FileDialog::new().add_filter("Web page", &["html"]).set_file_name(format!("{name} job sheet.html")).save_file() {
                match std::fs::write(&p, h) { Ok(()) => self.say(format!("Saved {}. Open it in a browser to print it.", p.display())), Err(e) => self.fail(format!("The job sheet was not saved: {e}")) }
            },
        }
    }
    pub fn recalculate(&mut self) {
        let todo: Vec<usize> = (0..self.doc.toolpaths.len()).filter(|i| self.doc.toolpaths[*i].stale).collect();
        self.calculate(todo)
    }
    /// Calculates the listed toolpaths in the background.
    pub fn calculate(&mut self, todo: Vec<usize>) {
        if todo.is_empty() { return }
        let (tx, rx) = mpsc::channel();
        self.batch = Some(Batch { rev: self.rev, rx, left: todo.len() });
        let doc = self.doc.clone();
        std::thread::spawn(move || for i in todo { let t = &doc.toolpaths[i]; if tx.send((i, cam::calculate(&doc, &t.op, t.tool, &t.sources))).is_err() { return } });
    }
    pub fn busy(&self) -> bool { self.batch.is_some() || self.nesting.is_some() }
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(mut b) = self.batch.take() else { return };
        while let Ok((i, r)) = b.rx.try_recv() {
            b.left -= 1;
            // Results for a drawing that has since changed are dropped.
            if b.rev != self.rev { continue }
            // Save the undo step first, or the result would replace the state before the edit.
            self.commit();
            match r {
                Ok(m) => { let t = &mut self.doc.toolpaths[i]; t.moves = Arc::new(m); t.stale = false; self.base = self.doc.clone(); let n = self.doc.toolpaths[i].name.clone(); self.say(format!("Calculated {n}.")); self.view.reset() }
                Err(e) => { let n = self.doc.toolpaths[i].name.clone(); self.fail(format!("{n}: {e:#}")) }
            }
        }
        if b.left > 0 { self.batch = Some(b); ctx.request_repaint_after(std::time::Duration::from_millis(50)) }
    }

    pub fn contours(&mut self) -> &[(u64, Vec<Contour>)] {
        if self.cache.0 != self.rev { self.cache = (self.rev, self.doc.shapes.iter().map(|s| (s.id, s.contours())).collect()) }
        &self.cache.1
    }
    pub fn bounds(&self) -> Option<Rect> { self.doc.bounds(&self.sel) }
    pub fn transform(&mut self, a: Affine) {
        if self.sel.is_empty() { return }
        for s in &mut self.doc.shapes { if self.sel.contains(&s.id) { s.transform(a) } }
        self.touch(true);
    }
    pub fn about_centre(&mut self, a: Affine) { if let Some(b) = self.bounds() { let c = b.center().to_vec2(); self.transform(Affine::translate(c) * a * Affine::translate(-c)) } }
    /// Aligns to the stock for one shape, or to the selection's bounds for several.
    pub fn align(&mut self, x: Option<f64>, y: Option<f64>) {
        let Some(all) = self.bounds() else { return };
        let to = if self.sel.len() == 1 { Rect::new(0.0, 0.0, self.doc.job.width, self.doc.job.height) } else { all };
        for s in &mut self.doc.shapes { if self.sel.contains(&s.id) {
            let b = s.bounds();
            let d = |k: Option<f64>, a0: f64, a1: f64, b0: f64, b1: f64| k.map_or(0.0, |k| a0 + (a1 - a0) * k - (b0 + (b1 - b0) * k));
            s.transform(Affine::translate((d(x, to.x0, to.x1, b.x0, b.x1), d(y, to.y0, to.y1, b.y0, b.y1))));
        } }
        self.touch(true);
    }
    pub fn delete(&mut self) { if self.sel.is_empty() { return } let s = std::mem::take(&mut self.sel); self.doc.shapes.retain(|x| !s.contains(&x.id)); self.touch(true) }
    pub fn picked(&self) -> Vec<Shape> { self.doc.shapes.iter().filter(|s| self.sel.contains(&s.id)).cloned().collect() }
    pub fn insert(&mut self, v: Vec<Shape>, by: Vec2) {
        if v.is_empty() { return }
        self.sel.clear();
        for mut s in v { s.id = self.doc.next_id; self.doc.next_id += 1; s.layer = s.layer.min(self.doc.layers.len() - 1); s.transform(Affine::translate(by)); self.sel.push(s.id); self.doc.shapes.push(s) }
        self.touch(true);
    }
    pub fn boolean(&mut self, op: geom::Bool) {
        let v: Vec<Vec<Contour>> = self.picked().iter().map(|s| s.contours()).collect();
        if v.len() < 2 { return self.fail("Select two or more closed vectors.") }
        let r = geom::rings(&geom::boolean(&v, op));
        if r.is_empty() { return self.fail("Nothing would be left.") }
        self.delete();
        self.sel = vec![self.doc.add("Combined", geom::to_path(&r), self.layer)];
        self.touch(true);
    }
    pub fn offset_selection(&mut self) {
        let r = geom::rings(&geom::offset(&geom::region(&self.doc.contours(&self.sel)), self.offset));
        if r.is_empty() { return self.fail("Select closed vectors that are large enough for this offset.") }
        self.sel = vec![self.doc.add("Offset", geom::to_path(&r), self.layer)];
        self.touch(true);
        self.dialog = Dialog::None;
    }
    pub fn join_selection(&mut self) {
        let v = self.doc.contours(&self.sel);
        if v.is_empty() { return self.fail("Select open vectors to join.") }
        let before = v.len();
        let j = geom::join(v, 0.1);
        self.delete();
        let s: Vec<u64> = j.iter().map(|c| self.doc.add("Joined", geom::to_path(std::slice::from_ref(c)), self.layer)).collect();
        self.say(format!("Joined {before} vectors into {}.", s.len()));
        self.sel = s;
        self.touch(true);
    }
    /// Works out the layout in the background; `poll_nesting` applies it.
    pub fn start_nesting(&mut self) {
        let ids = if self.sel.is_empty() { self.select_all(); self.sel.clone() } else { self.sel.clone() };
        let shapes: Vec<(u64, Vec<Contour>)> = self.doc.shapes.iter().filter(|s| ids.contains(&s.id)).map(|s| (s.id, s.contours())).collect();
        if !shapes.iter().any(|s| s.1.iter().any(|c| c.closed)) { return self.fail("Nesting needs closed vectors.") }
        let outlines: Vec<Vec<Contour>> = shapes.iter().map(|s| s.1.clone()).collect();
        let groups = nest::group(&outlines);
        let copies = self.nest.copies.max(1) as usize;
        let (mut parts, mut work) = (vec![], vec![]);
        for g in &groups { for _ in 0..copies { parts.push(g.iter().map(|i| shapes[*i].0).collect()); work.push(g.iter().flat_map(|i| outlines[*i].clone()).collect::<Vec<_>>()) } }
        let o = nest::Options { width: self.doc.job.width, height: self.doc.job.height, gap: self.nest.gap, margin: self.nest.margin, turns: self.nest.turns };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || { let _ = tx.send(nest::nest(&work, &o)); });
        self.nesting = Some(Nesting { rev: self.rev, parts, rx });
        self.dialog = Dialog::None;
        self.say("Nesting...");
    }
    fn poll_nesting(&mut self, ctx: &egui::Context) {
        let Some(n) = self.nesting.take() else { return };
        let layout = match n.rx.try_recv() {
            Ok(l) => l,
            Err(mpsc::TryRecvError::Empty) => { self.nesting = Some(n); ctx.request_repaint_after(std::time::Duration::from_millis(50)); return }
            Err(_) => return self.fail("Nesting stopped unexpectedly. Nothing was moved."),
        };
        if n.rev != self.rev { return self.fail("The drawing changed while nesting, so nothing was moved. Run it again.") }
        let total = layout.len();
        let mut seen = std::collections::HashSet::new();
        let (mut placed, mut sel) = (0, vec![]);
        // Copies are made from the originals before those move.
        let source = self.doc.shapes.clone();
        for (ids, at) in n.parts.iter().zip(layout) {
            let Some(a) = at else { continue };
            placed += 1;
            let first = seen.insert(ids[0]);
            for id in ids {
                if first { self.doc.shape_mut(*id).unwrap().transform(a); sel.push(*id); continue }
                let mut s = source.iter().find(|s| s.id == *id).unwrap().clone();
                s.id = self.doc.next_id;
                self.doc.next_id += 1;
                s.transform(a);
                sel.push(s.id);
                // A copy is cut by the same toolpaths as its original.
                for t in &mut self.doc.toolpaths { if t.sources.contains(id) { t.sources.push(s.id) } }
                self.doc.shapes.push(s);
            }
        }
        if placed > 0 { self.sel = sel; self.touch(true) }
        if placed == total { self.say(format!("Nested {placed} parts.")) } else { self.fail(format!("Nested {placed} of {total} parts. The other {} did not fit; originals that did not fit were left where they were.", total - placed)) }
    }
    pub fn make_inlay(&mut self) {
        let f = &self.inlay;
        let kind = if f.v { inlay::Kind::V { depth: f.depth, glue: f.glue, saw: f.saw, tool: f.bit, clear: f.clear.then_some(f.mill) } } else { inlay::Kind::Straight { depth: f.depth, gap: f.gap, tool: f.mill } };
        let separate = f.separate;
        let mut d = self.doc.clone();
        let (report, plug) = match inlay::create(&mut d, &self.sel, &kind, separate) { Ok(r) => r, Err(e) => return self.fail(format!("{e:#}")) };
        if let Some(plug) = plug {
            let Some(p) = rfd::FileDialog::new().set_title("Save the plug project").add_filter("Kerfwright project", &["kerf"]).set_file_name("Inlay plug.kerf").save_file() else { return };
            if self.path.as_ref() == Some(&p) { return self.fail("Choose a different file: that one is the project you are working on.") }
            if let Err(e) = plug.save(&p) { return self.fail(format!("Could not save the plug: {e:#}")) }
        }
        self.doc = d;
        self.touch(false);
        self.view.reset();
        self.dialog = Dialog::None;
        self.right_open = true; self.page = Page::List;
        if !report.new.is_empty() { self.sel = report.new }
        self.recalculate();
        self.say(if report.lost > 0.002 { format!("Inlay created. Corners were rounded to suit the cutter, removing {:.1}% of the design.", report.lost * 100.0) } else { "Inlay created.".into() });
    }
    pub fn make_array(&mut self) {
        let (nx, ny, dx, dy) = self.array;
        let src = self.picked();
        if src.is_empty() { return self.fail("Select something to copy.") }
        let mut all = self.sel.clone();
        for y in 0..ny { for x in 0..nx { if x + y > 0 { self.insert(src.clone(), Vec2::new(x as f64 * dx, y as f64 * dy)); all.extend(self.sel.clone()) } } }
        self.sel = all;
        self.dialog = Dialog::None;
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let hit = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        let (c, cs) = (Modifiers::COMMAND, Modifiers::COMMAND | Modifiers::SHIFT);
        if hit(cs, Key::S) { self.save(true); }
        if hit(c, Key::S) { self.save(false); }
        if hit(c, Key::O) { self.guard(After::Open) }
        if hit(c, Key::N) { self.guard(After::New) }
        if ctx.egui_wants_keyboard_input() || self.dialog.modal() { return }
        if self.dialog != Dialog::None && self.dialog != Dialog::Job && hit(Modifiers::NONE, Key::Escape) { self.dialog = Dialog::None }
        if hit(Modifiers::NONE, Key::F2) { self.views = Views::Flat }
        if hit(Modifiers::NONE, Key::F3) { self.views = Views::Solid }
        if hit(Modifiers::NONE, Key::F4) { self.snap = !self.snap }
        if hit(Modifiers::NONE, Key::F11) { self.toggle_dock(false) }
        if hit(Modifiers::NONE, Key::F12) { self.toggle_dock(true) }
        if hit(Modifiers::NONE, Key::PageUp) { self.views = Views::Side }
        if hit(Modifiers::NONE, Key::PageDown) { self.views = Views::Stack }
        if hit(cs, Key::Z) || hit(c, Key::Y) { self.step(false) }
        if hit(c, Key::Z) { self.step(true) }
        if hit(c, Key::I) { self.import() }
        if hit(c, Key::A) { self.select_all() }
        if hit(c, Key::D) { self.insert(self.picked(), Vec2::new(5.0, 5.0)) }
        let ev = ctx.input(|i| i.events.clone());
        for e in ev { match e { egui::Event::Copy => self.clip = self.picked(), egui::Event::Cut => { self.clip = self.picked(); self.delete() } egui::Event::Paste(_) => self.insert(self.clip.clone(), Vec2::new(5.0, 5.0)), _ => {} } }
        if self.views == Views::Solid { return }
        if hit(Modifiers::NONE, Key::Delete) || hit(Modifiers::NONE, Key::Backspace) { self.delete() }
        if hit(Modifiers::NONE, Key::F) { self.fit = true }
        if hit(Modifiers::NONE, Key::F9) { self.centre_in_stock() }
        if hit(Modifiers::NONE, Key::J) { self.join_selection() }
        for (t, _, k) in Tool::ALL { if hit(Modifiers::NONE, k) { self.pick_tool(t) } }
        for (k, d) in [(Key::ArrowLeft, (-1.0, 0.0)), (Key::ArrowRight, (1.0, 0.0)), (Key::ArrowUp, (0.0, 1.0)), (Key::ArrowDown, (0.0, -1.0))] { if hit(Modifiers::NONE, k) { self.transform(Affine::translate(d)) } }
    }
    pub fn select_all(&mut self) { self.sel = self.doc.shapes.iter().filter(|s| self.doc.layers[s.layer].visible && !self.doc.layers[s.layer].locked).map(|s| s.id).collect() }
    pub fn undo_step(&mut self, back: bool) { self.step(back) }

    fn demo(&mut self) {
        let d = &mut self.doc;
        let item = |n: &str| self.shelf.lib.items.iter().find(|i| i.name == n).unwrap().clone();
        let place = |i: &kerf_core::plugin::Item, s: f64, x: f64, y: f64| Affine::translate((x, y)) * Affine::scale(s) * i.vector().unwrap();
        let edge = d.add("Plaque", place(&item("Plain scooped wide plaque"), 260.0, 150.0, 100.0), 0);
        let w = d.add("Rosette", place(&item("Full 8-fold rosette"), 46.0, 66.0, 100.0), 0);
        let mut t = self.text.clone();
        t.text = "Oak & Ash".into(); t.size = 32.0; t.bold = true; t.placement = Affine::translate((102.0, 89.0)).as_coeffs();
        let id = d.add("Text", text::outline(&t).unwrap(), 0);
        d.shape_mut(id).unwrap().text = Some(t);
        let mk = |name: &str, op, tool, s: Vec<u64>| cam::Toolpath { name: name.into(), op, tool, sources: s, visible: true, moves: Default::default(), stale: true };
        d.toolpaths = vec![mk("Carve lettering", cam::Operation::VCarve { start: 0.0, flat_depth: None, from_surface: false, cleared_by: None }, 5, vec![id, w]),
            mk("Cut out", cam::Operation::Profile { side: cam::Side::Outside, start: 0.0, depth: 18.0, climb: true, allowance: 0.0, ramp: 20.0, tabs: 4, tab_len: 8.0, tab_height: 3.0, finish: Default::default() }, 0, vec![edge])];
        if std::env::var_os("KERF_DEMO_RELIEF").is_some() { let r = item("Soft 12-fold medallion").heightmap(384).unwrap(); self.add_relief("Medallion", r, None) }
        self.chosen = Some(1);
        self.touch(true);
        // Sample layouts for checking these features by eye.
        match std::env::var("KERF_DEMO").as_deref() {
            Ok("inlay") => { self.replace(new_doc(), None); let r = self.shelf.lib.items.iter().find(|i| i.name == "Pointed 5-fold rosette").unwrap().vector().unwrap(); self.sel = vec![self.doc.add("Rosette", Affine::translate((75.0, 100.0)) * Affine::scale(90.0) * r, 0)]; self.make_inlay() }
            Ok("nest") => { self.replace(new_doc(), None); for (n, x) in [("Curved leafy scroll", 0.0), ("Gear 12 teeth", 60.0), ("Smooth five-petal", 120.0), ("Plain broad pointed shield", 180.0), ("crested broad", 220.0)] { let w = n.to_lowercase(); if let Some(i) = self.shelf.lib.items.iter().find(|i| w.split(' ').filter(|w| w.len() > 3).all(|w| i.name.to_lowercase().contains(w)) && i.kind == kerf_core::plugin::ItemKind::Vector) { self.doc.add(&i.name, Affine::translate((x, 100.0)) * Affine::scale(48.0) * i.vector().unwrap(), 0); } } self.nest.copies = 5; self.nest.gap = 4.0; self.nest.turns = 8; self.start_nesting() }
            Ok("dialog") => { self.sel = vec![self.doc.shapes[1].id]; self.recalculate(); self.open(Dialog::Inlay) }
            _ => self.recalculate(),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) { self.frame(ui) }
    /// For screenshots of menus: KERF_POINTER="x,y;x,y" right-clicks the first place, then points at the others.
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        let Some((_, n)) = &self.shot else { return };
        let Ok(s) = std::env::var("KERF_POINTER") else { return };
        let v: Vec<egui::Pos2> = s.split(';').filter_map(|p| { let mut n = p.split(',').map(|n| n.parse().ok()); Some(egui::pos2(n.next()??, n.next()??)) }).collect();
        raw.events.retain(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::PointerGone));
        // A third number scrolls there, to reach the end of a long form.
        if let (Some(w), 5) = (s.split(',').nth(2).and_then(|w| w.parse().ok()), *n) { raw.events.extend([egui::Event::PointerMoved(v[0]), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, w), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Modifiers::NONE }]) }
        if s.split(',').count() == 3 { return }
        let press = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: Modifiers::NONE };
        match *n { 3 => raw.events.extend([egui::Event::PointerMoved(v[0]), press(v[0], true)]), 4 => raw.events.push(press(v[0], false)), n if n > 6 && (n - 7) / 8 + 1 < v.len() as u32 => raw.events.push(egui::Event::PointerMoved(v[((n - 7) / 8 + 1) as usize])), _ => {} }
    }
}
impl App {
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        self.poll_nesting(&ctx);
        self.keys(&ctx);
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting && self.dirty() && self.shot.is_none() { ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose); self.dialog = Dialog::Unsaved(After::Quit) }
        if self.dialog == Dialog::None && !self.busy() { if let Some(why) = self.donate.take() { self.dialog = Dialog::Donate(why) } }
        self.layout(ui);
        if self.quitting { ctx.send_viewport_cmd(egui::ViewportCommand::Close) }
        // One undo step per finished gesture, not per frame.
        if !ctx.input(|i| i.pointer.any_down()) { self.commit() }
        let t = format!("{}{} - Kerfwright", self.path.as_ref().and_then(|p| p.file_name()).map_or("Untitled".into(), |n| n.to_string_lossy()), if self.dirty() { "*" } else { "" });
        if t != self.title { ctx.send_viewport_cmd(egui::ViewportCommand::Title(t.clone())); self.title = t }
        if let Some((p, n)) = &mut self.shot {
            ctx.request_repaint();
            let settled = self.batch.is_none() && self.nesting.is_none() && !self.view.working() && !self.shelf.working();
            if settled || *n > 0 { *n += 1 }
            if *n == 40 {
                let (p, c) = (p.clone(), ctx.clone());
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |im| {
                    let b: Vec<u8> = im.pixels().iter().flat_map(|c| c.to_array()).collect();
                    if let Err(e) = image::save_buffer(&p, &b, im.resolution()[0] as u32, im.resolution()[1] as u32, image::ColorType::Rgba8) { eprintln!("{e}") }
                    c.send_viewport_cmd(egui::ViewportCommand::Close);
                })));
            }
        }
    }
}
