use crate::{app::{After, App, Dialog, Stage}, theme::{self, Tool}};
use eframe::egui::{self, Button, Color32, DragValue, Panel, RichText, ScrollArea, Sense, Ui, vec2};
use kerf_core::{cam::{Fill, Operation, Side, Toolpath}, doc::*, geom, kurbo::{Affine, Vec2}, plugin::ItemKind, post, relief::*, text, tools::{Cutter, Tool as Bit}};
use std::ops::RangeInclusive;

pub struct Form { pub editing: Option<usize>, pub name: String, pub op: Operation, pub tool: usize, open: bool }
impl Default for Form { fn default() -> Self { Form { editing: None, name: String::new(), op: starter(0, 18.0), tool: 0, open: false } } }
const OPS: [(&str, &str, usize); 7] = [("Profile", "Cut around, inside or along vectors", 0), ("Pocket", "Clear the area inside vectors", 0), ("V-Carve", "Carve lettering and artwork with a V-bit", 5), ("Engrave", "Follow vectors at a fixed depth", 1), ("Drill", "Drill at the centre of each vector", 7), ("3D Roughing", "Remove bulk material above a relief", 0), ("3D Finishing", "Smooth final pass over a relief", 3)];
fn starter(i: usize, thick: f64) -> Operation {
    let d = (thick / 3.0).min(5.0);
    match i {
        0 => Operation::Profile { side: Side::Outside, start: 0.0, depth: thick, climb: true, allowance: 0.0, ramp: 20.0, tabs: 4, tab_len: 8.0, tab_height: 3.0f64.min(thick / 3.0) },
        1 => Operation::Pocket { start: 0.0, depth: d, fill: Fill::Offset, angle: 0.0, climb: true, allowance: 0.0, skip_tight: false },
        2 => Operation::VCarve { start: 0.0, flat_depth: None, from_surface: false, cleared_by: None }, 3 => Operation::Engrave { start: 0.0, depth: 0.5 },
        4 => Operation::Drill { start: 0.0, depth: thick, peck: 5.0 }, 5 => Operation::ReliefRough { allowance: 0.5 }, _ => Operation::ReliefFinish { along_y: false },
    }
}
/// A length field shown in the project's units and stored in millimetres.
pub fn length(ui: &mut Ui, v: &mut f64, u: Units, r: RangeInclusive<f64>) -> bool {
    let k = u.scale();
    let mut x = *v / k;
    let c = ui.add(DragValue::new(&mut x).range(r.start() / k..=r.end() / k).speed(if k > 1.0 { 0.01 } else { 0.1 }).max_decimals(if k > 1.0 { 4 } else { 3 }).suffix(format!(" {}", u.label()))).changed();
    if c { *v = x * k }
    c
}
pub fn time(s: f64) -> String { let m = (s / 60.0).round() as i64; if s < 60.0 { format!("{s:.0} s") } else if m < 60 { format!("{m} min") } else { format!("{} h {:02} min", m / 60, m % 60) } }
fn row<R>(ui: &mut Ui, l: &str, f: impl FnOnce(&mut Ui) -> R) -> R { ui.label(l); let r = f(ui); ui.end_row(); r }
fn grid<R>(ui: &mut Ui, id: &str, f: impl FnOnce(&mut Ui) -> R) -> R { egui::Grid::new(id).num_columns(2).spacing([12.0, 7.0]).show(ui, f).inner }
fn wide(ui: &mut Ui, t: &str) -> bool { ui.add_sized([ui.available_width(), 30.0], Button::new(RichText::new(t).strong()).fill(Color32::from_rgb(122, 82, 26))).clicked() }

const TURNS: [(&str, u32); 4] = [("Keep direction", 1), ("Half turns", 2), ("Quarter turns", 4), ("Every 45\u{b0}", 8)];

