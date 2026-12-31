use crate::{app::{App, config_dir}, theme};
use eframe::egui::{self, Color32, ColorImage, Sense, TextureHandle, vec2};
use kerf_core::{geom, kurbo::{Affine, Point}, plugin::{Item, ItemKind, Library}};
use std::{collections::HashMap, path::{Path, PathBuf}, sync::mpsc};

const PX: usize = 88;
pub struct Shelf { pub lib: Library, search: String, category: String, pub pick: Option<Item>, size: f64, thumbs: HashMap<String, Option<TextureHandle>>, tx: mpsc::Sender<(String, ColorImage)>, rx: mpsc::Receiver<(String, ColorImage)>, left: usize }
pub fn plugin_dir() -> Option<PathBuf> { config_dir().map(|c| c.join("plugins")) }

fn thumb(it: &Item) -> ColorImage {
    let mut px = vec![Color32::from_rgb(250, 251, 252); PX * PX];
    if it.kind == ItemKind::Heightmap {
        if let Ok(r) = it.heightmap(PX) {
            // Imported files keep their own resolution.
            let k = r.w.max(r.h) as f64 / PX as f64;
            let q = |x: f64, y: f64| r.px[(y as usize).min(r.h - 1) * r.w + (x as usize).min(r.w - 1)] as f64 / 65535.0;
            for y in 0..PX { for x in 0..PX {
                let (u, v) = (x as f64 * k - (PX as f64 * k - r.w as f64) / 2.0, (PX - 1 - y) as f64 * k - (PX as f64 * k - r.h as f64) / 2.0);
                if u < 0.0 || v < 0.0 || u >= r.w as f64 || v >= r.h as f64 { continue }
                let l = (105.0 + 70.0 * q(u, v) + 330.0 * (q(u + k, v) - q(u, v)) - 330.0 * (q(u, v + k) - q(u, v))).clamp(20.0, 255.0);
                px[y * PX + x] = Color32::from_rgb(l as u8, (l * 0.85) as u8, (l * 0.66) as u8);
            } }
        }
    } else if let Ok(p) = it.vector() {
        let mp = geom::region(&geom::flatten(&p, 0.004));
        let s = PX as f64;
        for y in 0..PX { for x in 0..PX {
            let n = [(0.25, 0.25), (0.75, 0.75), (0.25, 0.75), (0.75, 0.25)].iter().filter(|o| geom::inside(&mp, Point::new((x as f64 + o.0) / s * 1.12 - 0.56, 0.56 - (y as f64 + o.1) / s * 1.12))).count();
            if n > 0 { let t = n as f32 / 4.0; px[y * PX + x] = Color32::from_rgb(250, 251, 252).lerp_to_gamma(theme::TEXT, t) }
        } }
    }
    ColorImage::new([PX, PX], px)
}
fn copy_dir(a: &Path, b: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(b)?;
    for e in std::fs::read_dir(a)? { let e = e?; let t = e.file_type()?; if t.is_dir() { copy_dir(&e.path(), &b.join(e.file_name()))? } else if t.is_file() { std::fs::copy(e.path(), b.join(e.file_name()))?; } }
    Ok(())
}

