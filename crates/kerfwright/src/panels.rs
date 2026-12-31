//! The window: menus, the design panel, the views and the toolpath panel.
use crate::{menus::{PathAct, Which}, app::{After, App, Dialog, Left, Page, Views}, theme::{self, Icon, Tool}};
use eframe::egui::{self, Align, Button, Color32, DragValue, Layout, Panel, RichText, ScrollArea, Ui, vec2};
use kerf_core::{cam::{Fill, Lead, Operation, Order, Ramp, Side, Toolpath}, doc::*, geom, kurbo::Vec2, plugin::ItemKind, post, relief::*, tools::{Cutter, Tool as Bit}};
use std::ops::RangeInclusive;

pub struct Form { pub editing: Option<usize>, pub name: String, pub op: Operation, pub tool: usize, /// Which of ramps, leads and order is showing.
    pub tab: u8 }
impl Default for Form { fn default() -> Self { Form { editing: None, name: String::new(), op: starter(0, 18.0), tool: 0, tab: 0 } } }
pub const OPS: [(&str, &str, usize, Icon); 7] = [("Profile", "Profile toolpath: cut outside, inside or on vectors", 0, Icon::Profile), ("Pocket", "Pocket toolpath: clear the area inside vectors", 0, Icon::Pocket), ("Drill", "Drilling toolpath: drill the centre of each vector", 7, Icon::Drill), ("Engrave", "Quick engrave: follow vectors at a fixed depth", 1, Icon::Engrave),
    ("V-Carve", "V-Carve toolpath: carve lettering and artwork", 5, Icon::VCarve), ("3D Rough", "3D roughing toolpath: remove bulk material above the model", 0, Icon::Rough), ("3D Finish", "3D finishing toolpath: smooth final pass over the model", 3, Icon::Finish)];
fn starter(i: usize, thick: f64) -> Operation {
    let d = (thick / 3.0).min(5.0);
    match i {
        0 => Operation::Profile { side: Side::Outside, start: 0.0, depth: thick, climb: true, allowance: 0.0, ramp: 0.0, tabs: 0, tab_len: 8.0, tab_height: 3.0f64.min(thick / 3.0), finish: Default::default() },
        1 => Operation::Pocket { start: 0.0, depth: d, fill: Fill::Offset, angle: 0.0, climb: true, allowance: 0.0, skip_tight: false },
        2 => Operation::Drill { start: 0.0, depth: thick, peck: 5.0 }, 3 => Operation::Engrave { start: 0.0, depth: 0.5 },
        4 => Operation::VCarve { start: 0.0, flat_depth: None, from_surface: false, cleared_by: None }, 5 => Operation::ReliefRough { allowance: 0.5 }, _ => Operation::ReliefFinish { along_y: false },
    }
}
/// A length field shown in the project's units and stored in millimetres.
pub fn length(ui: &mut Ui, v: &mut f64, u: Units, r: RangeInclusive<f64>) -> bool {
    let k = u.scale();
    let mut x = *v / k;
    ui.horizontal(|ui| {
    ui.spacing_mut().item_spacing.x = 5.0;
    let c = ui.add_sized([62.0, 19.0], DragValue::new(&mut x).range(r.start() / k..=r.end() / k).speed(if k > 1.0 { 0.01 } else { 0.1 }).max_decimals(if k > 1.0 { 4 } else { 3 })).changed();
    ui.label(u.label());
    if c { *v = x * k }
    c
    }).inner
}
pub fn time(s: f64) -> String { let m = (s / 60.0).round() as i64; if s < 60.0 { format!("{s:.0} s") } else if m < 60 { format!("{m} min") } else { format!("{} h {:02} min", m / 60, m % 60) } }
pub fn row<R>(ui: &mut Ui, l: &str, f: impl FnOnce(&mut Ui) -> R) -> R { ui.label(l); let r = f(ui); ui.end_row(); r }
pub fn grid<R>(ui: &mut Ui, id: &str, f: impl FnOnce(&mut Ui) -> R) -> R { egui::Grid::new(id).num_columns(2).min_col_width(96.0).spacing([8.0, 4.0]).show(ui, f).inner }
/// A titled block of settings.
pub fn card<R>(ui: &mut Ui, title: &str, f: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new().fill(theme::BOARD).corner_radius(2).inner_margin(8).outer_margin(egui::Margin { left: 0, right: 0, top: 0, bottom: 4 }).show(ui, |ui| { ui.set_width(ui.available_width()); if !title.is_empty() { ui.label(theme::bold(title)); } f(ui) }).inner
}
/// Two buttons, left and right. Returns which were pressed.
pub fn pair(ui: &mut Ui, a: &str, b: &str) -> (bool, bool) {
    ui.horizontal(|ui| { let x = ui.add(Button::new(a).min_size(vec2(84.0, 24.0))).clicked(); let y = ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.add(Button::new(b).min_size(vec2(84.0, 24.0))).clicked()).inner; (x, y) }).inner
}
fn r4(v: f64) -> f64 { (v * 1e4).round() / 1e4 }

