//! Forms that open inside the design panel, and the windows that open over everything.
use crate::{app::{App, Dialog}, panels::{card, cutter_name, grid, kerf_json, length, many, pair, row}, theme::{self, Icon, Tool}};
use eframe::egui::{self, Button, Color32, DragValue, ScrollArea, Sense, Ui, vec2};
use kerf_core::{doc::*, kurbo::{Affine, Point, Rect, Vec2}, text, tools::{Cutter, Tool as Bit}};

const TURNS: [(&str, u32); 4] = [("Keep direction", 1), ("Half turns", 2), ("Quarter turns", 4), ("Every 45\u{b0}", 8)];

impl App {
    pub fn centre_in_stock(&mut self) { if let Some(b) = self.bounds() { let j = &self.doc.job; self.nudge_to(Point::new(j.width / 2.0, j.height / 2.0) - b.center()) } }
    /// Options for the active drawing tool, with exact entry where a size makes sense.
    pub fn tool_page(&mut self, ui: &mut Ui) {
        let u = self.doc.job.units;
        let org = self.doc.job.origin_xy();
        theme::title(ui, self.tool.icon(), self.tool.info().0);
        let t = self.tool;
        let sized = matches!(t, Tool::Circle | Tool::Ellipse | Tool::Rect | Tool::Polygon | Tool::Star);
        if sized {
            card(ui, "Shape", |ui| grid(ui, "shape", |ui| {
                if t == Tool::Rect { row(ui, "Corner radius", |ui| length(ui, &mut self.corner, u, 0.0..=1000.0)); }
                if matches!(t, Tool::Polygon | Tool::Star) { row(ui, if t == Tool::Star { "Points" } else { "Sides" }, |ui| ui.add(DragValue::new(&mut self.sides).range(3..=100))); }
                if t == Tool::Star { row(ui, "Inner size", |ui| ui.add(egui::Slider::new(&mut self.inner, 0.05..=0.95))); }
            }));
            card(ui, "Exact Size and Position", |ui| grid(ui, "exact", |ui| {
                let e = &mut self.entry;
                let (mut x, mut y) = (e[0] - org.x, e[1] - org.y);
                if row(ui, "Centre X", |ui| length(ui, &mut x, u, -1e4..=1e4)) { e[0] = x + org.x }
                if row(ui, "Centre Y", |ui| length(ui, &mut y, u, -1e4..=1e4)) { e[1] = y + org.y }
                if matches!(t, Tool::Rect | Tool::Ellipse) { row(ui, "Width (X)", |ui| length(ui, &mut e[2], u, 0.1..=1e4)); row(ui, "Height (Y)", |ui| length(ui, &mut e[3], u, 0.1..=1e4)); }
                else { row(ui, "Diameter", |ui| length(ui, &mut e[2], u, 0.1..=1e4)); }
            }));
        }
        if t == Tool::Text { let mut s = self.text.clone(); card(ui, "Text", |ui| self.text_fields(ui, &mut s, u)); self.text = s; }
        ui.weak(match t {
            Tool::Rect => "Or drag on the drawing. Hold Shift for a square.", Tool::Ellipse => "Or drag on the drawing. Hold Shift for a circle.", Tool::Circle | Tool::Polygon | Tool::Star => "Or drag outward from the centre on the drawing.",
            Tool::Line | Tool::Curve => "Click to add points. Click the first point to close, or press Enter to finish.", Tool::Arc => "Click the start, the end, then a point the arc passes through.", Tool::Nodes => "Select a vector, then drag its points. Round handles shape the curves.",
            Tool::Text => "Click on the drawing to place the text.", Tool::Measure => "Click two points to measure between them.", Tool::Select => "",
        });
        ui.add_space(4.0);
        let (go, close) = if sized { pair(ui, "Create", "Close") } else { (false, ui.button("Close").clicked()) };
        if go {
            let [x, y, w, h] = self.entry;
            let (c, r) = (Point::new(x, y), Rect::new(x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0));
            let (n, p) = match t { Tool::Rect => ("Rectangle", make::rect(r, self.corner.min(w / 2.0).min(h / 2.0))), Tool::Ellipse => ("Ellipse", make::ellipse(r)), Tool::Circle => ("Circle", make::circle(c, w / 2.0)), Tool::Polygon => ("Polygon", make::star(c, w / 2.0, self.sides, 1.0)), _ => ("Star", make::star(c, w / 2.0, self.sides, self.inner.min(0.99))) };
            self.sel = vec![self.doc.add(n, p, self.layer)];
            self.touch(true);
        }
        if close { self.pick_tool(Tool::Select) }
    }
    fn text_fields(&self, ui: &mut Ui, t: &mut text::TextSpec, u: Units) -> bool {
        let mut c = ui.add(egui::TextEdit::multiline(&mut t.text).desired_rows(3).desired_width(f32::INFINITY)).changed();
        grid(ui, "text", |ui| {
            row(ui, "Font", |ui| egui::ComboBox::from_id_salt("font").width(130.0).selected_text(&t.family).show_ui(ui, |ui| for f in &self.fonts { c |= ui.selectable_value(&mut t.family, f.clone(), f).changed() }));
            row(ui, "Text height", |ui| c |= length(ui, &mut t.size, u, 0.5..=5000.0));
            row(ui, "Letter spacing", |ui| c |= length(ui, &mut t.spacing, u, -50.0..=500.0));
            row(ui, "Bold", |ui| c |= ui.checkbox(&mut t.bold, "").changed());
        });
        c
    }
    pub fn text_edit(&mut self, ui: &mut Ui, id: u64) {
        let Some(mut t) = self.doc.shape(id).and_then(|s| s.text.clone()) else { return };
        if self.text_fields(ui, &mut t, self.doc.job.units) { match text::outline(&t) { Ok(p) if !p.is_empty() => { let s = self.doc.shape_mut(id).unwrap(); s.path = p; s.text = Some(t); self.touch(true) } Ok(_) => self.fail("Text cannot be empty."), Err(e) => self.fail(e) } }
    }
    pub fn form_page(&mut self, ui: &mut Ui) {
        let u = self.doc.job.units;
        let n = self.sel.len();
        let mut close = false;
        let picked = |ui: &mut Ui| if n == 0 { ui.colored_label(theme::AMBER, "Select one or more vectors first."); } else { ui.weak(many(n)); };
        match self.dialog {
            Dialog::Job => {
                theme::title(ui, Icon::Job, "Job Setup");
                let was = self.doc.job.clone();
                let j = &mut self.doc.job;
                card(ui, "Job Size", |ui| {
                    grid(ui, "job", |ui| { row(ui, "Width (X)", |ui| length(ui, &mut j.width, u, 1.0..=10000.0)); row(ui, "Height (Y)", |ui| length(ui, &mut j.height, u, 1.0..=10000.0)); row(ui, "Thickness (Z)", |ui| length(ui, &mut j.thickness, u, 0.1..=1000.0)); });
                    ui.horizontal(|ui| { ui.label("Units"); ui.radio_value(&mut j.units, Units::Inch, "inches"); ui.radio_value(&mut j.units, Units::Mm, "mm"); });
                });
                card(ui, "Z Zero Position", |ui| { ui.radio_value(&mut j.z_zero, ZZero::StockTop, "Material surface"); ui.radio_value(&mut j.z_zero, ZZero::MachineBed, "Machine bed"); });
                card(ui, "XY Datum Position", |ui| ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(84.0, 62.0), Sense::hover());
                    let b = r.shrink(9.0);
                    ui.painter().rect_stroke(b, 0, egui::Stroke::new(1.5, theme::TEXT), egui::StrokeKind::Middle);
                    for o in Origin::ALL {
                        let q = Job { width: 1.0, height: 1.0, origin: o, ..j.clone() }.origin_xy();
                        let c = egui::pos2(b.min.x + b.width() * q.x as f32, b.max.y - b.height() * q.y as f32);
                        let s = ui.interact(egui::Rect::from_center_size(c, vec2(18.0, 18.0)), ui.scope_id().with(o.label()), Sense::click());
                        s.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, j.origin == o, o.label()));
                        ui.painter().circle(c, 6.0, Color32::WHITE, egui::Stroke::new(1.0, theme::DIM));
                        if j.origin == o { ui.painter().circle_filled(c, 3.5, theme::RED); }
                        if s.on_hover_text(o.label()).clicked() { j.origin = o }
                    }
                    ui.label(j.origin.label());
                }));
                card(ui, "Clearance", |ui| grid(ui, "safe", |ui| row(ui, "Safe Z height", |ui| length(ui, &mut j.safe_z, u, 0.5..=500.0))));
                let same = |a: &Job, b: &Job| (a.width, a.height, a.thickness, a.safe_z) == (b.width, b.height, b.thickness, b.safe_z) && a.units == b.units && a.z_zero == b.z_zero && a.origin == b.origin;
                if !same(&was, j) { self.touch(true); self.fit = true }
                let (ok, cancel) = pair(ui, "OK", "Cancel");
                if cancel { if let Some(o) = self.job_was.clone() { if !same(&o, &self.doc.job) { self.doc.job = o; self.touch(true); self.fit = true } } }
                close = ok || cancel;
            }
            Dialog::Move => {
                theme::title(ui, Icon::Move, "Move Objects"); picked(ui);
                card(ui, "", |ui| {
                    ui.horizontal(|ui| { ui.radio_value(&mut self.relative, true, "Move by"); ui.radio_value(&mut self.relative, false, "Move to"); });
                    grid(ui, "mv", |ui| { row(ui, "X", |ui| length(ui, &mut self.entry[0], u, -1e4..=1e4)); row(ui, "Y", |ui| length(ui, &mut self.entry[1], u, -1e4..=1e4)); });
                    if !self.relative { ui.weak("Position of the lower left corner."); }
                });
                let (go, c) = pair(ui, "Apply", "Close"); close = c;
                if go { if let Some(b) = self.bounds() { let v = Vec2::new(self.entry[0], self.entry[1]); let o = self.doc.job.origin_xy(); self.nudge_to(if self.relative { v } else { o + v - b.origin() }) } }
            }
            Dialog::Size => {
                theme::title(ui, Icon::Size, "Set Size"); picked(ui);
                if let Some(b) = self.bounds() { card(ui, "", |ui| {
                    let (mut w, mut h) = (b.width(), b.height());
                    let (cw, ch) = grid(ui, "size", |ui| (row(ui, "Width (X)", |ui| length(ui, &mut w, u, 0.05..=1e5)), row(ui, "Height (Y)", |ui| length(ui, &mut h, u, 0.05..=1e5))));
                    ui.checkbox(&mut self.linked, "Link X and Y");
                    let f = |a: f64, b: f64| if b > 1e-6 { a / b } else { 1.0 };
                    let (kx, ky) = (f(w, b.width()), f(h, b.height()));
                    let k = if self.linked { if cw { (kx, kx) } else { (ky, ky) } } else { (kx, ky) };
                    if cw || ch { let a = b.origin().to_vec2(); self.transform(Affine::translate(a) * Affine::scale_non_uniform(k.0, k.1) * Affine::translate(-a)) }
                }); }
                close = ui.button("Close").clicked();
            }
            Dialog::Rotate => {
                theme::title(ui, Icon::Rotate, "Rotate Objects"); picked(ui);
                card(ui, "", |ui| grid(ui, "rot", |ui| row(ui, "Angle", |ui| ui.add(DragValue::new(&mut self.angle).range(-360.0..=360.0).suffix("\u{b0}")))));
                ui.weak("Positive angles turn anticlockwise.");
                let (go, c) = pair(ui, "Apply", "Close"); close = c;
                if go { self.about_centre(Affine::rotate(self.angle.to_radians())) }
            }
            Dialog::Mirror => {
                theme::title(ui, Icon::Mirror, "Mirror Objects"); picked(ui);
                card(ui, "", |ui| {
                    if ui.button("Flip left to right").clicked() { self.about_centre(Affine::scale_non_uniform(-1.0, 1.0)) }
                    if ui.button("Flip top to bottom").clicked() { self.about_centre(Affine::scale_non_uniform(1.0, -1.0)) }
                });
                card(ui, "Create a Mirrored Copy", |ui| ui.horizontal(|ui| for (t, x, y) in [("Left", -1.0, 0.0), ("Right", 1.0, 0.0), ("Above", 0.0, 1.0), ("Below", 0.0, -1.0)] { if ui.button(t).clicked() { if let Some(b) = self.bounds() {
                    self.insert(self.picked(), Vec2::ZERO);
                    let c = b.center().to_vec2();
                    self.transform(Affine::translate((x * b.width(), y * b.height())) * Affine::translate(c) * Affine::scale_non_uniform(if x != 0.0 { -1.0 } else { 1.0 }, if y != 0.0 { -1.0 } else { 1.0 }) * Affine::translate(-c));
                } } }));
                close = ui.button("Close").clicked();
            }
            Dialog::Align => {
                theme::title(ui, Icon::Align, "Align Objects"); picked(ui);
                card(ui, "Material", |ui| if ui.button("Centre in material (F9)").clicked() { self.centre_in_stock() });
                card(ui, if n == 1 { "To the Material" } else { "To Each Other" }, |ui| {
                    ui.horizontal(|ui| for (n, k) in [("Left", 0.0), ("Centre", 0.5), ("Right", 1.0)] { if ui.button(n).clicked() { self.align(Some(k), None) } });
                    ui.horizontal(|ui| for (n, k) in [("Top", 1.0), ("Middle", 0.5), ("Bottom", 0.0)] { if ui.button(n).clicked() { self.align(None, Some(k)) } });
                });
                close = ui.button("Close").clicked();
            }
            Dialog::Offset => {
                theme::title(ui, Icon::Offset, "Offset Vectors"); picked(ui);
                card(ui, "", |ui| {
                    let mut out = self.offset >= 0.0; let mut d = self.offset.abs();
                    ui.horizontal(|ui| { ui.radio_value(&mut out, true, "Outwards"); ui.radio_value(&mut out, false, "Inwards"); });
                    grid(ui, "off", |ui| row(ui, "Distance", |ui| length(ui, &mut d, u, 0.01..=1000.0)));
                    self.offset = if out { d } else { -d };
                });
                let (go, c) = pair(ui, "Offset", "Close"); close = c;
                if go { self.offset_selection() }
            }
            Dialog::Fillet => {
                theme::title(ui, Icon::Fillet, "Round Corners"); picked(ui);
                card(ui, "", |ui| grid(ui, "fil", |ui| row(ui, "Radius", |ui| length(ui, &mut self.fillet, u, 0.05..=1000.0))));
                let (go, c) = pair(ui, "Apply", "Close"); close = c;
                if go { self.round_corners() }
            }
            Dialog::Array => {
                theme::title(ui, Icon::Array, "Array Copy"); picked(ui);
                card(ui, "", |ui| { let a = &mut self.array; grid(ui, "arr", |ui| { row(ui, "Columns (X)", |ui| ui.add(DragValue::new(&mut a.0).range(1..=100))); row(ui, "Rows (Y)", |ui| ui.add(DragValue::new(&mut a.1).range(1..=100))); row(ui, "Column step", |ui| length(ui, &mut a.2, u, -5000.0..=5000.0)); row(ui, "Row step", |ui| length(ui, &mut a.3, u, -5000.0..=5000.0)); }) });
                let (go, c) = pair(ui, "Copy", "Close"); close = c;
                if go { self.make_array() }
            }
            Dialog::Ring => {
                theme::title(ui, Icon::Ring, "Circular Copy"); picked(ui);
                let org = self.doc.job.origin_xy();
                card(ui, "", |ui| grid(ui, "ring", |ui| {
                    row(ui, "Number of copies", |ui| ui.add(DragValue::new(&mut self.ring.0).range(2..=360)));
                    row(ui, "Total angle", |ui| ui.add(DragValue::new(&mut self.ring.1).range(-360.0..=360.0).suffix("\u{b0}")));
                    let (mut x, mut y) = (self.entry[0] - org.x, self.entry[1] - org.y);
                    if row(ui, "Centre X", |ui| length(ui, &mut x, u, -1e4..=1e4)) { self.entry[0] = x + org.x }
                    if row(ui, "Centre Y", |ui| length(ui, &mut y, u, -1e4..=1e4)) { self.entry[1] = y + org.y }
                }));
                ui.weak("The number includes the original.");
                let (go, c) = pair(ui, "Copy", "Close"); close = c;
                if go { self.make_ring() }
            }
            Dialog::Nest => {
                theme::title(ui, Icon::Nest, "Nest Parts");
                ui.weak(if n == 0 { "Arranges every visible vector by its true shape.".into() } else { format!("Arranges the {n} selected vectors by their true shape.") });
                let f = &mut self.nest;
                card(ui, "", |ui| grid(ui, "nest", |ui| {
                    ui.label("Part spacing").on_hover_text("Allow at least the cutter diameter, plus a little"); length(ui, &mut f.gap, u, 0.0..=500.0); ui.end_row();
                    row(ui, "Border gap", |ui| length(ui, &mut f.margin, u, 0.0..=500.0));
                    row(ui, "Copies of each", |ui| ui.add(DragValue::new(&mut f.copies).range(1..=200)));
                    row(ui, "Rotate parts", |ui| egui::ComboBox::from_id_salt("turns").selected_text(TURNS.iter().find(|t| t.1 == f.turns).map_or("", |t| t.0)).show_ui(ui, |ui| for (n, t) in TURNS { ui.selectable_value(&mut f.turns, t, n); }));
                }));
                ui.weak("Anything drawn inside a part moves with it. Copies are added to the toolpaths that cut the original.");
                let (go, c) = pair(ui, "Nest", "Close"); close = c;
                if go { self.start_nesting() }
            }
            Dialog::Inlay => {
                theme::title(ui, Icon::Inlay, "Make Inlay"); picked(ui);
                let (f, tools) = (&mut self.inlay, &self.doc.tools);
                let pick = |ui: &mut Ui, id: &str, v: &mut usize, ok: fn(&Cutter) -> bool| { egui::ComboBox::from_id_salt(id).width(130.0).selected_text(tools.get(*v).filter(|t| ok(&t.cutter)).map_or("Choose", |t| &t.name)).show_ui(ui, |ui| for (i, t) in tools.iter().enumerate().filter(|t| ok(&t.1.cutter)) { ui.selectable_value(v, i, &t.name); }); };
                card(ui, "Type", |ui| { ui.horizontal(|ui| { ui.radio_value(&mut f.v, true, "V-carved"); ui.radio_value(&mut f.v, false, "Straight"); }); ui.weak(if f.v { "Keeps sharp corners. The plug is mirrored, glued in face down, then cut or planed flush." } else { "Corners are rounded so both parts match. The plug is cut right through the material." }); });
                card(ui, "Tools", |ui| grid(ui, "it", |ui| {
                    if f.v { row(ui, "V-bit", |ui| pick(ui, "bit", &mut f.bit, |c| matches!(c, Cutter::VBit { .. }))); row(ui, "Clear flats", |ui| ui.checkbox(&mut f.clear, "")); }
                    if !f.v || f.clear { row(ui, "End mill", |ui| pick(ui, "mill", &mut f.mill, |c| *c == Cutter::EndMill)); }
                }));
                card(ui, "Fit", |ui| {
                    grid(ui, "inlay", |ui| {
                        row(ui, "Pocket depth", |ui| length(ui, &mut f.depth, u, 0.1..=100.0));
                        if f.v { ui.label("Glue space").on_hover_text("Gap left under the plug"); length(ui, &mut f.glue, u, 0.3..=20.0); ui.end_row(); ui.label("Board gap").on_hover_text("Room to saw the plug's backing board off"); length(ui, &mut f.saw, u, 0.1..=20.0); ui.end_row(); }
                        else { ui.label("Fit gap").on_hover_text("Clearance on every side"); length(ui, &mut f.gap, u, 0.0..=5.0); ui.end_row(); }
                    });
                    ui.label("Put the plug"); ui.radio_value(&mut f.separate, false, "Beside the design"); ui.radio_value(&mut f.separate, true, "In its own project");
                });
                let (go, c) = pair(ui, "Create", "Close"); close = c;
                if go { self.make_inlay() }
            }
            _ => {}
        }
        if self.status.1 { ui.colored_label(theme::RED, &self.status.0); }
        if close { self.dialog = Dialog::None }
    }

    pub fn dialogs(&mut self, ctx: &egui::Context) {
        if !self.dialog.modal() { return }
        let close;
        let modal = |w: f32, f: &mut dyn FnMut(&mut Ui)| egui::Modal::new(egui::Id::unique("dialog")).show(ctx, |ui| { ui.set_width(w); f(ui) }).should_close();
        match self.dialog {
            Dialog::Tools => {
                let Some(mut d) = self.draft_tools.take() else { self.dialog = Dialog::None; return };
                let mut done = None;
                close = modal(720.0, &mut |ui| self.tool_window(ui, &mut d, &mut done));
                match done {
                    Some(true) => { self.draft_tools = Some(d); self.apply_tools(); self.dialog = Dialog::None }
                    Some(false) => self.dialog = Dialog::None,
                    None if close => self.dialog = Dialog::None,
                    None => self.draft_tools = Some(d),
                }
                return
            }
            Dialog::Shortcuts => close = modal(380.0, &mut |ui| {
                ui.heading("Keyboard Shortcuts");
                egui::Grid::new("keys").striped(true).num_columns(2).min_col_width(170.0).show(ui, |ui| {
                    for (_, n, k) in Tool::ALL { row(ui, n, |ui| ui.label(theme::bold(k.name()))); }
                    for (n, k) in [("2D view", "F2"), ("3D view", "F3"), ("Snap to grid", "F4"), ("Design panel", "F11"), ("Toolpaths panel", "F12"), ("Centre in material", "F9"), ("Join vectors", "J"), ("Zoom to the material", "F"), ("Tile side by side / stacked", "Page Up / Page Down"), ("Move by 1 mm", "Arrow keys"), ("Pan", "Middle or right drag, Space + drag")] { row(ui, n, |ui| ui.label(theme::bold(k))); }
                });
                if ui.button("Close").clicked() { ui.close() }
            }),
            Dialog::Donate(why) => {
                let was = self.ask_donation;
                let ask = &mut self.ask_donation;
                close = modal(400.0, &mut |ui| {
                    ui.heading("Support Kerfwright");
                    ui.label(why);
                    ui.label("If it saves you time or money, please give what you think it is worth. Donations pay for new features and fixes.");
                    ui.add_space(8.0);
                    if ui.add(Button::new(egui::RichText::new("Donate with PayPal").strong().size(15.0).color(Color32::WHITE)).fill(theme::ACCENT).min_size(vec2(ui.available_width(), 38.0))).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(crate::app::DONATE)); ui.close() }
                    ui.weak(crate::app::DONATE);
                    ui.add_space(4.0);
                    let mut never = !*ask;
                    ui.horizontal(|ui| { if ui.checkbox(&mut never, "Don't ask again").changed() { *ask = !never } ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if ui.button("Not now").clicked() { ui.close() }); });
                });
                if was != self.ask_donation { self.save_settings() }
            }
            Dialog::Options => {
                let was = self.ask_donation;
                let ask = &mut self.ask_donation;
                close = modal(360.0, &mut |ui| {
                    ui.heading("Options");
                    ui.checkbox(ask, "Ask for donations");
                    ui.weak("Asks after you save G-code and after the first finished preview of a session.");
                    if ui.button("Close").clicked() { ui.close() }
                });
                if was != self.ask_donation { self.donate = None; self.save_settings() }
            }
            Dialog::About => close = modal(420.0, &mut |ui| { ui.heading(format!("Kerfwright {}", env!("CARGO_PKG_VERSION"))); ui.label("Drawing, 3D modelling and toolpath software for CNC routers."); ui.label("An independent project with its own code, design and artwork."); ui.label("Bundled library artwork is CC0: use it for anything."); if ui.button("Close").clicked() { ui.close() } }),
            Dialog::Unsaved(a) => { let mut pick = 0; close = modal(360.0, &mut |ui| { ui.heading("Save your changes?"); ui.label("This project has changes that are not saved."); ui.horizontal(|ui| { if ui.button("Save").clicked() { pick = 1 } if ui.button("Don't save").clicked() { pick = 2 } if ui.button("Cancel").clicked() { ui.close() } }); });
                if pick == 2 || pick == 1 && self.save(false) { self.proceed(a); return } }
            _ => return,
        }
        if close { self.dialog = Dialog::None }
    }
    fn tool_window(&mut self, ui: &mut Ui, d: &mut crate::app::ToolDraft, done: &mut Option<bool>) {
        let u = self.doc.job.units;
        let k = u.scale();
        ui.heading("Tool Database");
        ui.weak("Check feeds and speeds for your machine, cutter and material before cutting.");
        ui.separator();
        ui.horizontal_top(|ui| {
            egui::Frame::new().fill(Color32::WHITE).stroke(egui::Stroke::new(1.0, theme::LINE)).inner_margin(6).show(ui, |ui| {
                ui.set_width(230.0);
                ui.vertical(|ui| ScrollArea::vertical().id_salt("tree").max_height(400.0).min_scrolled_height(400.0).auto_shrink([false, false]).show(ui, |ui| {
                    for g in ["End Mills", "Ball Nose", "V-Bits", "Drills"] {
                        egui::CollapsingHeader::new(g).default_open(true).show(ui, |ui| for i in 0..d.tools.len() { if cutter_name(&d.tools[i].1.cutter) == g && ui.selectable_label(d.at == i, d.tools[i].1.name.clone()).clicked() { d.at = i } });
                    }
                }));
            });
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                d.at = d.at.min(d.tools.len() - 1);
                let t = &mut d.tools[d.at].1;
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(330.0);
                        let kind = |c: &Cutter| match c { Cutter::EndMill => "End Mill", Cutter::BallNose => "Ball Nose", Cutter::VBit { .. } => "V-Bit", Cutter::Drill => "Drill" };
                        grid(ui, "t1", |ui| {
                            row(ui, "Name", |ui| ui.add(egui::TextEdit::singleline(&mut t.name).desired_width(200.0)));
                            row(ui, "Tool type", |ui| { let old = t.cutter; let mut n = kind(&old); egui::ComboBox::from_id_salt("cut").selected_text(n).show_ui(ui, |ui| for c in [Cutter::EndMill, Cutter::BallNose, Cutter::VBit { angle: 60.0 }, Cutter::Drill] { if ui.selectable_value(&mut n, kind(&c), kind(&c)).changed() { t.cutter = c } }) });
                        });
                        ui.add_space(4.0); ui.label(theme::bold("Geometry"));
                        grid(ui, "t2", |ui| { row(ui, "Diameter", |ui| length(ui, &mut t.diameter, u, 0.05..=200.0)); if let Cutter::VBit { angle } = &mut t.cutter { row(ui, "Included angle", |ui| ui.add(DragValue::new(angle).range(10.0..=170.0).suffix("\u{b0}"))); } });
                        ui.add_space(4.0); ui.label(theme::bold("Cutting Parameters"));
                        grid(ui, "t3", |ui| {
                            row(ui, "Pass depth", |ui| length(ui, &mut t.pass_depth, u, 0.05..=200.0));
                            row(ui, "Stepover", |ui| ui.horizontal(|ui| { let mut s = t.stepover * t.diameter; let top = t.diameter; if length(ui, &mut s, u, top * 0.01..=top) { t.stepover = s / top } let mut p = t.stepover * 100.0; if ui.add(DragValue::new(&mut p).range(1.0..=100.0).max_decimals(1).suffix(" %")).changed() { t.stepover = p / 100.0 } }));
                        });
                        ui.add_space(4.0); ui.label(theme::bold("Feeds and Speeds"));
                        grid(ui, "t4", |ui| {
                            row(ui, "Spindle speed", |ui| ui.add(DragValue::new(&mut t.rpm).range(0.0..=60000.0).speed(50.0).max_decimals(0).suffix(" rpm")));
                            for (n, v) in [("Feed rate", &mut t.feed), ("Plunge rate", &mut t.plunge)] { let mut x = *v / k; if row(ui, n, |ui| ui.add(DragValue::new(&mut x).range(1.0 / k..=30000.0 / k).max_decimals(1).suffix(format!(" {}/min", u.label())))).changed() { *v = x * k } }
                            row(ui, "Tool number", |ui| ui.add(DragValue::new(&mut t.number).range(1..=999)));
                        });
                    });
                    let (r, _) = ui.allocate_exact_size(vec2(90.0, 210.0), Sense::hover());
                    draw_tool(ui.painter(), r, t);
                });
            });
        });
        ui.separator();
        let used = d.tools[d.at].0.is_some_and(|i| self.doc.toolpaths.iter().any(|t| t.tool == i));
        ui.horizontal(|ui| {
            let next = d.tools.iter().map(|t| t.1.number).max().unwrap_or(0) + 1;
            if theme::button(ui, Icon::Plus, "Add a tool", false, true, 26.0).clicked() { d.tools.push((None, Bit { name: format!("New tool {next}"), number: next, ..Bit::clone(&d.tools[d.at].1) })); d.at = d.tools.len() - 1 }
            if theme::button(ui, Icon::Copy, "Copy this tool", false, true, 26.0).clicked() { let mut t = d.tools[d.at].1.clone(); t.name += " copy"; t.number = next; d.tools.push((None, t)); d.at = d.tools.len() - 1 }
            if theme::button(ui, Icon::Delete, if used { "A toolpath uses this tool" } else { "Delete this tool" }, false, !used && d.tools.len() > 1, 26.0).clicked() { d.tools.remove(d.at); d.at = d.at.saturating_sub(1) }
            if ui.button("Use for New Projects").on_hover_text("Saves this list as the starting tools").clicked() {
                let v: Vec<Bit> = d.tools.iter().map(|t| t.1.clone()).collect();
                let r = crate::app::config_dir().ok_or("No settings folder is available.".to_string()).and_then(|p| std::fs::create_dir_all(&p).and_then(|_| std::fs::write(p.join("tools.json"), kerf_json(&v))).map_err(|e| e.to_string()));
                self.status = match r { Ok(()) => ("Saved as the default tools.".into(), false), Err(e) => (e, true) };
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(Button::new("Cancel").min_size(vec2(80.0, 24.0))).clicked() { *done = Some(false) }
                if ui.add(Button::new(if d.pick { "Select" } else { "OK" }).min_size(vec2(80.0, 24.0))).clicked() { *done = Some(true) }
            });
        });
    }
}
/// Side view of a cutter, from its real profile.
fn draw_tool(p: &egui::Painter, r: egui::Rect, t: &Bit) {
    let rad = t.radius();
    let k = (r.width() as f64 * 0.32 / rad) as f32;
    let tip = r.max.y - 20.0;
    let side = |s: f32| (0..=24).map(move |i| { let q = rad * i as f64 / 24.0; egui::pos2(r.center().x + s * q as f32 * k, tip - t.height(q).min(rad * 6.0) as f32 * k) });
    let top = r.min.y + 60.0;
    let mut v: Vec<egui::Pos2> = side(-1.0).collect::<Vec<_>>().into_iter().rev().chain(side(1.0)).collect();
    let (a, b) = (v[0], v[v.len() - 1]);
    v.push(egui::pos2(b.x, top)); v.push(egui::pos2(a.x, top));
    let line = egui::Stroke::new(1.5, theme::DIM);
    p.rect(egui::Rect::from_min_max(egui::pos2(r.center().x - 13.0, r.min.y), egui::pos2(r.center().x + 13.0, top)), 0, Color32::from_rgb(214, 219, 224), line, egui::StrokeKind::Middle);
    p.add(egui::Shape::closed_line(v, line));
    for i in 0..4 { let y = top + (a.y.min(b.y) - top) * (i as f32 + 0.5) / 4.0; p.line_segment([egui::pos2(a.x, y + 6.0), egui::pos2(b.x, y - 6.0)], line); }
    let y = r.max.y - 8.0;
    p.line_segment([egui::pos2(a.x, y), egui::pos2(b.x, y)], egui::Stroke::new(1.0, theme::RED));
    for x in [a.x, b.x] { p.line_segment([egui::pos2(x, y - 4.0), egui::pos2(x, y + 4.0)], egui::Stroke::new(1.0, theme::RED)); }
}