impl Shelf {
    pub fn new() -> Self { let (tx, rx) = mpsc::channel(); Shelf { lib: Library::load(plugin_dir().as_deref()), search: String::new(), category: String::new(), pick: None, size: 80.0, thumbs: HashMap::new(), tx, rx, left: 0 } }
    pub fn working(&self) -> bool { self.left > 0 }
}
impl App {
    pub fn install_plugin(&mut self) {
        let Some(from) = rfd::FileDialog::new().set_title("Choose a plugin folder").pick_folder() else { return };
        if !from.join("plugin.json").is_file() { return self.fail("That folder has no plugin.json, so it is not a plugin.") }
        let Some(to) = plugin_dir().zip(from.file_name()).map(|(d, n)| d.join(n)) else { return };
        if to.exists() { return self.fail(format!("{} is already installed. Remove it from the plugin folder first.", to.display())) }
        match copy_dir(&from, &to) { Ok(()) => self.reload_plugins(), Err(e) => self.fail(format!("Could not install the plugin: {e}")) }
    }
    pub fn reload_plugins(&mut self) {
        self.shelf = Shelf::new();
        if self.shelf.lib.errors.is_empty() { self.say(format!("Loaded {} plugins with {} items.", self.shelf.lib.plugins.len(), self.shelf.lib.items.len())) } else { self.fail(self.shelf.lib.errors.join("  ")) }
    }
    pub fn library_panel(&mut self, ui: &mut egui::Ui, kinds: &[ItemKind]) {
        let s = &mut self.shelf;
        while let Ok((k, im)) = s.rx.try_recv() { s.left -= 1; let t = ui.ctx().load_texture(&k, im, Default::default()); s.thumbs.insert(k, Some(t)); }
        ui.add(egui::TextEdit::singleline(&mut s.search).hint_text("Search the library").desired_width(f32::INFINITY));
        let mut cats: Vec<&str> = s.lib.items.iter().filter(|i| kinds.contains(&i.kind)).map(|i| i.category.as_str()).collect();
        cats.sort(); cats.dedup();
        if !cats.contains(&s.category.as_str()) { s.category.clear() }
        egui::ComboBox::from_id_salt("category").width(ui.available_width() - 8.0).selected_text(if s.category.is_empty() { "All categories" } else { &s.category }).show_ui(ui, |ui| {
            ui.selectable_value(&mut s.category, String::new(), "All categories");
            for c in cats { ui.selectable_value(&mut s.category, c.to_string(), c); }
        });
        let find = s.search.to_lowercase();
        let shown: Vec<usize> = s.lib.items.iter().enumerate().filter(|(_, i)| kinds.contains(&i.kind) && (s.category.is_empty() || i.category == s.category) && find.split_whitespace().all(|w| i.name.to_lowercase().contains(w) || i.category.to_lowercase().contains(w))).map(|x| x.0).collect();
        ui.weak(format!("{} items", shown.len()));
        let units = self.doc.job.units;
        let mut place = false;
        if let Some(p) = &mut s.pick {
            if kinds.contains(&p.kind) {
                egui::Frame::new().fill(theme::BOARD).inner_margin(8).corner_radius(6).show(ui, |ui| {
                    ui.label(theme::bold(&p.name));
                    egui::ScrollArea::vertical().id_salt("params").max_height(170.0).show(ui, |ui| egui::Grid::new("p").num_columns(2).show(ui, |ui| {
                        for (d, v) in p.params.iter().zip(&mut p.values) { ui.label(&d.label); ui.add(egui::DragValue::new(v).range(d.min..=d.max).speed(if d.whole { 0.05 } else { (d.max - d.min) / 300.0 }).max_decimals(if d.whole { 0 } else { 3 })); ui.end_row(); }
                        if p.kind == ItemKind::Vector { ui.label("Size"); crate::panels::length(ui, &mut s.size, units, 0.5..=5000.0); ui.end_row(); }
                    }));
                    place = ui.add_sized([ui.available_width(), 28.0], egui::Button::new(if p.kind == ItemKind::Gadget { "Run gadget" } else { "Add to project" })).clicked();
                });
            }
        }
        let room = ui.available_width() - 14.0;
        let cols = ((room / 92.0) as usize).max(1);
        let cell = vec2(room / cols as f32 - 4.0, 120.0);
        egui::ScrollArea::vertical().id_salt("shelf").auto_shrink([false, false]).show_rows(ui, cell.y, shown.len().div_ceil(cols), |ui, rows| {
            for r in rows { ui.horizontal(|ui| { ui.spacing_mut().item_spacing.x = 4.0; for &i in shown.iter().skip(r * cols).take(cols) {
                let it = &s.lib.items[i];
                let (rect, resp) = ui.allocate_exact_size(cell, Sense::click());
                let on = s.pick.as_ref().is_some_and(|p| p.name == it.name && p.plugin == it.plugin);
                ui.painter().rect_filled(rect, 5, if on { theme::PICK } else if resp.hovered() { theme::BOARD } else { Color32::from_rgb(250, 251, 252) });
                let key = format!("{}/{}/{}", it.plugin, it.category, it.name);
                match s.thumbs.get(&key) {
                    Some(Some(t)) => { ui.painter().image(t.id(), egui::Rect::from_min_size(egui::pos2(rect.center().x - 42.0, rect.min.y + 3.0), vec2(84.0, 84.0)), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE); }
                    Some(None) => {}
                    None => { s.thumbs.insert(key.clone(), None); s.left += 1; let (tx, it, c) = (s.tx.clone(), it.clone(), ui.ctx().clone()); rayon::spawn(move || { let _ = tx.send((key, thumb(&it))); c.request_repaint() }); }
                }
                let g = ui.painter().layout(it.name.clone(), egui::FontId::proportional(10.0), theme::DIM, cell.x - 8.0);
                ui.painter().with_clip_rect(rect.shrink(2.0)).galley(rect.left_bottom() + vec2(4.0, -28.0), g, theme::DIM);
                let double = resp.double_clicked();
                if resp.on_hover_text(format!("{}\n{} - {}", it.name, it.category, it.plugin)).clicked() { s.pick = Some(it.clone()) }
                if double { place = true }
            } }); }
        });
        if place { if let Some(it) = self.shelf.pick.clone() { self.place(&it) } }
    }
    fn place(&mut self, it: &Item) {
        let j = &self.doc.job;
        let c = Point::new(j.width / 2.0, j.height / 2.0);
        let r = match it.kind {
            ItemKind::Vector => it.vector().map(|p| { self.sel = vec![self.doc.add(&it.name, Affine::translate(c.to_vec2()) * Affine::scale(self.shelf.size) * p, self.layer)]; self.touch(true) }),
            ItemKind::Heightmap => it.heightmap(640).map(|r| { let tab = self.left; self.add_relief(&it.name, r, None); self.left = tab }),
            ItemKind::Gadget => it.gadget(&self.doc, &self.sel).map(|p| {
                // Separate outlines stay individually selectable.
                let v = geom::flatten(&p, geom::TOL);
                self.sel = v.iter().map(|c| self.doc.add(&it.name, geom::to_path(std::slice::from_ref(c)), self.layer)).collect();
                self.touch(true)
            }),
        };
        match r { Ok(()) => self.say(format!("Added {}.", it.name)), Err(e) => self.fail(format!("{}: {e:#}", it.name)) }
    }
}
