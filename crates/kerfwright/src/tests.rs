//! Drives the real interface with pointer and keyboard events, without a window.
use crate::{app::*, theme::Tool};
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, RawInput, pos2, vec2};
use kerf_core::kurbo::{Point, Rect};

struct Ui { ctx: egui::Context, app: App, t: f64 }
impl Ui {
    fn new(demo: bool) -> Self {
        let ctx = egui::Context::default();
        let app = App::new(&ctx, Start { demo, ..Default::default() });
        let mut u = Ui { ctx, app, t: 0.0 };
        u.app.snap = false;
        for _ in 0..3 { u.frame(vec![]) }
        u
    }
    fn frame(&mut self, events: Vec<Event>) {
        self.t += 0.05;
        let raw = RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))), time: Some(self.t), events, ..Default::default() };
        let app = &mut self.app;
        let _ = self.ctx.run_ui(raw, |ui| app.frame(ui));
    }
    fn key(&mut self, key: Key, modifiers: Modifiers) { for pressed in [true, false] { self.frame(vec![Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }]) } }
    /// Screen position of a stock position. The drawing area depends on the visible panels.
    fn at(&self, x: f64, y: f64) -> Pos2 { let c = self.app.canvas_centre + self.app.pan; pos2(c.x + x as f32 * self.app.zoom, c.y - y as f32 * self.app.zoom) }
    fn button(&mut self, pos: Pos2, pressed: bool) { self.frame(vec![Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]) }
    fn drag(&mut self, a: (f64, f64), b: (f64, f64)) {
        let (p, q) = (self.at(a.0, a.1), self.at(b.0, b.1));
        self.frame(vec![Event::PointerMoved(p)]);
        self.button(p, true);
        for i in 1..=5 { self.frame(vec![Event::PointerMoved(p + (q - p) * i as f32 / 5.0)]) }
        self.button(q, false);
        self.frame(vec![]);
    }
    fn click(&mut self, a: (f64, f64)) { self.t += 1.0; let p = self.at(a.0, a.1); self.frame(vec![Event::PointerMoved(p)]); self.button(p, true); self.button(p, false); self.frame(vec![]) }
    fn settle(&mut self) { let t = std::time::Instant::now(); while self.app.busy() { assert!(t.elapsed().as_secs() < 60); std::thread::sleep(std::time::Duration::from_millis(5)); self.frame(vec![]) } }
    fn box_(&self, i: usize) -> Rect { self.app.doc.shapes[i].bounds() }
}
fn near(a: Rect, b: (f64, f64, f64, f64)) { assert!([a.x0 - b.0, a.y0 - b.1, a.x1 - b.2, a.y1 - b.3].iter().all(|d| d.abs() < 0.6), "{a:?} is not {b:?}") }

#[test] fn draw_move_resize_undo_redo_delete() {
    let mut u = Ui::new(false);
    u.key(Key::R, Modifiers::NONE);
    assert!(u.app.tool == Tool::Rect);
    u.drag((50.0, 50.0), (110.0, 90.0));
    near(u.box_(0), (50.0, 50.0, 110.0, 90.0));
    u.key(Key::V, Modifiers::NONE);
    u.drag((80.0, 70.0), (100.0, 100.0));
    near(u.box_(0), (70.0, 80.0, 130.0, 120.0));
    u.drag((130.0, 120.0), (190.0, 160.0));
    near(u.box_(0), (70.0, 80.0, 190.0, 160.0));
    u.key(Key::Z, Modifiers::COMMAND);
    near(u.box_(0), (70.0, 80.0, 130.0, 120.0));
    u.key(Key::Z, Modifiers::COMMAND);
    near(u.box_(0), (50.0, 50.0, 110.0, 90.0));
    u.key(Key::Y, Modifiers::COMMAND);
    near(u.box_(0), (70.0, 80.0, 130.0, 120.0));
    u.key(Key::Delete, Modifiers::NONE);
    assert!(u.app.doc.shapes.is_empty());
    u.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(u.app.doc.shapes.len(), 1);
}
#[test] fn select_box_polyline_and_nodes() {
    let mut u = Ui::new(false);
    u.key(Key::L, Modifiers::NONE);
    for p in [(50.0, 50.0), (100.0, 50.0), (100.0, 100.0), (50.0, 50.0)] { u.click(p) }
    assert!(u.app.doc.shapes[0].contours()[0].closed);
    u.key(Key::N, Modifiers::NONE);
    u.drag((100.0, 100.0), (140.0, 130.0));
    near(u.box_(0), (50.0, 50.0, 140.0, 130.0));
    u.key(Key::V, Modifiers::NONE);
    u.click((250.0, 20.0));
    assert!(u.app.sel.is_empty());
    u.drag((30.0, 30.0), (200.0, 180.0));
    assert_eq!(u.app.sel.len(), 1);
}
#[test] fn toolpaths_go_stale_and_undo_keeps_results() {
    let mut u = Ui::new(true);
    u.settle();
    assert!(u.app.doc.toolpaths.iter().all(|t| !t.stale && !t.moves.is_empty()), "{:?}", u.app.status);
    u.app.sel = vec![u.app.doc.shapes[0].id];
    u.key(Key::ArrowRight, Modifiers::NONE);
    assert!(u.app.doc.toolpaths.iter().all(|t| t.stale));
    u.key(Key::Z, Modifiers::COMMAND);
    assert!(u.app.doc.toolpaths.iter().all(|t| !t.stale));
}
#[test] fn every_stage_and_dialog_draws() {
    let mut u = Ui::new(true);
    u.settle();
    for s in [Stage::Draw, Stage::Relief, Stage::Toolpaths, Stage::Preview] { u.app.stage = s; for _ in 0..3 { u.frame(vec![]) } }
    for d in [Dialog::Job, Dialog::Tools, Dialog::Export, Dialog::About, Dialog::Array, Dialog::Offset, Dialog::Nest, Dialog::Inlay, Dialog::Unsaved(After::New)] { u.app.dialog = d; for _ in 0..3 { u.frame(vec![]) } assert!(u.app.dialog != Dialog::None); }
}
#[test] fn arrays_booleans_and_alignment() {
    let mut u = Ui::new(false);
    u.key(Key::R, Modifiers::NONE);
    u.drag((20.0, 20.0), (60.0, 60.0));
    u.app.array = (3, 2, 30.0, 30.0);
    u.app.make_array();
    assert_eq!((u.app.doc.shapes.len(), u.app.sel.len()), (6, 6));
    u.app.boolean(kerf_core::geom::Bool::Union);
    assert_eq!(u.app.doc.shapes.len(), 1);
    near(u.box_(0), (20.0, 20.0, 120.0, 90.0));
    u.app.align(Some(0.5), Some(0.5));
    assert!(u.box_(0).center().distance(Point::new(150.0, 100.0)) < 0.01);
}