impl App {
    fn open_inlay(&mut self) { self.status = ("Ready".into(), false); self.dialog = Dialog::Inlay }
    pub fn layout(&mut self, ui: &mut Ui) {
        Panel::top("menu").show(ui, |ui| self.menus(ui));
        Panel::top("stages").show(ui, |ui| ui.horizontal(|ui| {
            ui.add_space(4.0);
            for (n, s, t) in [("1  Draw", Stage::Draw, "Vectors and clipart"), ("2  Relief", Stage::Relief, "3D shapes"), ("3  Toolpaths", Stage::Toolpaths, "How it is cut"), ("4  Preview", Stage::Preview, "See the result")] {
                let on = self.stage == s;
                let b = Button::new(RichText::new(n).size(15.0).color(if on { Color32::BLACK } else { theme::TEXT })).fill(if on { theme::AMBER } else { theme::PANEL }).min_size(vec2(118.0, 32.0));
                if ui.add(b).on_hover_text(t).clicked() { self.stage = s; self.draft.clear() }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Export G-code").clicked() { self.dialog = Dialog::Export }
                let j = &self.doc.job; let k = j.units.scale();
                if ui.button(format!("Stock {} x {} x {} {}", r4(j.width / k), r4(j.height / k), r4(j.thickness / k), j.units.label())).on_hover_text("Stock size, units and zero position").clicked() { self.dialog = Dialog::Job }
            });
        }));
        Panel::bottom("status").show(ui, |ui| ui.horizontal(|ui| {
            if self.busy() { ui.spinner(); ui.label("Calculating"); }
            ui.colored_label(if self.status.1 { theme::RED } else { theme::DIM }, &self.status.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.checkbox(&mut self.snap, "Snap to grid").on_hover_text("Hold Alt to switch off for one move"); ui.weak(format!("{} selected", self.sel.len())); });
        }));
        if self.stage == Stage::Draw { Panel::left("rail").exact_size(50.0).show(ui, |ui| self.rail(ui)); }
        Panel::left("side").default_size(270.0).show(ui, |ui| ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| { ui.add_space(6.0); match self.stage { Stage::Draw => self.draw_panel(ui), Stage::Relief => self.relief_panel(ui), Stage::Toolpaths => self.toolpath_panel(ui), Stage::Preview => self.preview_controls(ui) } }));
        match self.stage {
            Stage::Draw => { Panel::right("lib").default_size(300.0).show(ui, |ui| { ui.add_space(6.0); ui.heading("Library"); self.library_panel(ui, &[ItemKind::Vector, ItemKind::Gadget]) }); }
            Stage::Relief => { Panel::right("lib").default_size(300.0).show(ui, |ui| { ui.add_space(6.0); ui.heading("Relief library"); self.library_panel(ui, &[ItemKind::Heightmap]) }); }
            _ => {}
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| if self.stage == Stage::Preview { self.preview(ui) } else { self.canvas(ui) });
        self.dialogs(&ui.ctx().clone());
    }
    fn menus(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            let item = |ui: &mut Ui, t: &str, k: &str| { let c = ui.add(Button::new(t).shortcut_text(k)).clicked(); if c { ui.close() } c };
            let cmd = if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" };
            ui.menu_button("File", |ui| {
                if item(ui, "New", &format!("{cmd}N")) { self.guard(After::New) }
                if item(ui, "Open...", &format!("{cmd}O")) { self.guard(After::Open) }
                if item(ui, "Save", &format!("{cmd}S")) { self.save(false); }
                if item(ui, "Save As...", &format!("{cmd}Shift+S")) { self.save(true); }
                ui.separator();
                if item(ui, "Import...", &format!("{cmd}I")) { self.import() }
                if item(ui, "Export vectors...", "") { self.export_vectors() }
                if item(ui, "Export relief as STL...", "") { self.export_relief() }
                if item(ui, "Export G-code...", "") { self.dialog = Dialog::Export }
                ui.separator();
                if item(ui, "Quit", "") { self.guard(After::Quit) }
            });
            ui.menu_button("Edit", |ui| {
                if item(ui, "Undo", &format!("{cmd}Z")) { self.undo_step(true) }
                if item(ui, "Redo", &format!("{cmd}Y")) { self.undo_step(false) }
                ui.separator();
                if item(ui, "Duplicate", &format!("{cmd}D")) { self.insert(self.picked(), Vec2::new(5.0, 5.0)) }
                if item(ui, "Delete", "Del") { self.delete() }
                if item(ui, "Select all", &format!("{cmd}A")) { self.select_all() }
            });
            ui.menu_button("Shape", |ui| {
                if item(ui, "Weld", "") { self.boolean(geom::Bool::Union) }
                if item(ui, "Subtract upper shapes", "") { self.boolean(geom::Bool::Subtract) }
                if item(ui, "Keep overlap", "") { self.boolean(geom::Bool::Intersect) }
                ui.separator();
                if item(ui, "Offset...", "") { self.dialog = Dialog::Offset }
                if item(ui, "Copy in rows and columns...", "") { self.dialog = Dialog::Array }
                if item(ui, "Join open vectors", "") { self.join_selection() }
                ui.separator();
                if item(ui, "Nest parts...", "") { self.dialog = Dialog::Nest }
                if item(ui, "Make inlay...", "") { self.open_inlay() }
            });
            ui.menu_button("Machine", |ui| {
                if item(ui, "Stock and zero position...", "") { self.dialog = Dialog::Job }
                if item(ui, "Tool library...", "") { self.dialog = Dialog::Tools }
                if item(ui, "Recalculate toolpaths", "") { self.recalculate() }
            });
            ui.menu_button("Plugins", |ui| {
                if item(ui, "Install from folder...", "") { self.install_plugin() }
                if item(ui, "Reload plugins", "") { self.reload_plugins() }
                ui.separator();
                for p in &self.shelf.lib.plugins { ui.weak(format!("{} - {} items{}", p.name, p.items, if p.bundled { "" } else { " (added)" })).on_hover_text(format!("{}  {}", p.author, p.license)); }
                if let Some(d) = crate::library::plugin_dir() { ui.separator(); ui.weak("Plugin folder"); ui.add(egui::Label::new(RichText::new(d.display().to_string()).small()).selectable(true)); }
            });
            ui.menu_button("Help", |ui| if item(ui, "About Kerfwright", "") { self.dialog = Dialog::About });
        });
    }
    fn rail(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        for (t, tip, k) in Tool::ALL {
            let (r, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
            let on = self.tool == t;
            if on || resp.hovered() { ui.painter().rect_filled(r, 6, if on { theme::AMBER } else { theme::BOARD }); }
            t.icon(ui.painter(), r, if on { Color32::BLACK } else { theme::TEXT });
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, tip));
            if resp.on_hover_text(format!("{tip} ({})", k.name())).clicked() { self.tool = t; self.draft.clear() }
        }
    }
    fn draw_panel(&mut self, ui: &mut Ui) {
        let u = self.doc.job.units;
        match self.tool {
            Tool::Rect => { ui.heading("Rectangle"); grid(ui, "o", |ui| row(ui, "Corner radius", |ui| length(ui, &mut self.corner, u, 0.0..=1000.0))); ui.weak("Drag on the stock. Hold Shift for a square."); }
            Tool::Ellipse => { ui.heading("Ellipse"); ui.weak("Drag on the stock. Hold Shift for a circle."); }
            Tool::Polygon | Tool::Star => { ui.heading(if self.tool == Tool::Star { "Star" } else { "Polygon" }); grid(ui, "o", |ui| { row(ui, "Points", |ui| ui.add(DragValue::new(&mut self.sides).range(3..=100))); if self.tool == Tool::Star { row(ui, "Inner size", |ui| ui.add(egui::Slider::new(&mut self.inner, 0.05..=0.95))); } }); ui.weak("Drag outward from the centre."); }
            Tool::Line | Tool::Curve => { ui.heading(if self.tool == Tool::Line { "Polyline" } else { "Smooth curve" }); ui.weak("Click to add points. Click the first point to close, or press Enter to finish."); }
            Tool::Nodes => { ui.heading("Edit nodes"); ui.weak("Select a vector, then drag its points. Round handles shape the curves."); }
            Tool::Text => { ui.heading("Text"); let mut t = self.text.clone(); self.text_fields(ui, &mut t, u); self.text = t; ui.weak("Click on the stock to place the text."); }
            Tool::Select => self.selection(ui, u),
        }
        ui.add_space(8.0); ui.separator();
        self.layers(ui);
    }
    fn text_fields(&self, ui: &mut Ui, t: &mut text::TextSpec, u: Units) -> bool {
        let mut c = ui.add(egui::TextEdit::multiline(&mut t.text).desired_rows(2).desired_width(f32::INFINITY)).changed();
        grid(ui, "text", |ui| {
            row(ui, "Font", |ui| egui::ComboBox::from_id_salt("font").width(150.0).selected_text(&t.family).show_ui(ui, |ui| for f in &self.fonts { c |= ui.selectable_value(&mut t.family, f.clone(), f).changed() }));
            row(ui, "Size", |ui| c |= length(ui, &mut t.size, u, 0.5..=5000.0));
            row(ui, "Letter gap", |ui| c |= length(ui, &mut t.spacing, u, -50.0..=500.0));
            row(ui, "Bold", |ui| c |= ui.checkbox(&mut t.bold, "").changed());
        });
        c
    }
    fn selection(&mut self, ui: &mut Ui, u: Units) {
        let Some(b) = self.bounds() else { ui.heading("Nothing selected"); ui.weak("Click a vector to select it, or drag a box around several."); return };
        ui.heading(if self.sel.len() == 1 { self.doc.shape(self.sel[0]).map_or(String::new(), |s| s.name.clone()) } else { format!("{} vectors", self.sel.len()) });
        let o = self.doc.job.origin_xy();
        grid(ui, "size", |ui| {
            let (mut x, mut y, mut w, mut h) = (b.x0 - o.x, b.y0 - o.y, b.width(), b.height());
            if row(ui, "X", |ui| length(ui, &mut x, u, -1e5..=1e5)) { self.nudge_to(Vec2::new(x + o.x - b.x0, 0.0)) }
            if row(ui, "Y", |ui| length(ui, &mut y, u, -1e5..=1e5)) { self.nudge_to(Vec2::new(0.0, y + o.y - b.y0)) }
            let a = b.origin().to_vec2();
            if row(ui, "Width", |ui| length(ui, &mut w, u, 0.05..=1e5)) && b.width() > 1e-6 { self.transform(Affine::translate(a) * Affine::scale_non_uniform(w / b.width(), 1.0) * Affine::translate(-a)) }
            if row(ui, "Height", |ui| length(ui, &mut h, u, 0.05..=1e5)) && b.height() > 1e-6 { self.transform(Affine::translate(a) * Affine::scale_non_uniform(1.0, h / b.height()) * Affine::translate(-a)) }
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Rotate left").clicked() { self.about_centre(Affine::rotate(90f64.to_radians())) }
            if ui.button("Rotate right").clicked() { self.about_centre(Affine::rotate(-90f64.to_radians())) }
            if ui.button("Flip across").clicked() { self.about_centre(Affine::scale_non_uniform(-1.0, 1.0)) }
            if ui.button("Flip down").clicked() { self.about_centre(Affine::scale_non_uniform(1.0, -1.0)) }
        });
        ui.label(if self.sel.len() == 1 { "Align to stock" } else { "Align to each other" });
        ui.horizontal(|ui| for (n, k) in [("Left", 0.0), ("Centre", 0.5), ("Right", 1.0)] { if ui.button(n).clicked() { self.align(Some(k), None) } });
        ui.horizontal(|ui| for (n, k) in [("Top", 1.0), ("Middle", 0.5), ("Bottom", 0.0)] { if ui.button(n).clicked() { self.align(None, Some(k)) } });
        ui.label("Combine");
        ui.horizontal(|ui| for (n, o) in [("Weld", geom::Bool::Union), ("Subtract", geom::Bool::Subtract), ("Overlap", geom::Bool::Intersect)] { if ui.add_enabled(self.sel.len() > 1, Button::new(n)).clicked() { self.boolean(o) } });
        ui.horizontal(|ui| { if ui.button("Offset...").clicked() { self.dialog = Dialog::Offset } if ui.button("Array...").clicked() { self.dialog = Dialog::Array } if ui.button("Join").clicked() { self.join_selection() } });
        ui.horizontal(|ui| { if ui.button("Nest parts...").clicked() { self.dialog = Dialog::Nest } if ui.button("Make inlay...").clicked() { self.open_inlay() } });
        if let [id] = self.sel[..] { if let Some(mut t) = self.doc.shape(id).and_then(|s| s.text.clone()) {
            ui.separator(); ui.strong("Text");
            if self.text_fields(ui, &mut t, u) { match text::outline(&t) { Ok(p) if !p.is_empty() => { let s = self.doc.shape_mut(id).unwrap(); s.path = p; s.text = Some(t); self.touch(true) } Ok(_) => self.fail("Text cannot be empty."), Err(e) => self.fail(e) } }
        } }
    }
    fn layers(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| { ui.strong("Layers"); if ui.small_button("Add").clicked() { let n = self.doc.layers.len(); let c = [[94, 200, 190], [150, 180, 255], [235, 140, 180], [170, 215, 110], [215, 190, 130]][n % 5]; self.doc.layers.push(Layer { name: format!("Layer {}", n + 1), color: c, visible: true, locked: false }); self.layer = n; self.touch(false) } if ui.add_enabled(!self.sel.is_empty(), Button::new("Move selection here").small()).clicked() { let l = self.layer; for s in &mut self.doc.shapes { if self.sel.contains(&s.id) { s.layer = l } } self.touch(false) } });
        let (mut c, mut gone) = (false, None);
        for i in 0..self.doc.layers.len() { let n = self.doc.layers.len(); let l = &mut self.doc.layers[i]; ui.horizontal(|ui| {
            if ui.radio(self.layer == i, "").on_hover_text("New vectors go here").clicked() { self.layer = i }
            c |= ui.color_edit_button_srgb(&mut l.color).changed();
            c |= ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(82.0)).changed();
            c |= ui.checkbox(&mut l.visible, "Show").changed(); c |= ui.checkbox(&mut l.locked, "Lock").changed();
            if n > 1 && ui.small_button("x").on_hover_text("Delete an empty layer").clicked() { gone = Some(i) }
        }); }
        if let Some(i) = gone { if self.doc.shapes.iter().any(|s| s.layer == i) { self.fail("Move or delete the vectors on this layer first.") } else { self.doc.layers.remove(i); for s in &mut self.doc.shapes { if s.layer > i { s.layer -= 1 } } self.layer = 0; c = true } }
        if c { self.touch(false); self.sel.retain(|i| self.doc.shape(*i).is_some_and(|s| self.doc.layers[s.layer].visible && !self.doc.layers[s.layer].locked)) }
    }
    fn relief_panel(&mut self, ui: &mut Ui) {
        let u = self.doc.job.units;
        ui.heading("Relief");
        ui.weak("Build a 3D surface from vectors, pictures or models.");
        if ui.add_enabled(!self.sel.is_empty(), Button::new("Raise selected vectors")).clicked() {
            self.doc.relief.parts.push(Component { name: format!("Shape {}", self.doc.relief.parts.len() + 1), source: Source::Vectors { ids: self.sel.clone(), profile: Profile::Dome, angle: 45.0 }, height: 5.0, base: 0.0, combine: Combine::Highest, visible: true });
            self.touch(true);
        }
        if ui.button("Import picture or STL...").clicked() { self.import() }
        let mut c = false;
        ui.separator();
        grid(ui, "rel", |ui| {
            let t = self.doc.job.thickness;
            let r = &mut self.doc.relief;
            ui.label("Background depth").on_hover_text("How far the relief's base sits below the stock surface"); c |= length(ui, &mut r.plane, u, 0.0..=t); ui.end_row();
            row(ui, "Detail", |ui| c |= length(ui, &mut r.cell, u, 0.05..=5.0));
            row(ui, "Smoothing", |ui| c |= ui.add(DragValue::new(&mut r.smooth).range(0..=60)).changed());
        });
        ui.separator();
        let (mut gone, mut up) = (None, None);
        for (i, p) in self.doc.relief.parts.iter_mut().enumerate() { ui.push_id(i, |ui| egui::Frame::new().fill(theme::BOARD).inner_margin(8).corner_radius(6).show(ui, |ui| {
            ui.horizontal(|ui| { c |= ui.checkbox(&mut p.visible, "").changed(); c |= ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(120.0)).changed(); if i > 0 && ui.small_button("Up").clicked() { up = Some(i) } if ui.small_button("x").on_hover_text("Remove").clicked() { gone = Some(i) } });
            grid(ui, "part", |ui| {
                row(ui, "Height", |ui| c |= length(ui, &mut p.height, u, 0.0..=500.0));
                row(ui, "Base", |ui| c |= length(ui, &mut p.base, u, -500.0..=500.0));
                row(ui, "Combine", |ui| egui::ComboBox::from_id_salt("cb").selected_text(format!("{:?}", p.combine)).show_ui(ui, |ui| for k in [Combine::Add, Combine::Subtract, Combine::Highest, Combine::Lowest] { c |= ui.selectable_value(&mut p.combine, k, format!("{k:?}")).changed() }));
                match &mut p.source {
                    Source::Vectors { profile, angle, .. } => {
                        row(ui, "Profile", |ui| egui::ComboBox::from_id_salt("pf").selected_text(format!("{profile:?}")).show_ui(ui, |ui| for k in [Profile::Dome, Profile::Bevel, Profile::Flat] { c |= ui.selectable_value(profile, k, format!("{k:?}")).changed() }));
                        if *profile == Profile::Bevel { row(ui, "Slope", |ui| c |= ui.add(DragValue::new(angle).range(1.0..=89.0).suffix("\u{b0}")).changed()); }
                    }
                    Source::Image { x, y, w, h, invert, .. } => {
                        row(ui, "X", |ui| c |= length(ui, x, u, -1e4..=1e4)); row(ui, "Y", |ui| c |= length(ui, y, u, -1e4..=1e4));
                        let a = *w / *h;
                        row(ui, "Width", |ui| if length(ui, w, u, 0.5..=1e4) { *h = *w / a; c = true });
                        row(ui, "Height (Y)", |ui| c |= length(ui, h, u, 0.5..=1e4));
                        row(ui, "Invert", |ui| c |= ui.checkbox(invert, "").changed());
                    }
                }
            });
        })); }
        if let Some(i) = gone { self.doc.relief.parts.remove(i); c = true }
        if let Some(i) = up { self.doc.relief.parts.swap(i, i - 1); c = true }
        if c { self.touch(true) }
        if self.doc.relief.parts.is_empty() { ui.weak("No components yet. Add one from the library on the right.") ; }
    }
    fn toolpath_panel(&mut self, ui: &mut Ui) {
        let u = self.doc.job.units;
        ui.heading("Toolpaths");
        let (mut gone, mut swap, mut edit, mut c) = (None, None, None, false);
        for i in 0..self.doc.toolpaths.len() { let tool = self.doc.tools[self.doc.toolpaths[i].tool].clone(); let t = &mut self.doc.toolpaths[i]; ui.push_id(i, |ui| egui::Frame::new().fill(if self.form.editing == Some(i) { Color32::from_rgb(70, 56, 34) } else { theme::BOARD }).inner_margin(8).corner_radius(6).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| { c |= ui.checkbox(&mut t.visible, "").on_hover_text("Include in preview and export").changed(); ui.strong(&t.name); });
            ui.weak(format!("{} - {}", t.op.label(), tool.name));
            if t.stale { ui.colored_label(theme::AMBER, "Needs calculating"); } else { ui.weak(time(t.stats(&tool).seconds)); }
            ui.horizontal(|ui| { if ui.small_button("Edit").clicked() { edit = Some(i) } if i > 0 && ui.small_button("Up").clicked() { swap = Some(i) } if ui.small_button("Delete").clicked() { gone = Some(i) } });
        })); }
        if c { self.touch(false); self.view.reset() }
        if let Some(i) = swap { self.doc.toolpaths.swap(i, i - 1); self.form.editing = None; self.touch(false); self.view.reset() }
        if let Some(i) = gone { self.doc.toolpaths.remove(i); self.form.editing = None; self.form.open = false; self.touch(false); self.view.reset() }
        if let Some(i) = edit { let t = &self.doc.toolpaths[i]; self.form = Form { editing: Some(i), name: t.name.clone(), op: t.op.clone(), tool: t.tool, open: true }; self.sel = t.sources.clone(); }
        if self.doc.toolpaths.iter().any(|t| t.stale) && !self.busy() && ui.button("Calculate all").clicked() { self.recalculate() }
        ui.separator();
        ui.strong("New toolpath");
        ui.horizontal_wrapped(|ui| for (i, (n, tip, tool)) in OPS.iter().enumerate() { if ui.button(*n).on_hover_text(*tip).clicked() { let t = (*tool).min(self.doc.tools.len() - 1); self.form = Form { editing: None, name: format!("{n} {}", self.doc.toolpaths.len() + 1), op: starter(i, self.doc.job.thickness), tool: t, open: true } } });
        if !self.form.open { return }
        ui.separator();
        ui.heading(self.form.op.label());
        let (f, tools) = (&mut self.form, &self.doc.tools);
        grid(ui, "form", |ui| {
            row(ui, "Name", |ui| ui.add(egui::TextEdit::singleline(&mut f.name).desired_width(150.0)));
            row(ui, "Tool", |ui| egui::ComboBox::from_id_salt("tool").width(150.0).selected_text(&tools[f.tool].name).show_ui(ui, |ui| for (i, t) in tools.iter().enumerate() { ui.selectable_value(&mut f.tool, i, &t.name); }));
            let l = |ui: &mut Ui, n: &str, v: &mut f64| { row(ui, n, |ui| length(ui, v, u, 0.0..=1000.0)); };
            match &mut f.op {
                Operation::Profile { side, start, depth, climb, allowance, ramp, tabs, tab_len, tab_height } => {
                    row(ui, "Cut", |ui| ui.horizontal(|ui| for (n, s) in [("Outside", Side::Outside), ("Inside", Side::Inside), ("On", Side::On)] { ui.selectable_value(side, s, n); }));
                    l(ui, "Start depth", start); l(ui, "Cut depth", depth); l(ui, "Leave on", allowance); l(ui, "Ramp length", ramp);
                    row(ui, "Climb cut", |ui| ui.checkbox(climb, ""));
                    row(ui, "Holding tabs", |ui| ui.add(DragValue::new(tabs).range(0..=100)));
                    if *tabs > 0 { l(ui, "Tab length", tab_len); l(ui, "Tab height", tab_height) }
                }
                Operation::Pocket { start, depth, fill, angle, climb, allowance, skip_tight } => {
                    l(ui, "Start depth", start); l(ui, "Cut depth", depth); l(ui, "Leave on", allowance);
                    row(ui, "Clear by", |ui| ui.horizontal(|ui| { ui.selectable_value(fill, Fill::Offset, "Offset"); ui.selectable_value(fill, Fill::Raster, "Raster"); }));
                    if *fill == Fill::Raster { row(ui, "Angle", |ui| ui.add(DragValue::new(angle).range(-180.0..=180.0).suffix("\u{b0}"))); }
                    row(ui, "Climb cut", |ui| ui.checkbox(climb, ""));
                    row(ui, "Skip tight areas", |ui| ui.checkbox(skip_tight, "").on_hover_text("Leave areas the tool cannot enter for another cutter"));
                }
                Operation::VCarve { start, flat_depth, from_surface, cleared_by } => {
                    l(ui, "Start depth", start);
                    let mut on = flat_depth.is_some();
                    if row(ui, "Limit depth", |ui| ui.checkbox(&mut on, "")).changed() { *flat_depth = on.then_some(3.0) }
                    if let Some(d) = flat_depth { l(ui, "Flat depth", d) }
                    if *start > 0.0 { ui.label("Cut from top").on_hover_text("Step down through the material above the start depth. Needed when nothing has cleared it."); ui.checkbox(from_surface, ""); ui.end_row(); }
                    if flat_depth.is_some() {
                        let mut on = cleared_by.is_some();
                        ui.label("Flats cleared by mill").on_hover_text("An end mill clears the flat areas first, so the V-bit skips them"); if ui.checkbox(&mut on, "").changed() { *cleared_by = on.then_some(6.0) } ui.end_row();
                        if let Some(d) = cleared_by { l(ui, "Mill diameter", d) }
                    }
                }
                Operation::Engrave { start, depth } => { l(ui, "Start depth", start); l(ui, "Cut depth", depth) }
                Operation::Drill { start, depth, peck } => { l(ui, "Start depth", start); l(ui, "Hole depth", depth); l(ui, "Peck depth", peck) }
                Operation::ReliefRough { allowance } => l(ui, "Leave on", allowance),
                Operation::ReliefFinish { along_y } => { row(ui, "Direction", |ui| ui.horizontal(|ui| { ui.selectable_value(along_y, false, "Along X"); ui.selectable_value(along_y, true, "Along Y"); })); }
            }
        });
        if self.form.op.needs_vectors() { ui.colored_label(if self.sel.is_empty() { theme::AMBER } else { theme::DIM }, if self.sel.is_empty() { "Click the vectors to cut on the drawing.".into() } else { format!("Uses the {} selected vectors.", self.sel.len()) }); }
        if wide(ui, "Calculate") {
            if self.form.op.needs_vectors() && self.sel.is_empty() { return self.fail("Select one or more vectors first.") }
            let t = Toolpath { name: self.form.name.clone(), op: self.form.op.clone(), tool: self.form.tool, sources: if self.form.op.needs_vectors() { self.sel.clone() } else { vec![] }, visible: true, moves: Default::default(), stale: true };
            match self.form.editing { Some(i) => self.doc.toolpaths[i] = t, None => { self.doc.toolpaths.push(t); self.form.editing = Some(self.doc.toolpaths.len() - 1) } }
            self.touch(false); self.view.reset(); self.recalculate();
        }
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        let close;
        let err = self.status.1.then(|| self.status.0.clone());
        let modal = |f: &mut dyn FnMut(&mut Ui)| egui::Modal::new(egui::Id::unique("dialog")).show(ctx, |ui| { ui.set_max_width(620.0); f(ui) }).should_close();
        let u = self.doc.job.units;
        match self.dialog {
            Dialog::None => return,
            Dialog::Job => { let mut c = false; close = modal(&mut |ui| {
                ui.heading("Stock and zero position");
                let j = &mut self.doc.job;
                grid(ui, "job", |ui| {
                    row(ui, "Units", |ui| ui.horizontal(|ui| { c |= ui.selectable_value(&mut j.units, Units::Mm, "Millimetres").changed(); c |= ui.selectable_value(&mut j.units, Units::Inch, "Inches").changed(); }));
                    row(ui, "Width (X)", |ui| c |= length(ui, &mut j.width, u, 1.0..=10000.0)); row(ui, "Height (Y)", |ui| c |= length(ui, &mut j.height, u, 1.0..=10000.0)); row(ui, "Thickness (Z)", |ui| c |= length(ui, &mut j.thickness, u, 0.1..=1000.0));
                    row(ui, "Z zero", |ui| ui.horizontal(|ui| { c |= ui.selectable_value(&mut j.z_zero, ZZero::StockTop, "Top of stock").changed(); c |= ui.selectable_value(&mut j.z_zero, ZZero::MachineBed, "Machine bed").changed(); }));
                    row(ui, "X/Y zero", |ui| egui::ComboBox::from_id_salt("org").selected_text(j.origin.label()).show_ui(ui, |ui| for o in Origin::ALL { c |= ui.selectable_value(&mut j.origin, o, o.label()).changed() }));
                    row(ui, "Safe height", |ui| c |= length(ui, &mut j.safe_z, u, 0.5..=500.0));
                });
                if wide(ui, "Done") { ui.close() }
            }); if c { self.touch(true); self.fit = true } }
            Dialog::Tools => { let mut c = false; close = modal(&mut |ui| {
                ui.heading("Tool library");
                ui.weak("Check feeds and speeds for your machine, cutter and material before cutting.");
                let mut gone = None;
                ScrollArea::both().max_height(420.0).show(ui, |ui| egui::Grid::new("tools").striped(true).show(ui, |ui| {
                    for h in ["No.", "Name", "Shape", "Angle", "Diameter", "Pass depth", "Stepover", "Feed", "Plunge", "rpm", ""] { ui.strong(h); } ui.end_row();
                    let k = u.scale();
                    for (i, t) in self.doc.tools.iter_mut().enumerate() {
                        c |= ui.add(DragValue::new(&mut t.number).range(1..=999)).changed();
                        c |= ui.add(egui::TextEdit::singleline(&mut t.name).desired_width(130.0)).changed();
                        let n = match t.cutter { Cutter::EndMill => "End mill", Cutter::BallNose => "Ball nose", Cutter::VBit { .. } => "V-bit", Cutter::Drill => "Drill" };
                        egui::ComboBox::from_id_salt(("cut", i)).width(80.0).selected_text(n).show_ui(ui, |ui| for (n, k) in [("End mill", Cutter::EndMill), ("Ball nose", Cutter::BallNose), ("V-bit", Cutter::VBit { angle: 60.0 }), ("Drill", Cutter::Drill)] { c |= ui.selectable_value(&mut t.cutter, k, n).changed() });
                        if let Cutter::VBit { angle } = &mut t.cutter { c |= ui.add(DragValue::new(angle).range(10.0..=170.0).suffix("\u{b0}")).changed() } else { ui.label(""); }
                        c |= length(ui, &mut t.diameter, u, 0.05..=200.0); c |= length(ui, &mut t.pass_depth, u, 0.05..=200.0);
                        let mut s = t.stepover * 100.0; if ui.add(DragValue::new(&mut s).range(1.0..=100.0).suffix("%")).changed() { t.stepover = s / 100.0; c = true }
                        for v in [&mut t.feed, &mut t.plunge] { let mut x = *v / k; if ui.add(DragValue::new(&mut x).range(1.0 / k..=30000.0 / k).max_decimals(1).suffix(format!(" {}/min", u.label()))).changed() { *v = x * k; c = true } }
                        c |= ui.add(DragValue::new(&mut t.rpm).range(0.0..=60000.0).speed(50.0).max_decimals(0)).changed();
                        if ui.small_button("x").clicked() { gone = Some(i) }
                        ui.end_row();
                    }
                }));
                if let Some(i) = gone { if self.doc.tools.len() > 1 && !self.doc.toolpaths.iter().any(|t| t.tool == i) { self.doc.tools.remove(i); for t in &mut self.doc.toolpaths { if t.tool > i { t.tool -= 1 } } self.form.tool = 0; c = true } else { self.status = ("That tool is used by a toolpath.".into(), true) } }
                ui.horizontal(|ui| {
                    if ui.button("Add tool").clicked() { let n = self.doc.tools.iter().map(|t| t.number).max().unwrap_or(0) + 1; self.doc.tools.push(Bit { name: format!("Tool {n}"), number: n, ..self.doc.tools[0].clone() }); c = true }
                    if ui.button("Use these for new projects").clicked() {
                        let r = crate::app::config_dir().ok_or("No settings folder is available.".to_string()).and_then(|d| std::fs::create_dir_all(&d).and_then(|_| std::fs::write(d.join("tools.json"), kerf_json(&self.doc.tools))).map_err(|e| e.to_string()));
                        self.status = match r { Ok(()) => ("Saved as the default tools.".into(), false), Err(e) => (e, true) };
                    }
                    if ui.button("Done").clicked() { ui.close() }
                });
            }); if c { self.touch(true) } }
            Dialog::Export => { let mut go = false; close = modal(&mut |ui| {
                ui.heading("Export G-code");
                egui::ComboBox::from_label("Machine").width(200.0).selected_text(post::POSTS[self.post].name).show_ui(ui, |ui| for (i, p) in post::POSTS.iter().enumerate() { ui.selectable_value(&mut self.post, i, p.name); });
                ui.separator();
                if self.doc.toolpaths.is_empty() { ui.weak("There are no toolpaths yet."); }
                for t in &mut self.doc.toolpaths { ui.horizontal(|ui| { ui.checkbox(&mut t.visible, &t.name); ui.weak(&self.doc.tools[t.tool].name); if t.stale { ui.colored_label(theme::AMBER, "needs calculating"); } }); }
                if !post::POSTS[self.post].changer { ui.weak("This machine needs a separate file for each tool."); }
                ui.colored_label(theme::AMBER, "Check the preview and run an air cut above the stock before cutting.");
                if self.status.1 { ui.colored_label(theme::RED, &self.status.0); }
                if wide(ui, "Save G-code...") { go = true }
                if ui.button("Close").clicked() { ui.close() }
            }); if go { self.export_gcode(); return } }
            Dialog::Offset => { let mut go = false; close = modal(&mut |ui| { ui.heading("Offset"); grid(ui, "off", |ui| row(ui, "Distance", |ui| length(ui, &mut self.offset, u, -1000.0..=1000.0))); ui.weak("Negative values go inward."); go = wide(ui, "Create offset") }); if go { self.offset_selection(); return } }
            Dialog::Array => { let mut go = false; close = modal(&mut |ui| { ui.heading("Copy in rows and columns"); let a = &mut self.array; grid(ui, "arr", |ui| { row(ui, "Columns", |ui| ui.add(DragValue::new(&mut a.0).range(1..=100))); row(ui, "Rows", |ui| ui.add(DragValue::new(&mut a.1).range(1..=100))); row(ui, "Column spacing", |ui| length(ui, &mut a.2, u, -5000.0..=5000.0)); row(ui, "Row spacing", |ui| length(ui, &mut a.3, u, -5000.0..=5000.0)); }); go = wide(ui, "Create copies") }); if go { self.make_array(); return } }
            Dialog::Nest => { let mut go = false; let n = self.sel.len(); close = modal(&mut |ui| {
                ui.heading("Nest parts");
                ui.label(if n == 0 { "Arranges every visible vector on the stock by its true shape.".into() } else { format!("Arranges the {n} selected vectors on the stock by their true shape.") });
                ui.weak("Anything drawn inside a part moves with it.");
                let f = &mut self.nest;
                grid(ui, "nest", |ui| {
                    ui.label("Gap between parts").on_hover_text("Allow at least the cutter diameter, plus a little"); length(ui, &mut f.gap, u, 0.0..=500.0); ui.end_row();
                    row(ui, "Edge margin", |ui| length(ui, &mut f.margin, u, 0.0..=500.0));
                    row(ui, "Copies of each", |ui| ui.add(DragValue::new(&mut f.copies).range(1..=200)));
                    row(ui, "Turn parts", |ui| egui::ComboBox::from_id_salt("turns").selected_text(TURNS.iter().find(|t| t.1 == f.turns).map_or("", |t| t.0)).show_ui(ui, |ui| for (n, t) in TURNS { ui.selectable_value(&mut f.turns, t, n); }));
                });
                ui.weak("Copies are added to the toolpaths that cut the original.");
                go = wide(ui, "Nest")
            }); if go { self.start_nesting(); return } }
            Dialog::Inlay => { let mut go = false; let n = self.sel.len(); close = modal(&mut |ui| {
                ui.heading("Make inlay");
                let (f, tools) = (&mut self.inlay, &self.doc.tools);
                ui.horizontal(|ui| { ui.selectable_value(&mut f.v, true, "V-carved"); ui.selectable_value(&mut f.v, false, "Straight-sided"); });
                ui.weak(if f.v { "Keeps sharp corners. The plug is mirrored, glued in face down, then cut or planed flush." } else { "Cut with an end mill. Corners are rounded so both parts match. The plug is cut right through the stock." });
                let pick = |ui: &mut Ui, id: &str, v: &mut usize, ok: fn(&Cutter) -> bool| { egui::ComboBox::from_id_salt(id).width(170.0).selected_text(tools.get(*v).filter(|t| ok(&t.cutter)).map_or("Choose", |t| &t.name)).show_ui(ui, |ui| for (i, t) in tools.iter().enumerate().filter(|t| ok(&t.1.cutter)) { ui.selectable_value(v, i, &t.name); }); };
                let mill = |c: &Cutter| *c == Cutter::EndMill;
                grid(ui, "inlay", |ui| {
                    if f.v { row(ui, "V-bit", |ui| pick(ui, "bit", &mut f.bit, |c| matches!(c, Cutter::VBit { .. }))); row(ui, "Clear flats with mill", |ui| ui.checkbox(&mut f.clear, "")); }
                    if !f.v || f.clear { row(ui, "End mill", |ui| pick(ui, "mill", &mut f.mill, mill)); }
                    row(ui, "Pocket depth", |ui| length(ui, &mut f.depth, u, 0.1..=100.0));
                    if f.v {
                        ui.label("Glue space").on_hover_text("Gap left under the plug"); length(ui, &mut f.glue, u, 0.3..=20.0); ui.end_row();
                        ui.label("Gap between boards").on_hover_text("Room to saw the plug's backing board off"); length(ui, &mut f.saw, u, 0.1..=20.0); ui.end_row();
                    } else { ui.label("Fit gap").on_hover_text("Clearance on every side"); length(ui, &mut f.gap, u, 0.0..=5.0); ui.end_row(); }
                    row(ui, "Put the plug", |ui| ui.horizontal(|ui| { ui.selectable_value(&mut f.separate, false, "Beside the design"); ui.selectable_value(&mut f.separate, true, "In its own project"); }));
                });
                if n == 0 { ui.colored_label(theme::AMBER, "Select the design first."); }
                if let Some(e) = &err { ui.colored_label(theme::RED, e); }
                go = wide(ui, "Create pocket and plug")
            }); if go { self.make_inlay(); return } }
            Dialog::About => close = modal(&mut |ui| { ui.heading(format!("Kerfwright {}", env!("CARGO_PKG_VERSION"))); ui.label("Drawing, 3D relief and toolpath software for CNC routers."); ui.label("An independent project, not connected to or endorsed by Vectric."); ui.label("Bundled library artwork is CC0: use it for anything."); if ui.button("Close").clicked() { ui.close() } }),
            Dialog::Unsaved(a) => { let mut pick = 0; close = modal(&mut |ui| { ui.heading("Save your changes?"); ui.label("This project has changes that are not saved."); ui.horizontal(|ui| { if ui.button("Save").clicked() { pick = 1 } if ui.button("Don't save").clicked() { pick = 2 } if ui.button("Cancel").clicked() { ui.close() } }); });
                if pick == 2 || pick == 1 && self.save(false) { self.proceed(a); return } }
        }
        if close { self.dialog = Dialog::None }
    }
}
fn r4(v: f64) -> f64 { (v * 1e4).round() / 1e4 }
fn kerf_json(t: &[Bit]) -> Vec<u8> { serde_json::to_vec_pretty(t).unwrap_or_default() }
