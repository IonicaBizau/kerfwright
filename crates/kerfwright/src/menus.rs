//! The toolpath tree and the right-click menus.
use crate::{app::{App, Left, Page}, canvas, panels::{OPS, time}, theme::{self, Icon, Tool}};
use eframe::egui::{self, Align, Align2, Button, Color32, FontId, Layout, Panel, ScrollArea, Sense, Stroke, Ui, pos2, vec2};
use kerf_core::{doc::*, kurbo::Vec2, relief::Combine};

/// What a menu command applies to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Which { This, OnlyThis, AllButThis, SameTool, Visible, Invisible, All }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PathAct { Show(Which), Hide(Which), Edit, Rename, Duplicate, Recalculate(Which), Up, Down, Delete(Which) }
/// A name being typed in place.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Naming { Path(usize), Layer(usize), Part(usize) }

pub fn item(ui: &mut Ui, on: bool, text: &str, key: &str) -> bool {
    let b = Button::new(text);
    let c = ui.add_enabled(on, if key.is_empty() { b } else { b.shortcut_text(key) }).clicked();
    if c { ui.close() }
    c
}
/// A right-click menu. Clicking the name of a submenu opens it, and only a command or a click elsewhere closes the menu.
pub fn context(r: &egui::Response, f: impl FnOnce(&mut Ui)) { egui::Popup::context_menu(r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(f); }
fn cmd(k: &str) -> String { format!("{}{k}", if cfg!(target_os = "macos") { "Cmd+" } else { "Ctrl+" }) }

impl App {
    /// The chosen toolpath, if it still exists.
    pub fn chosen(&self) -> Option<usize> { self.chosen.filter(|i| *i < self.doc.toolpaths.len()) }
    pub fn path_act(&mut self, i: usize, a: PathAct) {
        let Some(tool) = self.doc.toolpaths.get(i).map(|t| t.tool) else { return };
        let n = self.doc.toolpaths.len();
        match a {
            PathAct::Show(w) => {
                for (k, t) in self.doc.toolpaths.iter_mut().enumerate() { t.visible = match w { Which::This => t.visible || k == i, Which::OnlyThis => k == i, Which::AllButThis => k != i, Which::SameTool => t.tool == tool, _ => true } }
                self.touch(false); self.view.reset();
            }
            PathAct::Hide(w) => { for (k, t) in self.doc.toolpaths.iter_mut().enumerate() { if w == Which::All || k == i { t.visible = false } } self.touch(false); self.view.reset() }
            PathAct::Edit => self.edit_toolpath(i),
            PathAct::Rename => { self.chosen = Some(i); self.naming = Some((Naming::Path(i), self.doc.toolpaths[i].name.clone())) }
            PathAct::Duplicate => {
                let mut t = self.doc.toolpaths[i].clone();
                t.name += " copy";
                self.doc.toolpaths.insert(i + 1, t);
                if let Some(e) = &mut self.form.editing { if *e > i { *e += 1 } }
                self.chosen = Some(i + 1);
                self.touch(false); self.view.reset();
            }
            PathAct::Recalculate(w) => {
                if self.busy() { return self.fail("Wait for the current calculation to finish.") }
                let v: Vec<usize> = (0..n).filter(|k| match w { Which::This => *k == i, Which::Visible => self.doc.toolpaths[*k].visible, _ => true }).collect();
                if v.is_empty() { return self.fail("No toolpaths are ticked.") }
                for k in &v { self.doc.toolpaths[*k].stale = true }
                self.view.reset();
                self.calculate(v);
            }
            PathAct::Up | PathAct::Down => {
                let to = if a == PathAct::Up { i.checked_sub(1) } else { Some(i + 1).filter(|k| *k < n) };
                let Some(to) = to else { return };
                self.doc.toolpaths.swap(i, to);
                if let Some(e) = &mut self.form.editing { if *e == i { *e = to } else if *e == to { *e = i } }
                self.chosen = Some(to);
                self.touch(false); self.view.reset();
            }
            PathAct::Delete(w) => {
                let gone: Vec<bool> = self.doc.toolpaths.iter().enumerate().map(|(k, t)| match w { Which::This => k == i, Which::Visible => t.visible, Which::Invisible => !t.visible, _ => true }).collect();
                let count = gone.iter().filter(|g| **g).count();
                if count == 0 { return }
                let after = |k: usize| (!gone[k]).then(|| gone[..k].iter().filter(|g| !**g).count());
                // A form left open on a deleted toolpath has nothing to edit.
                if let Some(e) = self.form.editing.filter(|e| *e < n) { self.form.editing = after(e); if self.form.editing.is_none() && self.page == Page::Form { self.page = Page::List } }
                self.chosen = self.chosen().and_then(after);
                self.naming = None;
                let mut k = 0;
                self.doc.toolpaths.retain(|_| { k += 1; !gone[k - 1] });
                self.touch(false); self.view.reset();
                self.say(if count == 1 { "Deleted 1 toolpath. Undo brings it back.".to_string() } else { format!("Deleted {count} toolpaths. Undo brings them back.") });
            }
        }
    }
    fn path_menu(&mut self, ui: &mut Ui, i: usize) {
        use Which::*;
        ui.set_min_width(170.0);
        let mut act = None;
        let n = self.doc.toolpaths.len();
        let free = !self.busy();
        let mut sub = |ui: &mut Ui, title: &str, on: bool, make: fn(Which) -> PathAct, v: &[(&str, Which)]| { ui.add_enabled_ui(on, |ui| ui.menu_button(title, |ui| for (t, w) in v { if item(ui, true, t, "") { act = Some(make(*w)) } })); };
        sub(ui, "Show", true, PathAct::Show, &[("Show This", This), ("Show Only This", OnlyThis), ("Show All But This", AllButThis), ("Show All With This Tool", SameTool), ("Show All", All)]);
        sub(ui, "Hide", true, PathAct::Hide, &[("Hide This", This), ("Hide All", All)]);
        ui.separator();
        let mut one = None;
        if item(ui, true, "Edit...", "") { one = Some(PathAct::Edit) }
        if item(ui, true, "Rename", "") { one = Some(PathAct::Rename) }
        if item(ui, true, "Duplicate", "") { one = Some(PathAct::Duplicate) }
        ui.separator();
        sub(ui, "Recalculate", free, PathAct::Recalculate, &[("Recalculate This", This), ("Recalculate Visible", Visible), ("Recalculate All", All)]);
        if item(ui, true, "Select Its Vectors", "") { let d = &self.doc; self.sel = d.toolpaths[i].sources.iter().copied().filter(|s| d.shape(*s).is_some()).collect() }
        ui.separator();
        if item(ui, i > 0, "Move Up", "") { one = Some(PathAct::Up) }
        if item(ui, i + 1 < n, "Move Down", "") { one = Some(PathAct::Down) }
        ui.separator();
        if item(ui, true, "Preview Toolpaths...", "") { self.open_page(Page::Preview) }
        if item(ui, true, "Save Toolpaths...", "") { self.open_page(Page::Save) }
        ui.separator();
        sub(ui, "Delete", true, PathAct::Delete, &[("Delete This", This), ("Delete All Invisible", Invisible), ("Delete All Visible", Visible), ("Delete All", All)]);
        if let Some(a) = one.or(act) { self.path_act(i, a) }
    }
    /// Menu for the empty part of the tree.
    fn tree_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(170.0);
        let some = !self.doc.toolpaths.is_empty();
        ui.menu_button("Create Toolpath", |ui| for (i, o) in OPS.iter().enumerate() { if item(ui, true, o.0, "") { self.new_toolpath(i) } });
        if item(ui, true, "Load Template...", "") { self.load_template() }
        ui.separator();
        if item(ui, some, "Show All", "") { self.path_act(0, PathAct::Show(Which::All)) }
        if item(ui, some, "Hide All", "") { self.path_act(0, PathAct::Hide(Which::All)) }
        if item(ui, some && !self.busy(), "Recalculate All", "") { self.path_act(0, PathAct::Recalculate(Which::All)) }
        ui.separator();
        if item(ui, some, "Delete All", "") { self.path_act(0, PathAct::Delete(Which::All)) }
    }
    /// A text field for the name being edited. Returns the new name once it is finished.
    fn name_field(&mut self, ui: &mut Ui, what: Naming) -> Option<String> {
        let (_, s) = self.naming.as_mut().filter(|n| n.0 == what)?;
        let r = ui.add(egui::TextEdit::singleline(s).id_salt("naming").desired_width(f32::INFINITY));
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) { self.naming = None; return None }
        if r.lost_focus() { let s = s.trim().to_string(); self.naming = None; return (!s.is_empty()).then_some(s) }
        if !r.has_focus() { r.request_focus() }
        None
    }
    fn is_naming(&self, what: Naming) -> bool { self.naming.as_ref().is_some_and(|n| n.0 == what) }

    /// The list of toolpaths below whichever form is open.
    pub fn tree(&mut self, ui: &mut Ui) {
        let some = !self.doc.toolpaths.is_empty();
        let at = self.chosen();
        let mut act = None;
        let mut all = some && self.doc.toolpaths.iter().all(|t| t.visible);
        ui.horizontal(|ui| {
            if ui.add_enabled(some, egui::Checkbox::new(&mut all, theme::bold("Toolpaths"))).changed() { act = Some((0, if all { PathAct::Show(Which::All) } else { PathAct::Hide(Which::All) })) }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::button(ui, Icon::Down, "Move down", false, at.is_some_and(|i| i + 1 < self.doc.toolpaths.len()), 22.0).clicked() { act = at.map(|i| (i, PathAct::Down)) }
                if theme::button(ui, Icon::Up, "Move up", false, at.is_some_and(|i| i > 0), 22.0).clicked() { act = at.map(|i| (i, PathAct::Up)) }
            });
        });
        ui.separator();
        let mut total = 0.0;
        ScrollArea::vertical().id_salt("tree").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let n = self.doc.toolpaths.len();
            for i in 0..n {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0), Sense::click());
                let t = &self.doc.toolpaths[i];
                let tool = &self.doc.tools[t.tool];
                let (stale, name, mut on) = (t.stale, t.name.clone(), t.visible);
                let note = if stale { "Needs calculating".to_string() } else { let s = t.stats(tool).seconds; total += s; time(s) };
                resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, at == Some(i), &name));
                let p = ui.painter().clone();
                let wire = Stroke::new(1.0, Color32::from_gray(160));
                let x = r.min.x + 8.0;
                p.line_segment([pos2(x, r.min.y), pos2(x, if i + 1 == n { r.center().y } else { r.max.y })], wire);
                p.line_segment([pos2(x, r.center().y), pos2(x + 9.0, r.center().y)], wire);
                theme::cutter(&p, egui::Rect::from_min_size(pos2(r.min.x + 37.0, r.min.y + 2.0), vec2(9.0, 17.0)), &tool.cutter);
                let tip = format!("{}\n{note}\nDouble-click to edit, right-click for more", tool.name);
                let text = egui::Rect::from_min_max(pos2(r.min.x + 51.0, r.min.y + 1.0), pos2(r.max.x, r.max.y - 1.0));
                if self.is_naming(Naming::Path(i)) {
                    let new = ui.scope_builder(egui::UiBuilder::new().max_rect(text).id_salt(("name", i)), |ui| self.name_field(ui, Naming::Path(i))).inner;
                    if let Some(s) = new { self.doc.toolpaths[i].name = s; self.touch(false) }
                } else {
                    let chosen = at == Some(i);
                    let c = if stale { theme::AMBER } else { theme::TEXT };
                    let g = p.layout_no_wrap(name.clone(), if chosen { theme::bold_font(12.0) } else { FontId::proportional(12.0) }, c);
                    let w = p.layout_no_wrap(note, FontId::proportional(10.5), if stale { theme::AMBER } else { theme::DIM });
                    let room = p.with_clip_rect(egui::Rect::from_min_max(text.min, pos2(r.max.x - w.size().x - 8.0, r.max.y)).intersect(p.clip_rect()));
                    if chosen || resp.hovered() { room.rect_filled(egui::Rect::from_min_size(text.min, vec2(g.size().x + 8.0, text.height())), 0, if chosen { Color32::from_gray(208) } else { theme::PICK }); }
                    room.galley(pos2(text.min.x + 4.0, r.center().y - g.size().y / 2.0), g, c);
                    p.galley(pos2(r.max.x - w.size().x - 3.0, r.center().y - w.size().y / 2.0), w, theme::DIM);
                }
                let tick = egui::Rect::from_min_size(pos2(r.min.x + 18.0, r.min.y + 1.0), vec2(18.0, 19.0));
                if ui.scope_builder(egui::UiBuilder::new().max_rect(tick).id_salt(("tick", i)), |ui| ui.checkbox(&mut on, "")).inner.on_hover_text("Draw, preview and save this toolpath").changed() {
                    act = Some((i, if on { PathAct::Show(Which::This) } else { PathAct::Hide(Which::This) }))
                }
                if resp.clicked() || resp.secondary_clicked() { self.chosen = Some(i) }
                if resp.double_clicked() { act = Some((i, PathAct::Edit)) }
                context(&resp, |ui| self.path_menu(ui, i));
                // The menu may just have deleted toolpaths.
                if self.doc.toolpaths.len() != n { return }
                if !resp.context_menu_opened() { resp.on_hover_text(tip); }
            }
            if total > 0.0 { ui.add_space(4.0); ui.weak(format!("Estimated time: {}", time(total))).on_hover_text("Excludes acceleration and tool changes"); }
            let (r, rest) = ui.allocate_exact_size(ui.available_size().max(vec2(10.0, 24.0)), Sense::click());
            if !some { ui.painter().text(r.center(), Align2::CENTER_CENTER, "No toolpaths yet", FontId::proportional(12.0), theme::DIM); }
            if rest.clicked() { self.chosen = None }
            context(&rest, |ui| self.tree_menu(ui));
        });
        if let Some((i, a)) = act { self.path_act(i, a) }
    }
    pub fn tree_panel(&mut self, ui: &mut Ui) {
        let f = egui::Frame::new().fill(theme::PANEL).inner_margin(egui::Margin { left: 0, right: 0, top: 6, bottom: 0 });
        Panel::bottom("toolpath_tree").resizable(true).default_size(190.0).size_range(90.0..=520.0).frame(f).show(ui, |ui| self.tree(ui));
    }

    // Drawing
    fn new_layer(&mut self) -> usize {
        let n = self.doc.layers.len();
        let c = [[24, 30, 38], [20, 92, 214], [0, 128, 90], [196, 60, 30], [120, 60, 180]][n % 5];
        self.doc.layers.push(Layer { name: format!("Layer {}", n + 1), color: c, visible: true, locked: false });
        n
    }
    pub fn add_layer(&mut self) { self.layer = self.new_layer(); self.touch(false) }
    /// Moves or copies the selection onto a layer.
    pub fn send_to_layer(&mut self, l: usize, copy: bool) {
        if copy { self.insert(self.picked(), Vec2::ZERO) }
        for s in &mut self.doc.shapes { if self.sel.contains(&s.id) { s.layer = l } }
        self.touch(false);
    }
    /// Menu for the 2D and 3D views.
    pub fn view_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(190.0);
        let (any, many) = (!self.sel.is_empty(), self.sel.len() > 1);
        if self.tool == Tool::Nodes {
            let hit = self.node_at;
            if item(ui, matches!(hit, Some((_, canvas::Spot::Node(_)))), "Delete Point", "") { if let Some((id, canvas::Spot::Node(el))) = hit { self.edit_nodes(id, |p| canvas::delete_node(p, el)) } }
            if item(ui, matches!(hit, Some((_, canvas::Spot::Span(..)))), "Insert Point", "") { if let Some((id, canvas::Spot::Span(el, t))) = hit { self.edit_nodes(id, |p| canvas::insert_node(p, el, t)) } }
            ui.separator();
            if item(ui, any, "Close Vector", "") { self.close_selection() }
            if item(ui, any, "Join Vectors", "J") { self.join_selection() }
            if item(ui, true, "Exit Node Editing", "V") { self.pick_tool(Tool::Select) }
            return
        }
        if item(ui, any, "Cut", &cmd("X")) { self.clip = self.picked(); self.delete() }
        if item(ui, any, "Copy", &cmd("C")) { self.clip = self.picked() }
        if item(ui, !self.clip.is_empty(), "Paste", &cmd("V")) { self.insert(self.clip.clone(), Vec2::new(5.0, 5.0)) }
        if item(ui, any, "Duplicate", &cmd("D")) { self.insert(self.picked(), Vec2::new(5.0, 5.0)) }
        if item(ui, any, "Delete", "Del") { self.delete() }
        ui.separator();
        ui.add_enabled_ui(any, |ui| {
            for (title, copy) in [("Move to Layer", false), ("Copy to Layer", true)] { ui.menu_button(title, |ui| {
                for l in 0..self.doc.layers.len() { let n = self.doc.layers[l].name.clone(); if item(ui, true, &n, "") { self.send_to_layer(l, copy) } }
                ui.separator();
                if item(ui, true, "New Layer", "") { let l = self.new_layer(); self.send_to_layer(l, copy) }
            }); }
        });
        if item(ui, any, "Activate Layer of Selection", "") { if let Some(s) = self.sel.first().and_then(|i| self.doc.shape(*i)) { self.layer = s.layer } }
        ui.separator();
        ui.menu_button("Select", |ui| {
            if item(ui, true, "All Vectors", &cmd("A")) { self.select_all() }
            if item(ui, true, "All Open Vectors", "") { self.check_vectors() }
            if item(ui, true, "All Closed Vectors", "") { self.select_all(); let d = &self.doc; self.sel.retain(|i| d.shape(*i).is_some_and(|s| s.contours().iter().all(|c| c.closed))) }
            if item(ui, true, "Invert Selection", "") { let was = std::mem::take(&mut self.sel); self.select_all(); self.sel.retain(|i| !was.contains(i)) }
            if item(ui, any, "Unselect All", "Esc") { self.sel.clear() }
        });
        ui.add_enabled_ui(any, |ui| ui.menu_button("Align", |ui| {
            if item(ui, true, "Centre in Material", "F9") { self.centre_in_stock() }
            ui.separator();
            for (n, x, y) in [("Left", Some(0.0), None), ("Centre Horizontally", Some(0.5), None), ("Right", Some(1.0), None), ("Top", None, Some(1.0)), ("Centre Vertically", None, Some(0.5)), ("Bottom", None, Some(0.0))] { if item(ui, true, n, "") { self.align(x, y) } }
        }));
        ui.menu_button("Edit Vectors", |ui| {
            if item(ui, any, "Edit Nodes", "N") { self.pick_tool(Tool::Nodes) }
            if item(ui, any, "Join Vectors", "J") { self.join_selection() }
            if item(ui, any, "Close Vectors", "") { self.close_selection() }
            ui.separator();
            if item(ui, many, "Weld", "") { self.boolean(kerf_core::geom::Bool::Union) }
            if item(ui, many, "Subtract", "") { self.boolean(kerf_core::geom::Bool::Subtract) }
            if item(ui, many, "Overlap", "") { self.boolean(kerf_core::geom::Bool::Intersect) }
        });
        let text = self.sel.iter().any(|i| self.doc.shape(*i).is_some_and(|s| s.text.is_some()));
        if item(ui, text, "Convert Text to Vectors", "") { for s in &mut self.doc.shapes { if self.sel.contains(&s.id) { s.text = None } } self.touch(false) }
        ui.separator();
        ui.menu_button("Create Toolpath", |ui| for (i, o) in OPS.iter().enumerate() { if item(ui, true, o.0, "") { self.new_toolpath(i) } });
        ui.separator();
        if item(ui, any, "Zoom to Selection", "") { self.zoom_selection() }
        if item(ui, true, "Zoom to Drawing", "F") { self.fit = true }
    }
    fn edit_nodes(&mut self, id: u64, f: impl FnOnce(&mut kerf_core::kurbo::BezPath) -> bool) {
        self.node_at = None;
        let Some(s) = self.doc.shape_mut(id) else { return };
        if f(&mut s.path) { s.text = None; self.touch(true) } else { self.fail("A vector needs at least two points.") }
    }

    // Layers
    fn drop_layer(&mut self, i: usize) {
        self.doc.layers.remove(i);
        for s in &mut self.doc.shapes { if s.layer > i { s.layer -= 1 } }
        if self.layer > i || self.layer >= self.doc.layers.len() { self.layer = self.layer.saturating_sub(1) }
    }
    pub fn delete_layer(&mut self, i: usize) {
        if self.doc.layers.len() < 2 { return self.fail("A project needs at least one layer.") }
        if self.doc.shapes.iter().any(|s| s.layer == i) { return self.fail("Move or delete the vectors on this layer first.") }
        self.drop_layer(i);
        self.touch(false);
    }
    /// Puts everything on the visible layers onto layer `i` and removes the others.
    pub fn merge_visible(&mut self, i: usize) {
        let from: Vec<usize> = (0..self.doc.layers.len()).filter(|l| *l != i && self.doc.layers[*l].visible).collect();
        for s in &mut self.doc.shapes { if from.contains(&s.layer) { s.layer = i } }
        self.layer = i;
        for l in from.iter().rev() { self.drop_layer(*l) }
        self.touch(false);
    }
    fn layer_menu(&mut self, ui: &mut Ui, i: usize) {
        ui.set_min_width(160.0);
        let mut show: Option<fn(usize, usize, bool) -> bool> = None;
        let locked = self.doc.layers[i].locked;
        if item(ui, self.layer != i, "Activate", "") { self.layer = i }
        ui.separator();
        ui.menu_button("Show", |ui| {
            if item(ui, true, "Show This", "") { show = Some(|k, i, v| v || k == i) }
            if item(ui, true, "Show Only This", "") { show = Some(|k, i, _| k == i) }
            if item(ui, true, "Show All But This", "") { show = Some(|k, i, _| k != i) }
            if item(ui, true, "Show All", "") { show = Some(|_, _, _| true) }
        });
        ui.menu_button("Hide", |ui| { if item(ui, true, "Hide This", "") { show = Some(|k, i, v| v && k != i) } if item(ui, true, "Hide All", "") { show = Some(|_, _, _| false) } });
        if item(ui, true, if locked { "Unlock" } else { "Lock" }, "") { self.doc.layers[i].locked = !locked; self.touch(false) }
        if let Some(f) = show { for (k, l) in self.doc.layers.iter_mut().enumerate() { l.visible = f(k, i, l.visible) } self.touch(false) }
        ui.separator();
        if item(ui, true, "Insert New Layer", "") { self.add_layer() }
        if item(ui, true, "Rename", "") { self.naming = Some((Naming::Layer(i), self.doc.layers[i].name.clone())) }
        if item(ui, self.doc.layers.len() > 1, "Delete", "") { return self.delete_layer(i) }
        if item(ui, self.doc.layers.len() > 1, "Merge Visible", "") { return self.merge_visible(i) }
        ui.separator();
        if item(ui, self.doc.layers[i].visible && !self.doc.layers[i].locked, "Select Layer Vectors", "") { self.sel = self.doc.shapes.iter().filter(|s| s.layer == i).map(|s| s.id).collect() }
    }
    pub fn layers(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.button("Add Layer").clicked() { self.add_layer() }
            if ui.add_enabled(!self.sel.is_empty(), Button::new("Move Selection Here")).on_hover_text("Puts the selected vectors on the active layer").clicked() { self.send_to_layer(self.layer, false) }
        });
        ui.separator();
        let mut c = false;
        ui.spacing_mut().item_spacing.y = 0.0;
        for i in 0..self.doc.layers.len() {
            let on = self.layer == i;
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click());
            ui.painter().rect_filled(r, 0, if on { theme::PICK } else if resp.hovered() { Color32::from_gray(232) } else { theme::BOARD });
            ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink2(vec2(5.0, 2.0))).id_salt(("layer", i)).layout(Layout::left_to_right(Align::Center)), |ui| {
                let l = &mut self.doc.layers[i];
                c |= ui.checkbox(&mut l.visible, "").on_hover_text("Visible").changed();
                c |= ui.color_edit_button_srgb(&mut l.color).changed();
                if l.locked { ui.add(egui::Label::new(theme::small("locked")).selectable(false)); }
                if self.is_naming(Naming::Layer(i)) { if let Some(s) = self.name_field(ui, Naming::Layer(i)) { self.doc.layers[i].name = s; c = true } }
                else { let n = &self.doc.layers[i].name; ui.add(egui::Label::new(if on { theme::bold(n) } else { n.into() }).selectable(false).truncate()); }
            });
            let n = self.doc.layers.len();
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, self.doc.layers.get(i).map_or("", |l| l.name.as_str())));
            if resp.clicked() { self.layer = i }
            if resp.double_clicked() { self.naming = Some((Naming::Layer(i), self.doc.layers[i].name.clone())) }
            context(&resp, |ui| self.layer_menu(ui, i));
            if self.doc.layers.len() != n { break }
        }
        ui.add_space(6.0);
        ui.weak("Click to make a layer active. Right-click for more.");
        if c { self.touch(false) }
        let d = &self.doc;
        self.sel.retain(|i| d.shape(*i).is_some_and(|s| d.layers[s.layer].visible && !d.layers[s.layer].locked));
    }

    // Components
    pub fn part_menu(&mut self, ui: &mut Ui, i: usize) {
        ui.set_min_width(160.0);
        let n = self.doc.relief.parts.len();
        let mut c = false;
        ui.menu_button("Combine Mode", |ui| for k in [Combine::Add, Combine::Subtract, Combine::Highest, Combine::Lowest] { if ui.radio(self.doc.relief.parts[i].combine == k, format!("{k:?}")).clicked() { self.doc.relief.parts[i].combine = k; c = true; ui.close() } });
        ui.separator();
        ui.menu_button("Show", |ui| {
            if item(ui, true, "Show This", "") { self.doc.relief.parts[i].visible = true; c = true }
            if item(ui, true, "Show Only This", "") { for (k, p) in self.doc.relief.parts.iter_mut().enumerate() { p.visible = k == i } c = true }
            if item(ui, true, "Show All But This", "") { for (k, p) in self.doc.relief.parts.iter_mut().enumerate() { p.visible = k != i } c = true }
            if item(ui, true, "Show All", "") { for p in &mut self.doc.relief.parts { p.visible = true } c = true }
        });
        ui.menu_button("Hide", |ui| { if item(ui, true, "Hide This", "") { self.doc.relief.parts[i].visible = false; c = true } if item(ui, true, "Hide All", "") { for p in &mut self.doc.relief.parts { p.visible = false } c = true } });
        ui.separator();
        if item(ui, true, "Rename", "") { self.naming = Some((Naming::Part(i), self.doc.relief.parts[i].name.clone())) }
        if item(ui, true, "Duplicate", "") { let mut p = self.doc.relief.parts[i].clone(); p.name += " copy"; self.doc.relief.parts.insert(i + 1, p); c = true }
        if item(ui, i > 0, "Move Up", "") { self.doc.relief.parts.swap(i, i - 1); c = true }
        if item(ui, i + 1 < n, "Move Down", "") { self.doc.relief.parts.swap(i, i + 1); c = true }
        if item(ui, true, "Delete", "Del") { self.doc.relief.parts.remove(i); c = true }
        if c { self.touch(true) }
    }
    pub fn part_name(&mut self, ui: &mut Ui, i: usize) {
        if self.is_naming(Naming::Part(i)) { if let Some(s) = self.name_field(ui, Naming::Part(i)) { self.doc.relief.parts[i].name = s; self.touch(false) } return }
        let n = self.doc.relief.parts[i].name.clone();
        let r = ui.add(Button::new(theme::bold(&n)).frame(false).truncate()).on_hover_text("Double-click to rename, right-click for more");
        if r.double_clicked() { self.naming = Some((Naming::Part(i), n)) }
        context(&r, |ui| self.part_menu(ui, i));
    }
    /// Shows or hides a side panel, as F11 and F12 do.
    pub fn toggle_dock(&mut self, right: bool) { if right { self.right_open = !self.right_open } else { self.left_open = !self.left_open; if self.left_open { self.left = Left::Drawing } } }
}