#[test] fn nesting_copies_follow_toolpaths_and_undo() {
    let mut u = Ui::new(false);
    u.key(Key::R, Modifiers::NONE);
    u.drag((20.0, 20.0), (70.0, 60.0));
    u.key(Key::E, Modifiers::NONE);
    u.drag((35.0, 30.0), (55.0, 50.0));
    let outer = u.app.doc.shapes[0].id;
    u.app.doc.toolpaths.push(kerf_core::cam::Toolpath { name: "e".into(), op: kerf_core::cam::Operation::Engrave { start: 0.0, depth: 1.0 }, tool: 0, sources: vec![outer], visible: true, moves: Default::default(), stale: true });
    u.app.touch(false);
    u.frame(vec![]);
    u.app.sel.clear();
    u.app.nest.copies = 4;
    u.app.start_nesting();
    u.settle();
    assert_eq!((u.app.doc.shapes.len(), u.app.doc.toolpaths[0].sources.len()), (8, 4), "{}", u.app.status.0);
    // The hole stays centred in every copy.
    let holes: Vec<Rect> = u.app.doc.shapes.iter().map(|s| s.bounds()).filter(|b| b.area() < 600.0).collect();
    let parts: Vec<Rect> = u.app.doc.shapes.iter().map(|s| s.bounds()).filter(|b| b.area() > 600.0).collect();
    assert!(holes.iter().all(|h| parts.iter().any(|p| p.center().distance(h.center()) < 0.6)));
    u.key(Key::Z, Modifiers::COMMAND);
    assert_eq!((u.app.doc.shapes.len(), u.app.doc.toolpaths[0].sources.len()), (2, 1));
    u.app.nest.copies = 100;
    u.app.start_nesting();
    u.settle();
    assert!(u.app.status.1 && u.app.doc.shapes.len() < 200);
}
#[test] fn inlay_from_the_interface() {
    let mut u = Ui::new(false);
    u.key(Key::S, Modifiers::NONE);
    u.app.sides = 5;
    u.drag((60.0, 100.0), (90.0, 100.0));
    for v in [true, false] {
        u.app.inlay.v = v;
        u.app.make_inlay();
        assert!(!u.app.status.1, "{}", u.app.status.0);
        u.settle();
        assert!(u.app.doc.toolpaths.len() >= 2 && u.app.doc.toolpaths.iter().all(|t| !t.stale), "{}", u.app.status.0);
        u.key(Key::Z, Modifiers::COMMAND);
        assert!(u.app.doc.toolpaths.is_empty() && u.app.doc.shapes.len() == 1);
        u.app.sel = vec![u.app.doc.shapes[0].id];
    }
}

#[test] fn detailed_inlay_calculates_every_toolpath() {
    let mut u = Ui::new(false);
    let r = u.app.shelf.lib.items.iter().find(|i| i.name == "Pointed 5-fold rosette").unwrap().vector().unwrap();
    u.app.sel = vec![u.app.doc.add("Rosette", kerf_core::kurbo::Affine::translate((75.0, 100.0)) * kerf_core::kurbo::Affine::scale(90.0) * r, 0)];
    u.app.make_inlay();
    u.settle();
    assert!(u.app.doc.toolpaths.len() >= 3 && u.app.doc.toolpaths.iter().all(|t| !t.stale), "{:?} {}", u.app.doc.toolpaths.iter().map(|t| (&t.name, t.stale)).collect::<Vec<_>>(), u.app.status.0);
}
