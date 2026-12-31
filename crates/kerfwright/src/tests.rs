//! Drives the real interface with pointer and keyboard events, without a window.
use crate::{app::*, theme::Tool};
use eframe::egui::{self, Event, Key, Modifiers, PointerButton, Pos2, RawInput, pos2, vec2};
use kerf_core::kurbo::{Point, Rect};

struct Ui { ctx: egui::Context, app: App, t: f64, tall: f32 }
impl Ui {
    fn new(demo: bool) -> Self {
        let ctx = egui::Context::default();
        let app = App::new(&ctx, Start { demo, ..Default::default() });
        let mut u = Ui { ctx, app, t: 0.0, tall: 900.0 };
        u.app.snap = false;
        for _ in 0..3 { u.frame(vec![]) }
        u
    }
    fn frame(&mut self, events: Vec<Event>) {
        self.t += 0.05;
        let raw = RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1440.0, self.tall))), time: Some(self.t), events, ..Default::default() };
        let app = &mut self.app;
        self.ctx.run_ui(raw, |ui| app.frame(ui)).textures_delta.clear();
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
    /// Presses a visible control by its name, the way a person would.
    fn press(&mut self, name: &str) { let p = self.find(name); self.t += 1.0; self.frame(vec![Event::PointerMoved(p)]); self.button(p, true); self.button(p, false); for _ in 0..3 { self.frame(vec![]) } }
    /// Opens the menu of a visible control.
    fn right(&mut self, name: &str) { let p = self.find(name); self.right_at(p) }
    fn right_at(&mut self, pos: Pos2) {
        self.t += 1.0;
        self.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] { self.frame(vec![Event::PointerButton { pos, button: PointerButton::Secondary, pressed, modifiers: Modifiers::NONE }]) }
        for _ in 0..2 { self.frame(vec![]) }
    }
    fn find(&mut self, name: &str) -> Pos2 {
        self.t += 1.0;
        self.ctx.enable_accesskit();
        let raw = RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1440.0, self.tall))), time: Some(self.t), ..Default::default() };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(raw, |ui| app.frame(ui));
        out.textures_delta.clear();
        let tree = out.platform_output.accesskit_update.expect("accessibility tree");
        let hit: Vec<_> = tree.nodes.iter().filter(|(_, n)| n.label() == Some(name) && !n.is_disabled() && matches!(n.role(), egui::accesskit::Role::Button | egui::accesskit::Role::Tab | egui::accesskit::Role::CheckBox | egui::accesskit::Role::RadioButton)).filter_map(|(_, n)| n.bounds()).collect();
        assert_eq!(hit.len(), 1, "controls named {name}");
        let p = pos2((hit[0].x0 + hit[0].x1) as f32 / 2.0, (hit[0].y0 + hit[0].y1) as f32 / 2.0);
        p
    }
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
    u.app.raise(kerf_core::relief::Profile::Dome);
    u.app.sel = vec![u.app.doc.shapes[0].id];
    u.app.raise(kerf_core::relief::Profile::Dome);
    for v in [Views::Flat, Views::Solid, Views::Side, Views::Stack] { u.app.views = v; for _ in 0..3 { u.frame(vec![]) } }
    u.app.views = Views::Flat;
    for l in [Left::Drawing, Left::Layers, Left::Components, Left::Clipart] { u.app.left = l; for _ in 0..3 { u.frame(vec![]) } }
    for i in 0..7 { u.app.new_toolpath(i); for t in 0..3 { u.app.form.tab = t; for _ in 0..3 { u.frame(vec![]) } } }
    for p in [Page::List, Page::Preview, Page::Save] { u.app.open_page(p); for _ in 0..3 { u.frame(vec![]) } }
    for (t, _, _) in Tool::ALL { u.app.pick_tool(t); for _ in 0..3 { u.frame(vec![]) } assert!(u.app.tool == t); }
    u.app.pick_tool(Tool::Select);
    use Dialog::*;
    for d in [Job, Tools, About, Shortcuts, Move, Size, Rotate, Mirror, Align, Array, Ring, Offset, Fillet, Nest, Inlay, Gadgets, Options, Donate("Thanks"), Unsaved(After::New)] { u.app.open(d); for _ in 0..3 { u.frame(vec![]) } assert!(u.app.dialog == d, "{d:?}"); }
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