impl App {
    pub fn layout(&mut self, ui: &mut Ui) {
        ui.painter().rect_filled(ui.max_rect(), 0, theme::LINE);
        Panel::top("menu").show(ui, |ui| self.menus(ui));
        Panel::bottom("status").show(ui, |ui| ui.horizontal(|ui| {
            if self.busy() { ui.spinner(); ui.label("Calculating"); }
            ui.colored_label(if self.status.1 { theme::RED } else { theme::TEXT }, &self.status.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let k = self.doc.job.units.scale();
                ui.label(self.doc.layers[self.layer].name.clone());
                let b = self.bounds().map_or((0.0, 0.0), |b| (b.width() / k, b.height() / k));
                ui.label(format!("W({:.3}) H({:.3})", b.0, b.1));
                if let Some(q) = self.cursor { let o = self.doc.job.origin_xy(); ui.label(format!("X({:.3}) Y({:.3})", (q.x - o.x) / k, (q.y - o.y) / k)); }
                if self.sel.len() > 1 { ui.label(format!("{} selected", self.sel.len())); }
            });
        }));
        let strip = egui::Frame::new().fill(Color32::from_gray(236)).inner_margin(egui::Margin { left: 1, right: 1, top: 4, bottom: 4 });
        Panel::left("left_tabs").exact_size(22.0).resizable(false).frame(strip).show(ui, |ui| {
            for (t, n) in [(Left::Drawing, "Design"), (Left::Layers, "Layers"), (Left::Components, "Components"), (Left::Clipart, "Clipart")] {
                let on = self.left_open && self.left == t;
                if theme::side_tab(ui, n, on) { self.left_open = !on; self.left = t }
            }
        });
        if !self.right_open { Panel::right("right_tabs").exact_size(22.0).resizable(false).frame(strip).show(ui, |ui| if theme::side_tab(ui, "Toolpaths", false) { self.right_open = true }); }
        let dock = egui::Frame::new().fill(theme::PANEL).inner_margin(egui::Margin { left: 6, right: 6, top: 0, bottom: 4 });
        if self.left_open { Panel::left("left").default_size(258.0).size_range(232.0..=420.0).frame(dock).show(ui, |ui| self.left_dock(ui)); }
        if self.right_open { Panel::right("right").default_size(278.0).size_range(260.0..=440.0).frame(dock).show(ui, |ui| self.right_dock(ui)); }
        Panel::top("views").show(ui, |ui| self.view_bar(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            let r = ui.available_rect_before_wrap();
            let cut = |a: egui::Rect, b: egui::Rect| Some((a, b));
            let split = match self.views { Views::Side => { let x = r.center().x; cut(egui::Rect::from_min_max(r.min, egui::pos2(x - 2.0, r.max.y)), egui::Rect::from_min_max(egui::pos2(x + 2.0, r.min.y), r.max)) } Views::Stack => { let y = r.center().y; cut(egui::Rect::from_min_max(r.min, egui::pos2(r.max.x, y - 2.0)), egui::Rect::from_min_max(egui::pos2(r.min.x, y + 2.0), r.max)) } _ => None };
            match split {
                Some((a, b)) => {
                    ui.scope_builder(egui::UiBuilder::new().id_salt("2d").max_rect(a), |ui| self.canvas(ui));
                    ui.scope_builder(egui::UiBuilder::new().id_salt("3d").max_rect(b), |ui| self.preview(ui));
                }
                None if self.views == Views::Solid => self.preview(ui),
                None => self.canvas(ui),
            }
        });
        self.dialogs(&ui.ctx().clone());
    }
    fn view_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (v, n, k) in [(Views::Flat, "2D View", "F2"), (Views::Solid, "3D View", "F3")] {
                let on = self.views == v;
                let b = Button::new(theme::bold(n).color(if on { Color32::WHITE } else { theme::TEXT })).fill(if on { theme::TAB } else { Color32::from_gray(222) }).stroke(egui::Stroke::NONE).min_size(vec2(66.0, 22.0));
                if ui.add(b).on_hover_text(k).clicked() { self.views = v; if v == Views::Solid { self.draft.clear() } }
            }
            ui.add_space(8.0);
            if theme::button(ui, Icon::TileStack, "Tile views one above the other (Page Down)", self.views == Views::Stack, true, 24.0).clicked() { self.views = Views::Stack }
            if theme::button(ui, Icon::TileSide, "Tile views side by side (Page Up)", self.views == Views::Side, true, 24.0).clicked() { self.views = Views::Side }
            ui.add_space(18.0);
            let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
            theme::paint(ui.painter(), Icon::Layer, r, true);
            let now = self.layer;
            egui::ComboBox::from_id_salt("layer").selected_text(&self.doc.layers[now].name).show_ui(ui, |ui| for i in 0..self.doc.layers.len() { ui.selectable_value(&mut self.layer, i, &self.doc.layers[i].name); }).response.on_hover_text("New vectors go on this layer");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let j = &self.doc.job; let k = j.units.scale();
                if ui.button(format!("{} x {} x {} {}", r4(j.width / k), r4(j.height / k), r4(j.thickness / k), j.units.label())).on_hover_text("Job size and position").clicked() { self.open(Dialog::Job) }
            });
        });
    }
    fn menus(&mut self, ui: &mut Ui) {
        egui::MenuBar::new().ui(ui, |ui| {
            let item = |ui: &mut Ui, t: &str, k: &str| { crate::menus::item(ui, true, t, k) };
            let cmd = if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" };
            ui.menu_button("File", |ui| {
                if item(ui, "New", &format!("{cmd}N")) { self.guard(After::New) }
                if item(ui, "Open...", &format!("{cmd}O")) { self.guard(After::Open) }
                if item(ui, "Save", &format!("{cmd}S")) { self.save(false); }
                if item(ui, "Save As...", &format!("{cmd}Shift+S")) { self.save(true); }
                ui.separator();
                ui.menu_button("Import", |ui| { if item(ui, "Vectors, picture or 3D model...", &format!("{cmd}I")) { self.import() } });
                ui.menu_button("Export", |ui| { if item(ui, "Vectors (SVG, DXF)...", "") { self.export_vectors() } if item(ui, "Model as STL...", "") { self.export_relief() } });
                ui.separator();
                if item(ui, "Exit", "") { self.guard(After::Quit) }
            });
            ui.menu_button("Edit", |ui| {
                if item(ui, "Undo", &format!("{cmd}Z")) { self.undo_step(true) }
                if item(ui, "Redo", &format!("{cmd}Y")) { self.undo_step(false) }
                ui.separator();
                if item(ui, "Duplicate", &format!("{cmd}D")) { self.insert(self.picked(), Vec2::new(5.0, 5.0)) }
                if item(ui, "Delete", "Del") { self.delete() }
                ui.separator();
                ui.menu_button("Selection", |ui| { if item(ui, "Select All Vectors", &format!("{cmd}A")) { self.select_all() } if item(ui, "Select Open Vectors", "") { self.check_vectors() } if item(ui, "Unselect All", "Esc") { self.sel.clear() } });
                ui.menu_button("Align Selected Objects", |ui| {
                    if item(ui, "Centre in Material", "F9") { self.centre_in_stock() }
                    for (n, x, y) in [("Left", Some(0.0), None), ("Centre Horizontally", Some(0.5), None), ("Right", Some(1.0), None), ("Top", None, Some(1.0)), ("Centre Vertically", None, Some(0.5)), ("Bottom", None, Some(0.0))] { if item(ui, n, "") { self.align(x, y) } }
                });
                if item(ui, "Join Vectors", "J") { self.join_selection() }
                if item(ui, "Nest Selected Objects", "") { self.open(Dialog::Nest) }
                ui.separator();
                if item(ui, "Job Size and Position", "") { self.open(Dialog::Job) }
                if ui.checkbox(&mut self.snap, "Snap to Grid   F4").clicked() { ui.close() }
                if item(ui, "Options...", "") { self.open(Dialog::Options) }
            });
            ui.menu_button("Model", |ui| {
                ui.menu_button("Create Component", |ui| for (n, p) in [("Domed", Profile::Dome), ("Angled", Profile::Bevel), ("Flat", Profile::Flat)] { if item(ui, n, "") { self.raise(p) } });
                if item(ui, "Import Component / 3D Model...", "") { self.import() }
                if item(ui, "Export as STL...", "") { self.export_relief() }
                ui.separator();
                if item(ui, "Show Components", "") { self.left_open = true; self.left = Left::Components }
            });
            ui.menu_button("Machine", |ui| {
                ui.menu_button("Post-Processor", |ui| for (i, p) in post::POSTS.iter().enumerate() { if ui.radio(self.post == i, p.name).clicked() { self.post = i; ui.close() } });
            });
            ui.menu_button("Toolpaths", |ui| {
                if item(ui, "Show Toolpaths Tab", "") { self.right_open = true; self.page = Page::List }
                ui.menu_button("Create", |ui| for (i, o) in OPS.iter().enumerate() { if item(ui, o.0, "") { self.new_toolpath(i) } });
                if item(ui, "Recalculate All Toolpaths", "") { self.recalculate_all() }
                if ui.checkbox(&mut self.show_paths, "Draw Toolpaths in 2D View").clicked() { ui.close() }
                ui.separator();
                if item(ui, "Preview Toolpaths", "") { self.open_page(Page::Preview) }
                if item(ui, "Save Toolpaths...", "") { self.open_page(Page::Save) }
                ui.separator();
                ui.menu_button("Templates", |ui| {
                    if item(ui, "Load Template...", "") { self.load_template() }
                    if item(ui, "Save Ticked Toolpaths as Template...", "") { self.save_template() }
                });
                if item(ui, "Create Job Sheet...", "") { self.job_sheet() }
                ui.separator();
                if item(ui, "Tool Database...", "") { self.open(Dialog::Tools) }
            });
            ui.menu_button("View", |ui| {
                if item(ui, "2D View", "F2") { self.views = Views::Flat }
                if item(ui, "3D View", "F3") { self.views = Views::Solid }
                if item(ui, "Tile Views Horizontal", "Page Down") { self.views = Views::Stack }
                if item(ui, "Tile Views Vertical", "Page Up") { self.views = Views::Side }
                ui.separator();
                if item(ui, "Design Panel", "F11") { self.toggle_dock(false) }
                if item(ui, "Toolpaths Panel", "F12") { self.toggle_dock(true) }
                ui.separator();
                if item(ui, "Zoom to Drawing", "F") { self.fit = true }
                if item(ui, "Zoom to Selection", "") { self.zoom_selection() }
                if ui.checkbox(&mut self.show_grid, "Show Grid").clicked() { ui.close() }
            });
            ui.menu_button("Gadgets", |ui| {
                if item(ui, "Install Plugin...", "") { self.install_plugin() }
                if item(ui, "Reload Plugins", "") { self.reload_plugins() }
                ui.separator();
                let v: Vec<_> = self.shelf.lib.items.iter().filter(|i| i.kind == ItemKind::Gadget).cloned().collect();
                for g in v { if item(ui, &g.name, "") { self.open(Dialog::Gadgets); self.shelf.pick = Some(g) } }
                ui.separator();
                ui.menu_button("Installed Plugins", |ui| {
                    for p in &self.shelf.lib.plugins { ui.label(format!("{} - {} items{}", p.name, p.items, if p.bundled { "" } else { " (added)" })).on_hover_text(format!("{}  {}", p.author, p.license)); }
                    if let Some(d) = crate::library::plugin_dir() { ui.separator(); ui.add(egui::Label::new(RichText::new(d.display().to_string()).small()).selectable(true)); }
                });
            });
            ui.menu_button("Help", |ui| { if item(ui, "Keyboard Shortcuts", "") { self.open(Dialog::Shortcuts) } ui.separator(); if item(ui, "Donate...", "") { self.open(Dialog::Donate("Kerfwright is free to use and paid for by donations.")) } if item(ui, "About Kerfwright", "") { self.open(Dialog::About) } });
        });
    }

    // Design panel
    fn left_dock(&mut self, ui: &mut Ui) {
        let mut flip = false;
        dock_title(ui, match self.left { Left::Drawing => "Design", Left::Layers => "Layers", Left::Components => "Components", Left::Clipart => "Clipart" }, Icon::DockLeft, "Switch to the toolpath panel", &mut flip);
        if flip { self.left_open = false; self.right_open = true }
        let scroll = |ui: &mut Ui, id: &str, f: &mut dyn FnMut(&mut Ui)| { ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| f(ui)); };
        match self.left {
            Left::Drawing if self.dialog == Dialog::Gadgets => { theme::title(ui, Icon::Tools, "Gadgets"); if ui.button("Close").clicked() { self.dialog = Dialog::None } self.library_panel(ui, &[ItemKind::Gadget]) }
            Left::Drawing => scroll(ui, "design", &mut |ui| if self.dialog != Dialog::None && !self.dialog.modal() { self.form_page(ui) } else if self.tool != Tool::Select { self.tool_page(ui) } else { self.tools_page(ui) }),
            Left::Layers => scroll(ui, "layers", &mut |ui| self.layers(ui)),
            Left::Components => scroll(ui, "components", &mut |ui| self.components(ui)),
            Left::Clipart => self.library_panel(ui, &[ItemKind::Vector, ItemKind::Heightmap]),
        }
    }
    fn tools_page(&mut self, ui: &mut Ui) {
        let (any, many) = (!self.sel.is_empty(), self.sel.len() > 1);
        let mut act: Option<Box<dyn FnOnce(&mut App)>> = None;
        let mut group = |ui: &mut Ui, title: &str, v: Vec<(Icon, &str, bool, Box<dyn FnOnce(&mut App)>)>| {
            ui.add_space(3.0);
            ui.label(theme::bold(title));
            ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(4.0, 3.0); for (i, tip, ok, f) in v { if theme::button(ui, i, tip, false, ok, 31.0).clicked() { act = Some(f) } } });
        };
        fn form(d: Dialog) -> Box<dyn FnOnce(&mut App)> { Box::new(move |a| a.open(d)) }
        let draw = |t: Tool| -> (Icon, &str, bool, Box<dyn FnOnce(&mut App)>) { (t.icon(), t.info().0, true, Box::new(move |a: &mut App| a.pick_tool(t))) };
        group(ui, "File Operations", vec![(Icon::Job, "Job setup", true, form(Dialog::Job)), (Icon::Open, "Open a project", true, Box::new(|a| a.guard(After::Open))), (Icon::Save, "Save the project", true, Box::new(|a| { a.save(false); })),
            (Icon::ImportVector, "Import vectors (SVG, DXF)", true, Box::new(|a| a.import())), (Icon::ImportImage, "Import a picture as a component", true, Box::new(|a| a.import())), (Icon::ImportModel, "Import a 3D model (STL)", true, Box::new(|a| a.import()))]);
        group(ui, "Create Vectors", [Tool::Circle, Tool::Ellipse, Tool::Rect, Tool::Polygon, Tool::Star, Tool::Line, Tool::Arc, Tool::Curve, Tool::Text].map(draw).into());
        group(ui, "Transform Objects", vec![(Icon::Move, "Move selected objects", any, form(Dialog::Move)), (Icon::Size, "Set size of selected objects", any, form(Dialog::Size)), (Icon::Rotate, "Rotate selected objects", any, form(Dialog::Rotate)), (Icon::Mirror, "Mirror selected objects", any, form(Dialog::Mirror)), (Icon::Align, "Align selected objects", any, form(Dialog::Align))]);
        group(ui, "Edit Objects", vec![draw(Tool::Select), draw(Tool::Nodes), draw(Tool::Measure),
            (Icon::Weld, "Weld vectors into one", many, Box::new(|a| a.boolean(geom::Bool::Union))), (Icon::Subtract, "Subtract the upper vectors from the lowest", many, Box::new(|a| a.boolean(geom::Bool::Subtract))), (Icon::Overlap, "Keep only the overlap", many, Box::new(|a| a.boolean(geom::Bool::Intersect))),
            (Icon::Join, "Join open vectors (J)", any, Box::new(|a| a.join_selection())), (Icon::Close, "Close open vectors with a line", any, Box::new(|a| a.close_selection())), (Icon::Fillet, "Round corners", any, form(Dialog::Fillet)), (Icon::Check, "Find open vectors", true, Box::new(|a| a.check_vectors()))]);
        group(ui, "Offset and Layout", vec![(Icon::Offset, "Offset selected vectors", any, form(Dialog::Offset)), (Icon::Array, "Array copy", any, form(Dialog::Array)), (Icon::Ring, "Circular copy", any, form(Dialog::Ring)), (Icon::Nest, "Nest parts on the material", true, form(Dialog::Nest)), (Icon::Inlay, "Make an inlay pocket and plug", any, form(Dialog::Inlay))]);
        group(ui, "Modeling Tools", vec![(Icon::Dome, "Domed component from vectors", any, Box::new(|a| a.raise(Profile::Dome))), (Icon::Bevel, "Angled component from vectors", any, Box::new(|a| a.raise(Profile::Bevel))), (Icon::Flat, "Flat component from vectors", any, Box::new(|a| a.raise(Profile::Flat))),
            (Icon::Relief, "Show components", true, Box::new(|a| a.left = Left::Components)), (Icon::ExportModel, "Export the model as STL", true, Box::new(|a| a.export_relief()))]);
        if let Some(f) = act { f(self) }
        if let [id] = self.sel[..] { if self.doc.shape(id).is_some_and(|s| s.text.is_some()) { ui.add_space(6.0); card(ui, "Selected Text", |ui| self.text_edit(ui, id)); } }
    }
    pub fn raise(&mut self, profile: Profile) {
        if self.sel.is_empty() { return self.fail("Select one or more closed vectors first.") }
        self.doc.relief.parts.push(Component { name: format!("Shape {}", self.doc.relief.parts.len() + 1), source: Source::Vectors { ids: self.sel.clone(), profile, angle: 45.0 }, height: 5.0, base: 0.0, combine: Combine::Highest, visible: true });
        self.left_open = true; self.left = Left::Components;
        self.touch(true);
    }
    fn components(&mut self, ui: &mut Ui) {
        let u = self.doc.job.units;
        let mut c = false;
        card(ui, "Model", |ui| grid(ui, "rel", |ui| {
            let t = self.doc.job.thickness;
            let r = &mut self.doc.relief;
            ui.label("Gap above model").on_hover_text("How far the model's background sits below the material surface"); c |= length(ui, &mut r.plane, u, 0.0..=t); ui.end_row();
            row(ui, "Resolution", |ui| c |= length(ui, &mut r.cell, u, 0.05..=5.0));
            row(ui, "Smoothing", |ui| c |= ui.add(DragValue::new(&mut r.smooth).range(0..=60)).changed());
        }));
        let (mut gone, mut up) = (None, None);
        let count = self.doc.relief.parts.len();
        for i in 0..count { if self.doc.relief.parts.len() != count { break } ui.push_id(i, |ui| card(ui, "", |ui| {
            ui.horizontal(|ui| { c |= ui.checkbox(&mut self.doc.relief.parts[i].visible, "").changed(); if i > 0 && theme::button(ui, Icon::Up, "Move up", false, true, 20.0).clicked() { up = Some(i) } if theme::button(ui, Icon::Delete, "Delete component", false, true, 20.0).clicked() { gone = Some(i) } self.part_name(ui, i) });
            // The menu may just have deleted this component.
            let Some(p) = self.doc.relief.parts.get_mut(i) else { return };
            grid(ui, "part", |ui| {
                row(ui, "Shape height", |ui| c |= length(ui, &mut p.height, u, 0.0..=500.0));
                row(ui, "Base height", |ui| c |= length(ui, &mut p.base, u, -500.0..=500.0));
                row(ui, "Combine mode", |ui| egui::ComboBox::from_id_salt("cb").selected_text(format!("{:?}", p.combine)).show_ui(ui, |ui| for k in [Combine::Add, Combine::Subtract, Combine::Highest, Combine::Lowest] { c |= ui.selectable_value(&mut p.combine, k, format!("{k:?}")).changed() }));
                match &mut p.source {
                    Source::Vectors { profile, angle, .. } => {
                        let name = |p: Profile| match p { Profile::Dome => "Domed", Profile::Bevel => "Angled", Profile::Flat => "Flat" };
                        row(ui, "Shape", |ui| egui::ComboBox::from_id_salt("pf").selected_text(name(*profile)).show_ui(ui, |ui| for k in [Profile::Dome, Profile::Bevel, Profile::Flat] { c |= ui.selectable_value(profile, k, name(k)).changed() }));
                        if *profile == Profile::Bevel { row(ui, "Angle", |ui| c |= ui.add(DragValue::new(angle).range(1.0..=89.0).suffix("\u{b0}")).changed()); }
                    }
                    Source::Image { x, y, w, h, invert, .. } => {
                        row(ui, "X", |ui| c |= length(ui, x, u, -1e4..=1e4)); row(ui, "Y", |ui| c |= length(ui, y, u, -1e4..=1e4));
                        let a = *w / *h;
                        row(ui, "Width (X)", |ui| if length(ui, w, u, 0.5..=1e4) { *h = *w / a; c = true });
                        row(ui, "Height (Y)", |ui| c |= length(ui, h, u, 0.5..=1e4));
                        row(ui, "Invert", |ui| c |= ui.checkbox(invert, "").changed());
                    }
                }
            });
        })); }
        if let Some(i) = gone { self.doc.relief.parts.remove(i); c = true }
        if let Some(i) = up { self.doc.relief.parts.swap(i, i - 1); c = true }
        if c { self.touch(true) }
        if self.doc.relief.parts.is_empty() { ui.weak("No components yet. Create one from vectors with the modeling tools, add a 3D item from the Clipart tab, or import a picture or model.") ; }
    }

    // Toolpath panel
    pub fn open_page(&mut self, p: Page) {
        // The 3D view shows the finished design until the preview starts from plain material.
        if (p == Page::Preview) != (self.page == Page::Preview) { self.view.reset() }
        self.right_open = true; self.page = p;
        if p == Page::Preview && self.views == Views::Flat { self.views = Views::Solid }
    }
    pub fn new_toolpath(&mut self, i: usize) {
        let (n, _, tool, _) = OPS[i];
        let k = self.doc.toolpaths.iter().filter(|t| t.name.starts_with(n)).count() + 1;
        self.form = Form { editing: None, name: format!("{n} {k}"), op: starter(i, self.doc.job.thickness), tool: tool.min(self.doc.tools.len() - 1), tab: 0 };
        self.open_page(Page::Form);
    }
    pub fn edit_toolpath(&mut self, i: usize) {
        let Some(t) = self.doc.toolpaths.get(i) else { return };
        self.chosen = Some(i);
        self.form = Form { editing: Some(i), name: t.name.clone(), op: t.op.clone(), tool: t.tool, tab: 0 };
        self.sel = t.sources.iter().copied().filter(|s| self.doc.shape(*s).is_some()).collect();
        self.open_page(Page::Form);
    }
    pub fn recalculate_all(&mut self) { if self.busy() { return } self.doc.toolpaths.iter_mut().for_each(|t| t.stale = true); self.view.reset(); self.recalculate() }
    fn right_dock(&mut self, ui: &mut Ui) {
        let mut flip = false;
        dock_title(ui, "Toolpaths", Icon::DockRight, "Switch to the design panel", &mut flip);
        if flip { self.right_open = false; self.left_open = true }
        self.tree_panel(ui);
        // The buttons of a form stay in reach however long the form is.
        let keys = if self.page == Page::Form { Panel::bottom("form_buttons").resizable(false).show_separator_line(false).frame(egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 0, top: 4, bottom: 5 })).show(ui, |ui| {
            if self.status.1 { ui.colored_label(theme::RED, &self.status.0); }
            pair(ui, "Calculate", "Close")
        }).inner } else { (false, false) };
        ScrollArea::vertical().id_salt(("paths", self.page as u8)).auto_shrink([false, false]).show(ui, |ui| match self.page {
            Page::List => self.path_list(ui),
            Page::Form => self.path_form(ui, keys),
            Page::Preview => { theme::title(ui, Icon::Play, "Preview Toolpaths"); card(ui, "", |ui| self.preview_controls(ui)); if ui.button("Close").clicked() { self.open_page(Page::List) } }
            Page::Save => self.save_page(ui),
        });
    }
    fn path_list(&mut self, ui: &mut Ui) {
        let (u, k) = (self.doc.job.units, self.doc.job.units.scale());
        card(ui, "Material Setup", |ui| {
            let j = &self.doc.job;
            ui.horizontal(|ui| {
                let set = ui.add_sized([52.0, 22.0], Button::new("Set...")).clicked();
                material_sketch(ui, j, &format!("{} {}", r4(j.thickness / k), u.label()));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(theme::small(format!("Z zero: {}", if j.z_zero == ZZero::StockTop { "surface" } else { "bed" })));
                    ui.label(theme::small(format!("XY: {}", j.origin.label().to_lowercase())));
                    ui.label(theme::small(format!("Safe Z: {} {}", r4(j.safe_z / k), u.label())));
                });
                set
            }).inner
        }).then(|| self.open(Dialog::Job));
        ui.label(theme::bold("Toolpath Operations"));
        ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing = vec2(4.0, 3.0); for (i, o) in OPS.iter().enumerate() { if theme::button(ui, o.3, o.1, false, true, 34.0).clicked() { self.new_toolpath(i) } } if theme::button(ui, Icon::Inlay, "Make an inlay pocket and plug", false, !self.sel.is_empty(), 34.0).clicked() { self.open(Dialog::Inlay) } });
        ui.separator();
        let at = self.chosen();
        let some = !self.doc.toolpaths.is_empty();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
            if theme::button(ui, Icon::Tools, "Tool database", false, true, 31.0).clicked() { self.open(Dialog::Tools) }
            if theme::button(ui, Icon::Edit, "Edit the chosen toolpath", false, at.is_some(), 31.0).clicked() { self.edit_toolpath(at.unwrap()) }
            if theme::button(ui, Icon::Copy, "Duplicate the chosen toolpath", false, at.is_some(), 31.0).clicked() { self.path_act(at.unwrap(), PathAct::Duplicate) }
            if theme::button(ui, Icon::Delete, "Delete the chosen toolpath", false, at.is_some(), 31.0).clicked() { self.path_act(at.unwrap(), PathAct::Delete(Which::This)) }
            if theme::button(ui, Icon::Recalc, "Recalculate all toolpaths", false, some && !self.busy(), 31.0).clicked() { self.recalculate_all() }
            if theme::button(ui, Icon::Play, "Preview toolpaths", false, some, 31.0).clicked() { self.open_page(Page::Preview) }
            if theme::button(ui, Icon::Save, "Save toolpaths as G-code", false, some, 31.0).clicked() { self.open_page(Page::Save) }
            if theme::button(ui, Icon::LoadTemplate, "Load a toolpath template", false, true, 31.0).clicked() { self.load_template() }
            if theme::button(ui, Icon::SaveTemplate, "Save ticked toolpaths as a template", false, some, 31.0).clicked() { self.save_template() }
            if theme::button(ui, Icon::Sheet, "Create a job sheet", false, some && !self.busy(), 31.0).clicked() { self.job_sheet() }
        });
    }
    fn path_form(&mut self, ui: &mut Ui, (go, close): (bool, bool)) {
        let u = self.doc.job.units;
        theme::title(ui, match self.form.op { Operation::Profile { .. } => Icon::Profile, Operation::Pocket { .. } => Icon::Pocket, Operation::VCarve { .. } => Icon::VCarve, Operation::Engrave { .. } => Icon::Engrave, Operation::Drill { .. } => Icon::Drill, Operation::ReliefRough { .. } => Icon::Rough, Operation::ReliefFinish { .. } => Icon::Finish },
            match self.form.op { Operation::Profile { .. } => "2D Profile Toolpath".to_string(), _ => format!("{} Toolpath", self.form.op.label()) });
        let mut db = None;
        let f = &mut self.form;
        let tool = self.doc.tools[f.tool.min(self.doc.tools.len() - 1)].clone();
        let l = |ui: &mut Ui, n: &str, v: &mut f64| { row(ui, n, |ui| length(ui, v, u, 0.0..=1000.0)); };
        if !matches!(f.op, Operation::ReliefRough { .. } | Operation::ReliefFinish { .. }) { card(ui, "Cutting Depths", |ui| ui.horizontal(|ui| { depth_sketch(ui); grid(ui, "depths", |ui| match &mut f.op {
            Operation::Profile { start, depth, .. } | Operation::Pocket { start, depth, .. } | Operation::Engrave { start, depth } | Operation::Drill { start, depth, .. } => { l(ui, "Start depth", start); l(ui, "Cut depth", depth) }
            Operation::VCarve { start, flat_depth, .. } => { l(ui, "Start depth", start); let mut on = flat_depth.is_some(); if row(ui, "Flat depth", |ui| ui.checkbox(&mut on, "")).changed() { *flat_depth = on.then_some(3.0) } if let Some(d) = flat_depth { l(ui, "", d) } }
            _ => {}
        }) })); }
        card(ui, "", |ui| {
            ui.horizontal(|ui| { let (r, _) = ui.allocate_exact_size(vec2(9.0, 18.0), egui::Sense::hover()); theme::cutter(ui.painter(), r, &tool.cutter); ui.label(theme::bold("Tool:")); ui.label(&tool.name); });
            ui.horizontal(|ui| { if ui.button("Select...").clicked() { db = Some(()) } ui.weak(format!("{:.0} {}/min   {:.0} rpm", tool.feed / u.scale(), u.label(), tool.rpm)); });
            if let Operation::Profile { depth, .. } | Operation::Pocket { depth, .. } | Operation::Engrave { depth, .. } = f.op { let last = matches!(f.op, Operation::Profile { side: Side::Outside | Side::Inside, finish, .. } if finish.last > 0.0); ui.separator(); ui.label(format!("Passes: {}{}", (depth / tool.pass_depth - 1e-9).ceil().max(1.0), if last { " + last pass" } else { "" })); }
        });
        match &mut f.op {
            Operation::Profile { side, climb, allowance, ramp, tabs, tab_len, tab_height, finish: x, .. } => {
                card(ui, "Machine Vectors", |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| for (n, s) in [("Outside / Right", Side::Outside), ("Inside / Left", Side::Inside), ("On", Side::On)] { ui.radio_value(side, s, n); });
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| side_sketch(ui, *side));
                    });
                    direction(ui, climb);
                    grid(ui, "al", |ui| l(ui, "Allowance offset", allowance));
                });
                // Settings that are switched off stay in view, greyed out.
                ui.add_enabled_ui(*side != Side::On, |ui| card(ui, "", |ui| {
                    let mut on = x.last > 0.0;
                    let usual = (tool.diameter * 0.08).min(0.5);
                    if ui.checkbox(&mut on, theme::bold("Do separate last pass")).on_hover_text("Leaves a little material, then cleans the edge in one full-depth pass").changed() { x.last = if on { usual } else { 0.0 } }
                    ui.add_enabled_ui(on, |ui| {
                        let mut v = if on { x.last } else { usual };
                        grid(ui, "last", |ui| { row(ui, "Allowance", |ui| length(ui, &mut v, u, 0.01..=tool.radius())); });
                        if on { x.last = v }
                        ui.checkbox(&mut x.last_reverse, "Reverse direction");
                    });
                }));
                card(ui, "", |ui| {
                    let mut on = *tabs > 0;
                    if ui.checkbox(&mut on, theme::bold("Add tabs to toolpath")).changed() { *tabs = if on { 4 } else { 0 } }
                    ui.add_enabled_ui(on, |ui| grid(ui, "tabs", |ui| {
                        let mut n = if on { *tabs } else { 4 };
                        row(ui, "Number", |ui| ui.add_sized([62.0, 19.0], DragValue::new(&mut n).range(1..=100)));
                        if on { *tabs = n }
                        l(ui, "Length", tab_len); l(ui, "Thickness", tab_height);
                    }));
                });
                card(ui, "", |ui| {
                    theme::tabs(ui, &["Ramps", "Leads", "Order"], &mut f.tab);
                    ui.add_space(2.0);
                    match f.tab {
                        0 => {
                            let mut on = *ramp > 0.0;
                            if ui.checkbox(&mut on, theme::bold("Add ramps to toolpath")).on_hover_text("Slopes down into the material at the plunge rate, instead of plunging").changed() { *ramp = if on { 20.0 } else { 0.0 } }
                            ui.add_enabled_ui(on, |ui| {
                                ui.label(theme::bold("Type"));
                                ui.horizontal(|ui| {
                                    ramp_sketch(ui, x.ramp);
                                    ui.vertical(|ui| for (n, r, tip) in [("Smooth", Ramp::Smooth, "One slope down along the vector. Open vectors are ramped back and forth."), ("Zig Zag", Ramp::ZigZag, "Back and forth over the start of the vector"), ("Spiral", Ramp::Spiral, "Comes down steadily all the way round, then makes a flat lap")] { ui.radio_value(&mut x.ramp, r, n).on_hover_text(tip); });
                                });
                                ui.label(theme::bold("Specify Ramp"));
                                let lead = x.lead != Lead::None && *side != Side::On;
                                let mut along = lead && x.ramp_on_lead;
                                if ui.add_enabled(lead, egui::Checkbox::new(&mut along, "Ramp on lead in")).on_hover_text("Comes down along the lead in, so the part itself is cut level").on_disabled_hover_text("Add a lead in on the Leads tab first").changed() { x.ramp_on_lead = along }
                                ui.add_enabled_ui(!along && x.ramp != Ramp::Spiral, |ui| {
                                    let mut by_angle = x.ramp_angle.is_some();
                                    let was = by_angle;
                                    let mut dist = if on { *ramp } else { 20.0 };
                                    let mut deg = x.ramp_angle.unwrap_or(10.0);
                                    grid(ui, "ramp", |ui| {
                                        ui.radio_value(&mut by_angle, false, "Distance");
                                        ui.add_enabled_ui(!was, |ui| { ui.push_id("d", |ui| length(ui, &mut dist, u, 0.1..=1000.0)) }); ui.end_row();
                                        ui.radio_value(&mut by_angle, true, "Angle");
                                        ui.add_enabled_ui(was, |ui| ui.horizontal(|ui| { ui.add_sized([62.0, 19.0], DragValue::new(&mut deg).range(0.5..=60.0)); ui.label("degrees") })); ui.end_row();
                                        if was && x.ramp == Ramp::ZigZag { ui.label("Turn after"); ui.push_id("t", |ui| length(ui, &mut dist, u, 0.1..=1000.0)); ui.end_row() }
                                    });
                                    if on { *ramp = dist }
                                    x.ramp_angle = by_angle.then_some(deg);
                                });
                            });
                        }
                        1 if *side == Side::On => { ui.weak("Leads need a cut on the outside or inside of the vectors."); }
                        1 => {
                            let mut on = x.lead != Lead::None;
                            if ui.checkbox(&mut on, "Add lead in").on_hover_text("Starts in the waste, so no entry mark is left on the part").changed() { x.lead = if on { Lead::Circular { radius: 5.0 } } else { Lead::None }; if x.lead_len <= 0.0 { x.lead_len = 5.0 } x.lead_out = on }
                            if !on { return }
                            let mut round = matches!(x.lead, Lead::Circular { .. });
                            let was = round;
                            ui.horizontal(|ui| { ui.radio_value(&mut round, false, "Straight line"); ui.radio_value(&mut round, true, "Circular"); });
                            if round != was { x.lead = if round { Lead::Circular { radius: 5.0 } } else { Lead::Straight { angle: 45.0 } } }
                            grid(ui, "lead", |ui| {
                                match &mut x.lead { Lead::Straight { angle } => { row(ui, "Angle", |ui| ui.add(DragValue::new(angle).range(0.0..=90.0).suffix("\u{b0}"))); } Lead::Circular { radius } => { row(ui, "Radius", |ui| length(ui, radius, u, 0.1..=500.0)); } Lead::None => {} }
                                row(ui, "Lead length", |ui| length(ui, &mut x.lead_len, u, 0.1..=500.0));
                                ui.label("Overcut").on_hover_text("Carries on past the start point before leaving"); length(ui, &mut x.overcut, u, 0.0..=500.0); ui.end_row();
                            });
                            ui.checkbox(&mut x.lead_out, "Add lead out");
                        }
                        _ => {
                            for (n, o) in [("Shortest path", Order::Shortest), ("Vector selection order", Order::Selection), ("Left to right", Order::LeftToRight), ("Bottom to top", Order::BottomToTop)] { ui.radio_value(&mut x.order, o, n); }
                            ui.weak("Holes are always cut before the outline around them.");
                        }
                    }
                });
            }
            Operation::Pocket { fill, angle, climb, allowance, skip_tight, .. } => card(ui, "Clear Pocket", |ui| {
                ui.horizontal(|ui| { ui.radio_value(fill, Fill::Offset, "Offset"); ui.radio_value(fill, Fill::Raster, "Raster"); });
                direction(ui, climb);
                grid(ui, "pk", |ui| { if *fill == Fill::Raster { row(ui, "Raster angle", |ui| ui.add(DragValue::new(angle).range(-180.0..=180.0).suffix("\u{b0}"))); } l(ui, "Pocket allowance", allowance); });
                ui.checkbox(skip_tight, "Skip areas too tight for the tool").on_hover_text("Leave them for another cutter");
            }),
            Operation::VCarve { start, flat_depth, from_surface, cleared_by } => if *start > 0.0 || flat_depth.is_some() { card(ui, "Clearance", |ui| {
                if *start > 0.0 { ui.checkbox(from_surface, "Cut from the surface").on_hover_text("Step down through the material above the start depth. Needed when nothing has cleared it."); }
                if flat_depth.is_some() { let mut on = cleared_by.is_some(); if ui.checkbox(&mut on, "Flats cleared by an end mill").on_hover_text("The V-bit skips the flat areas another toolpath clears").changed() { *cleared_by = on.then_some(6.0) } if let Some(d) = cleared_by { grid(ui, "clr", |ui| l(ui, "Mill diameter", d)) } }
            }) },
            Operation::Drill { peck, .. } => card(ui, "Peck Drilling", |ui| grid(ui, "peck", |ui| l(ui, "Peck depth", peck))),
            Operation::ReliefRough { allowance } => card(ui, "Roughing", |ui| grid(ui, "rough", |ui| l(ui, "Machining allowance", allowance))),
            Operation::ReliefFinish { along_y } => card(ui, "Machining Strategy", |ui| { ui.radio_value(along_y, false, "Raster along X"); ui.radio_value(along_y, true, "Raster along Y"); }),
            Operation::Engrave { .. } => {}
        }
        let needs = f.op.needs_vectors();
        card(ui, "", |ui| {
            if needs { let n = self.sel.len(); ui.colored_label(if n == 0 { theme::AMBER } else { theme::TEXT }, if n == 0 { "Select the vectors to machine in the 2D view.".to_string() } else { many(n) }); }
            ui.horizontal(|ui| { ui.label("Name:"); ui.add(egui::TextEdit::singleline(&mut f.name).desired_width(f32::INFINITY)); });
        });
        if db.is_some() { let at = self.form.tool; self.open(Dialog::Tools); if let Some(d) = &mut self.draft_tools { d.at = at; d.pick = true } }
        if close { self.open_page(Page::List) }
        if go {
            if needs && self.sel.is_empty() { return self.fail("Select one or more vectors first.") }
            let t = Toolpath { name: self.form.name.clone(), op: self.form.op.clone(), tool: self.form.tool, sources: if needs { self.sel.clone() } else { vec![] }, visible: true, moves: Default::default(), stale: true };
            match self.form.editing { Some(i) if i < self.doc.toolpaths.len() => self.doc.toolpaths[i] = t, _ => { self.doc.toolpaths.push(t); self.form.editing = Some(self.doc.toolpaths.len() - 1) } }
            self.chosen = self.form.editing;
            self.touch(false); self.view.reset(); self.recalculate();
        }
    }
    fn save_page(&mut self, ui: &mut Ui) {
        theme::title(ui, Icon::Save, "Save Toolpaths");
        card(ui, "Toolpaths to Save", |ui| {
            if self.doc.toolpaths.is_empty() { ui.weak("There are no toolpaths yet."); }
            if self.doc.toolpaths.iter().all(|t| !t.visible) && !self.doc.toolpaths.is_empty() { ui.weak("Tick the toolpaths to save in the list below."); }
            for t in self.doc.toolpaths.iter().filter(|t| t.visible) { ui.label(&t.name); if t.stale { ui.colored_label(theme::AMBER, "Needs calculating"); } else { ui.weak(&self.doc.tools[t.tool].name); } }
        });
        card(ui, "Post-Processor", |ui| {
            egui::ComboBox::from_id_salt("post").width(200.0).selected_text(post::POSTS[self.post].name).show_ui(ui, |ui| for (i, p) in post::POSTS.iter().enumerate() { ui.selectable_value(&mut self.post, i, p.name); });
            if !post::POSTS[self.post].changer { ui.weak("This machine needs a separate file for each tool."); }
        });
        ui.colored_label(theme::AMBER, "Check the preview and run an air cut above the material before cutting.");
        if self.status.1 { ui.colored_label(theme::RED, &self.status.0); }
        let (go, close) = pair(ui, "Save...", "Close");
        if go { self.export_gcode() } else if close { self.open_page(Page::List) }
    }
}
pub fn many(n: usize) -> String { if n == 1 { "1 selected vector".into() } else { format!("{n} selected vectors") } }
fn direction(ui: &mut Ui, climb: &mut bool) { ui.horizontal(|ui| { ui.label("Direction"); ui.radio_value(climb, true, "Climb"); ui.radio_value(climb, false, "Conventional"); }); }
pub fn kerf_json(t: &[Bit]) -> Vec<u8> { serde_json::to_vec_pretty(t).unwrap_or_default() }
pub fn cutter_name(c: &Cutter) -> &'static str { match c { Cutter::EndMill => "End Mills", Cutter::BallNose => "Ball Nose", Cutter::VBit { .. } => "V-Bits", Cutter::Drill => "Drills" } }