#[test] fn icons_parse() { let ctx = egui::Context::default(); ctx.run_ui(RawInput::default(), |ui| for i in crate::theme::Icon::ALL { crate::theme::paint(ui.painter(), *i, egui::Rect::from_min_size(Pos2::ZERO, vec2(24.0, 24.0)), true) }).textures_delta.clear(); }
#[test] fn new_drawing_and_editing_tools() {
    let mut u = Ui::new(false);
    u.key(Key::O, Modifiers::NONE);
    u.drag((100.0, 100.0), (130.0, 100.0));
    near(u.box_(0), (70.0, 70.0, 130.0, 130.0));
    // Half circle through the top.
    u.key(Key::A, Modifiers::NONE);
    for p in [(200.0, 50.0), (240.0, 50.0), (220.0, 70.0)] { u.click(p) }
    near(u.box_(1), (200.0, 50.0, 240.0, 70.0));
    u.key(Key::V, Modifiers::NONE);
    u.app.check_vectors();
    assert_eq!(u.app.sel, [u.app.doc.shapes[1].id]);
    u.app.close_selection();
    assert!(u.app.doc.shapes[1].contours()[0].closed);
    // Six copies of a circle around a point are spread evenly.
    u.app.sel = vec![u.app.doc.shapes[0].id];
    u.app.entry[0] = 150.0; u.app.entry[1] = 100.0;
    u.app.make_ring();
    assert_eq!((u.app.doc.shapes.len(), u.app.sel.len()), (7, 6));
    for s in u.app.picked() { assert!((s.bounds().center().distance(Point::new(150.0, 100.0)) - 50.0).abs() < 0.1) }
    // Rounding a square's corners removes (4 - pi) r^2.
    let id = u.app.doc.add("sq", kerf_core::doc::make::rect(Rect::new(10.0, 10.0, 50.0, 50.0), 0.0), 0);
    u.app.sel = vec![id];
    u.app.round_corners();
    let a = kerf_core::geom::area(&kerf_core::geom::region(&u.app.doc.shape(id).unwrap().contours()));
    assert!((a - (1600.0 - (4.0 - std::f64::consts::PI) * 25.0)).abs() < 0.5, "{a}");
}
#[test] fn tool_database_keeps_toolpaths_on_their_tool() {
    let mut u = Ui::new(true);
    u.settle();
    let before: Vec<String> = u.app.doc.toolpaths.iter().map(|t| u.app.doc.tools[t.tool].name.clone()).collect();
    u.app.open(Dialog::Tools);
    // Tool 1 is unused, so removing it shifts the others.
    u.app.draft_tools.as_mut().unwrap().tools.remove(1);
    u.app.apply_tools();
    let after: Vec<String> = u.app.doc.toolpaths.iter().map(|t| u.app.doc.tools[t.tool].name.clone()).collect();
    assert_eq!(before, after);
    let n = u.app.doc.tools.len();
    u.app.open(Dialog::Tools);
    u.app.draft_tools.as_mut().unwrap().tools.pop();
    for _ in 0..3 { u.frame(vec![]) }
    u.key(Key::Escape, Modifiers::NONE);
    assert!(u.app.dialog == Dialog::None && u.app.doc.tools.len() == n);
}

#[test] fn whole_job_by_pressing_buttons() {
    let mut u = Ui::new(false);
    u.press("Draw rectangle");
    u.press("Create");
    assert_eq!(u.app.doc.shapes.len(), 1);
    u.press("Close");
    // Buttons over the drawing must not click through and clear the selection.
    u.press("Show grid");
    assert!(!u.app.show_grid && u.app.sel.len() == 1);
    u.press("Rotate selected objects");
    u.press("Apply");
    near(u.box_(0), (125.0, 75.0, 175.0, 125.0));
    u.press("Close");
    u.press("Profile toolpath: cut outside, inside or on vectors");
    u.press("Inside / Left");
    u.press("Calculate");
    u.settle();
    assert_eq!(u.app.doc.toolpaths.len(), 1);
    assert!(!u.app.doc.toolpaths[0].stale && !u.app.doc.toolpaths[0].moves.is_empty());
    assert!(matches!(u.app.doc.toolpaths[0].op, kerf_core::cam::Operation::Profile { side: kerf_core::cam::Side::Inside, .. }));
    // Pressing Calculate again updates the same toolpath.
    u.press("Calculate"); u.settle();
    assert_eq!(u.app.doc.toolpaths.len(), 1);
    u.press("Close");
    u.press("Preview toolpaths");
    assert!(u.app.views == Views::Solid);
    u.press("Show result");
    u.press("Close");
    u.press("Save toolpaths as G-code");
    u.press("Close");
    u.press("2D View");
    for (n, t) in [("Layers", Left::Layers), ("Components", Left::Components), ("Clipart", Left::Clipart), ("Design", Left::Drawing)] { u.press(n); assert!(u.app.left == t && u.app.left_open); }
    u.press("Switch to the toolpath panel");
    assert!(!u.app.left_open && u.app.right_open);
    u.press("Switch to the design panel");
    assert!(u.app.left_open && !u.app.right_open);
    // Cancel puts the old job size back.
    u.press("Job setup");
    u.app.doc.job.width = 500.0;
    u.press("Cancel");
    assert_eq!(u.app.doc.job.width, 300.0);
}

#[test] fn f9_centres_the_whole_selection() {
    let mut u = Ui::new(false);
    for x in [10.0, 50.0] { u.app.doc.add("r", kerf_core::doc::make::rect(Rect::new(x, 10.0, x + 20.0, 30.0), 0.0), 0); }
    u.app.select_all();
    u.key(Key::F9, Modifiers::NONE);
    near(u.box_(0), (120.0, 90.0, 140.0, 110.0));
    near(u.box_(1), (160.0, 90.0, 180.0, 110.0));
}

#[test] fn profile_options_and_template_from_the_interface() {
    let mut u = Ui::new(false);
    // Tall enough that nothing on the form needs scrolling.
    u.tall = 1400.0;
    let id = u.app.doc.add("r", kerf_core::doc::make::rect(Rect::new(100.0, 60.0, 180.0, 120.0), 0.0), 0);
    u.app.sel = vec![id];
    u.press("Profile toolpath: cut outside, inside or on vectors");
    u.press("Do separate last pass");
    u.press("Reverse direction");
    u.press("Add ramps to toolpath");
    u.press("Zig Zag");
    u.press("Leads");
    u.press("Add lead in");
    u.press("Straight line");
    u.press("Order");
    u.press("Left to right");
    u.press("Calculate");
    u.settle();
    use kerf_core::cam::*;
    let t = u.app.doc.toolpaths[0].clone();
    assert!(!t.stale, "{}", u.app.status.0);
    let Operation::Profile { finish: f, ramp, .. } = t.op else { panic!() };
    assert!(f.last > 0.0 && f.last_reverse && ramp > 0.0 && f.lead_out);
    assert_eq!((f.ramp, f.order), (Ramp::ZigZag, Order::LeftToRight));
    assert!(matches!(f.lead, Lead::Straight { .. }));
    u.press("Close");
    let b = kerf_core::template::save(&u.app.doc).unwrap();
    u.app.apply_template(&b);
    u.settle();
    assert_eq!(u.app.doc.toolpaths.len(), 2);
    assert!(u.app.doc.toolpaths.iter().all(|t| !t.stale));
    // Adding a template is one undo step.
    u.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(u.app.doc.toolpaths.len(), 1);
}