/// The strip at the top of a side panel.
fn dock_title(ui: &mut Ui, name: &str, icon: Icon, tip: &str, flip: &mut bool) {
    let r = egui::Rect::from_min_size(ui.max_rect().min - vec2(6.0, 0.0), vec2(ui.max_rect().width() + 12.0, 22.0));
    ui.painter().rect_filled(r, 0, theme::STRIP);
    ui.horizontal(|ui| { ui.set_height(22.0); ui.label(name); ui.with_layout(Layout::right_to_left(Align::Center), |ui| *flip = theme::button(ui, icon, tip, false, true, 20.0).clicked()); });
}

// Small diagrams beside the settings they explain.
const WOOD: Color32 = Color32::from_rgb(232, 196, 146);
fn sketch(ui: &mut Ui, w: f32, h: f32, f: impl FnOnce(&egui::Painter, egui::Pos2, &dyn Fn(Color32) -> Color32)) {
    let (r, _) = ui.allocate_exact_size(vec2(w, h), egui::Sense::hover());
    let on = ui.is_enabled();
    f(&ui.painter_at(r.expand(1.0)), r.min, &|c| if on { c } else { c.gamma_multiply(0.4) });
}
fn arrow(p: &egui::Painter, a: egui::Pos2, b: egui::Pos2, s: egui::Stroke) {
    p.line_segment([a, b], s);
    let d = (b - a).normalized() * 4.0;
    for q in [vec2(-d.y, d.x), vec2(d.y, -d.x)] { p.line_segment([b, b - d + q * 0.6], s); }
}
/// The material seen from the side with its thickness, and from above with the XY datum.
fn material_sketch(ui: &mut Ui, j: &Job, thick: &str) {
    sketch(ui, 92.0, 40.0, |p, o, _| {
        let line = egui::Stroke::new(1.0, Color32::from_rgb(120, 84, 46));
        let side = egui::Rect::from_min_size(o + vec2(2.0, 8.0), vec2(38.0, 14.0));
        p.rect(side, 0, WOOD, line, egui::StrokeKind::Inside);
        let y = if j.z_zero == ZZero::StockTop { side.min.y } else { side.max.y };
        p.line_segment([egui::pos2(side.min.x, y), egui::pos2(side.max.x, y)], egui::Stroke::new(2.0, theme::RED));
        p.text(side.center_bottom() + vec2(0.0, 3.0), egui::Align2::CENTER_TOP, thick, egui::FontId::proportional(10.5), theme::TEXT);
        let top = egui::Rect::from_min_size(o + vec2(52.0, 6.0), vec2(34.0, 24.0));
        p.rect(top, 0, WOOD, line, egui::StrokeKind::Inside);
        let q = Job { width: 1.0, height: 1.0, ..j.clone() }.origin_xy();
        p.circle_filled(egui::pos2(top.min.x + top.width() * q.x as f32, top.max.y - top.height() * q.y as f32), 3.0, theme::RED);
    });
}
fn depth_sketch(ui: &mut Ui) {
    sketch(ui, 36.0, 40.0, |p, o, c| {
        let at = |x: f32, y: f32| o + vec2(x, y);
        for (a, b) in [((0.0, 6.0), (14.0, 36.0)), ((14.0, 26.0), (28.0, 36.0)), ((28.0, 6.0), (36.0, 36.0))] { p.rect_filled(egui::Rect::from_min_max(at(a.0, a.1), at(b.0, b.1)), 0, c(WOOD)); }
        let s = egui::Stroke::new(1.3, c(theme::TEXT));
        p.line([(0.0, 6.0), (14.0, 6.0), (14.0, 26.0), (28.0, 26.0), (28.0, 6.0), (36.0, 6.0)].map(|q| at(q.0, q.1)).to_vec(), s);
        arrow(p, at(21.0, 7.0), at(21.0, 24.0), egui::Stroke::new(1.2, c(theme::RED)));
    });
}
fn side_sketch(ui: &mut Ui, side: Side) {
    sketch(ui, 58.0, 58.0, |p, o, c| {
        let part = egui::Rect::from_min_size(o + vec2(13.0, 13.0), vec2(34.0, 34.0));
        p.rect(part, 0, Color32::WHITE, egui::Stroke::new(1.3, c(theme::TEXT)), egui::StrokeKind::Middle);
        let path = part.expand(match side { Side::Outside => 6.0, Side::Inside => -6.0, Side::On => 0.0 });
        p.rect_stroke(path, 0, egui::Stroke::new(1.0, c(theme::RED)), egui::StrokeKind::Middle);
        p.circle(path.right_top(), 6.0, c(Color32::from_rgb(240, 220, 120)), egui::Stroke::new(1.0, c(theme::TEXT)));
    });
}
/// The cutter's height along the vector.
fn ramp_sketch(ui: &mut Ui, r: Ramp) {
    sketch(ui, 92.0, 52.0, |p, o, c| {
        let at = |x: f32, y: f32| o + vec2(x, y);
        p.rect_filled(egui::Rect::from_min_max(at(2.0, 10.0), at(90.0, 48.0)), 0, c(WOOD));
        p.line_segment([at(2.0, 10.0), at(90.0, 10.0)], egui::Stroke::new(1.2, c(theme::TEXT)));
        let v: &[(f32, f32)] = match r { Ramp::Smooth => &[(8.0, 10.0), (46.0, 38.0), (86.0, 38.0)], Ramp::ZigZag => &[(8.0, 10.0), (46.0, 24.0), (8.0, 38.0), (86.0, 38.0)], Ramp::Spiral => &[(8.0, 10.0), (84.0, 38.0)] };
        for w in v.windows(2) { arrow(p, at(w[0].0, w[0].1), at(w[1].0, w[1].1), egui::Stroke::new(1.5, c(theme::RED))); }
    });
}