#[test] fn donation_prompts_can_be_switched_off_for_good() {
    let dir = std::env::temp_dir().join(format!("kerfwright-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("settings.json");
    let start = || { let ctx = egui::Context::default(); let app = App::new(&ctx, Start { settings: Some(file.clone()), ..Default::default() }); let mut u = Ui { ctx, app, t: 0.0, tall: 900.0 }; for _ in 0..4 { u.frame(vec![]) } u };
    let asking = |u: &Ui| matches!(u.app.dialog, Dialog::Donate(_));
    let mut u = start();
    assert!(asking(&u), "asks at first start");
    u.press("Not now");
    assert!(u.app.dialog == Dialog::None);
    let mut u = start();
    assert!(!asking(&u), "only the first start asks");
    // A prompt never replaces an open form.
    u.app.open(Dialog::Job);
    u.app.request_donation("x");
    for _ in 0..3 { u.frame(vec![]) }
    assert!(u.app.dialog == Dialog::Job);
    u.press("OK");
    for _ in 0..4 { u.frame(vec![]) }
    assert!(asking(&u));
    u.press("Don't ask again");
    u.press("Not now");
    u.app.request_donation("x");
    for _ in 0..3 { u.frame(vec![]) }
    assert!(u.app.dialog == Dialog::None);
    let mut u = start();
    u.app.preview_finished();
    for _ in 0..3 { u.frame(vec![]) }
    assert!(u.app.dialog == Dialog::None && !u.app.ask_donation, "stays off after a restart");
    std::fs::remove_dir_all(&dir).unwrap();
}

fn ticks(u: &Ui) -> Vec<bool> { u.app.doc.toolpaths.iter().map(|t| t.visible).collect() }
#[test] fn right_click_menu_on_toolpaths() {
    let mut u = Ui::new(true);
    u.settle();
    u.app.doc.toolpaths.push(u.app.doc.toolpaths[1].clone());
    u.app.doc.toolpaths[2].name = "Second cut".into();
    u.app.touch(false);
    for _ in 0..2 { u.frame(vec![]) }
    // Showing and hiding.
    for (sub, cmd, want) in [("Show", "Show Only This", [false, true, false]), ("Show", "Show All With This Tool", [false, true, true]), ("Show", "Show All But This", [true, false, true]), ("Show", "Show This", [true, true, true]), ("Hide", "Hide This", [true, false, true]), ("Hide", "Hide All", [false; 3]), ("Show", "Show All", [true; 3])] {
        u.right("Cut out"); u.press(sub); u.press(cmd);
        assert_eq!(ticks(&u), want, "{cmd}");
        assert_eq!(u.app.chosen, Some(1));
    }
    // Recalculating one leaves the others alone.
    let before: Vec<_> = u.app.doc.toolpaths.iter().map(|t| t.moves.clone()).collect();
    u.right("Cut out"); u.press("Recalculate"); u.press("Recalculate This"); u.settle();
    let same: Vec<bool> = u.app.doc.toolpaths.iter().zip(&before).map(|(t, b)| std::sync::Arc::ptr_eq(&t.moves, b)).collect();
    assert_eq!(same, [true, false, true]);
    assert!(u.app.doc.toolpaths.iter().all(|t| !t.stale));
    // Renaming in place.
    u.right("Cut out"); u.press("Rename");
    u.key(Key::A, Modifiers::COMMAND);
    u.frame(vec![Event::Text("Outline".into())]);
    u.key(Key::Enter, Modifiers::NONE);
    u.frame(vec![]);
    assert_eq!(u.app.doc.toolpaths[1].name, "Outline");
    u.right("Outline"); u.press("Duplicate");
    assert_eq!(u.app.doc.toolpaths[2].name, "Outline copy");
    u.right("Outline copy"); u.press("Move Up");
    assert_eq!((u.app.doc.toolpaths[1].name.as_str(), u.app.chosen), ("Outline copy", Some(1)));
    // Deleting around an open form keeps the form on its own toolpath.
    u.right("Outline"); u.press("Edit...");
    assert_eq!((u.app.page, u.app.form.editing), (Page::Form, Some(2)));
    u.right("Carve lettering"); u.press("Delete"); u.press("Delete This");
    assert_eq!((u.app.page, u.app.form.editing), (Page::Form, Some(1)));
    u.press("Calculate"); u.settle();
    assert_eq!(u.app.doc.toolpaths.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Outline copy", "Outline", "Second cut"]);
    u.right("Outline"); u.press("Delete"); u.press("Delete This");
    assert_eq!((u.app.page, u.app.form.editing, u.app.doc.toolpaths.len()), (Page::List, None, 2));
    u.app.doc.toolpaths[0].visible = false;
    u.right("Second cut"); u.press("Delete"); u.press("Delete All Invisible");
    assert_eq!(u.app.doc.toolpaths.len(), 1);
    u.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(u.app.doc.toolpaths.len(), 2);
}
#[test] fn choosing_a_row_does_not_retarget_an_open_form() {
    let mut u = Ui::new(true);
    u.settle();
    u.app.edit_toolpath(1);
    u.press("Carve lettering");
    assert_eq!((u.app.chosen, u.app.form.editing), (Some(0), Some(1)));
    u.press("Calculate"); u.settle();
    assert_eq!(u.app.doc.toolpaths.iter().map(|t| t.op.label()).collect::<Vec<_>>(), ["V-Carve", "Profile"]);
}
#[test] fn right_click_menu_on_the_drawing_and_layers() {
    let mut u = Ui::new(false);
    u.key(Key::R, Modifiers::NONE);
    u.drag((50.0, 50.0), (110.0, 90.0));
    u.drag((150.0, 50.0), (200.0, 90.0));
    u.key(Key::V, Modifiers::NONE);
    u.app.sel.clear();
    // Right-clicking a vector selects it, and closing the menu elsewhere keeps the selection.
    let p = u.at(80.0, 70.0);
    u.right_at(p);
    assert_eq!(u.app.sel, [u.app.doc.shapes[0].id]);
    u.click((20.0, 180.0));
    assert_eq!(u.app.sel.len(), 1);
    u.right_at(p); u.press("Move to Layer"); u.press("New Layer");
    assert_eq!((u.app.doc.layers.len(), u.app.doc.shapes[0].layer, u.app.doc.shapes[1].layer), (2, 1, 0));
    u.right_at(p); u.press("Copy to Layer"); u.press("Layer 1");
    assert_eq!((u.app.doc.shapes.len(), u.app.doc.shapes[0].layer, u.app.doc.shapes[2].layer), (3, 1, 0));
    u.press("Layers");
    u.right("Layer 2"); u.press("Hide"); u.press("Hide This");
    assert!(!u.app.doc.layers[1].visible && u.app.doc.layers[0].visible);
    u.right("Layer 2"); u.press("Show"); u.press("Show All");
    u.right("Layer 1"); u.press("Merge Visible");
    assert_eq!(u.app.doc.layers.len(), 1);
    assert!(u.app.doc.shapes.iter().all(|s| s.layer == 0));
    // Side handles stretch one way only.
    u.app.sel = vec![u.app.doc.shapes[1].id];
    u.frame(vec![]);
    u.drag((200.0, 70.0), (240.0, 95.0));
    near(u.box_(1), (150.0, 50.0, 240.0, 90.0));
}
#[test] fn points_can_be_added_and_removed() {
    use crate::canvas::{Spot, delete_node, insert_node, spot};
    use kerf_core::{doc::make, geom, kurbo::Shape as _};
    for base in [make::rect(Rect::new(0.0, 0.0, 40.0, 30.0), 0.0), make::circle(Point::new(20.0, 20.0), 15.0)] {
        let area = base.area();
        let n = base.elements().len();
        for (i, _) in base.elements().iter().enumerate().skip(1) {
            let mut p = base.clone();
            if !insert_node(&mut p, i, 0.4) { continue }
            assert!((p.area() - area).abs() < 0.01 && p.elements().len() == n + 1, "{p:?}");
        }
        for i in 0..n - 1 {
            let mut p = base.clone();
            assert!(delete_node(&mut p, i), "{i} {base:?}");
            assert!(geom::flatten(&p, 0.05).iter().all(|c| c.closed && c.pts.iter().all(|q| q.x.is_finite())) && p.area().abs() < area.abs() + 200.0);
            assert!(matches!(p.elements()[0], kerf_core::kurbo::PathEl::MoveTo(_)));
        }
    }
    let line = kerf_core::kurbo::BezPath::from_svg("M0 0L10 0").unwrap();
    assert!(!delete_node(&mut line.clone(), 0));
    assert_eq!(spot(&line, Point::new(10.2, 0.0), 1.0), Some(Spot::Node(1)));
    assert!(matches!(spot(&line, Point::new(4.0, 0.3), 1.0), Some(Spot::Span(1, t)) if (t - 0.4).abs() < 0.01));
}
