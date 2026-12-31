use eframe::egui::{self, Color32, Response, Sense, Stroke, Ui, vec2};
use kerf_core::{kurbo::{BezPath, PathEl}, tools::Cutter};
use std::{cell::RefCell, collections::HashMap};

/// Warnings that must stay readable on a light panel.
pub const AMBER: Color32 = Color32::from_rgb(176, 92, 0);
pub const TEAL: Color32 = Color32::from_rgb(0, 128, 122);
pub const ACCENT: Color32 = Color32::from_rgb(0, 103, 184);
pub const SELECT: Color32 = Color32::from_rgb(255, 0, 255);
/// Fill behind a chosen item.
pub const PICK: Color32 = Color32::from_rgb(205, 228, 247);
pub const BG: Color32 = Color32::from_rgb(235, 235, 235);
pub const PANEL: Color32 = Color32::from_rgb(245, 245, 245);
pub const BOARD: Color32 = Color32::WHITE;
/// Title strips above the side panels, and the chosen tab.
pub const STRIP: Color32 = Color32::from_rgb(206, 206, 206);
pub const TAB: Color32 = Color32::from_rgb(51, 51, 51);

/// Plain interface fonts that come with each system, regular and bold. The bundled font fills in for anything missing.
const FONTS: [(&str, &str); 5] = [("/System/Library/Fonts/Supplemental/Tahoma.ttf", "/System/Library/Fonts/Supplemental/Tahoma Bold.ttf"), ("C:\\Windows\\Fonts\\tahoma.ttf", "C:\\Windows\\Fonts\\tahomabd.ttf"), ("C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\segoeuib.ttf"),
    ("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"), ("/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf", "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf")];
fn fonts() -> egui::FontDefinitions {
    let mut f = egui::FontDefinitions::default();
    let base = f.families[&egui::FontFamily::Proportional].clone();
    let mut heavy = base.clone();
    if let Some((a, b)) = FONTS.iter().find_map(|(a, b)| Some((std::fs::read(a).ok()?, std::fs::read(b).ok()?))) {
        for (n, d) in [("ui", a), ("ui bold", b)] { f.font_data.insert(n.into(), std::sync::Arc::new(egui::FontData::from_owned(d))); }
        f.families.get_mut(&egui::FontFamily::Proportional).unwrap().insert(0, "ui".into());
        heavy.insert(0, "ui bold".into());
    }
    f.families.insert(heavy_family(), heavy);
    f
}
fn heavy_family() -> egui::FontFamily { egui::FontFamily::Name("bold".into()) }
pub fn bold_font(size: f32) -> egui::FontId { egui::FontId::new(size, heavy_family()) }
pub fn bold(s: impl Into<String>) -> egui::RichText { egui::RichText::new(s).family(heavy_family()) }
pub fn small(s: impl Into<String>) -> egui::RichText { egui::RichText::new(s).size(10.5).color(DIM) }
/// The white bar with an icon and a name at the top of a form.
pub fn title(ui: &mut Ui, icon: Icon, s: impl Into<String>) {
    egui::Frame::new().fill(BOARD).corner_radius(2).inner_margin(6).outer_margin(egui::Margin { left: 0, right: 0, top: 2, bottom: 4 }).show(ui, |ui| ui.horizontal(|ui| {
        ui.set_width(ui.available_width());
        let (r, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
        paint(ui.painter(), icon, r.shrink(2.0), true);
        ui.add_space(4.0);
        ui.label(bold(s).size(12.5));
    }));
}
/// Folder tabs. The chosen one joins the page below it.
pub fn tabs(ui: &mut Ui, names: &[&str], at: &mut u8) {
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    let base = Stroke::new(1.0, Color32::from_gray(150));
    let mut x = all.min.x;
    ui.painter().line_segment([all.left_bottom(), all.right_bottom()], base);
    for (i, n) in names.iter().enumerate() {
        let on = *at == i as u8;
        let g = ui.painter().layout_no_wrap(n.to_string(), if on { bold_font(12.0) } else { egui::FontId::proportional(12.0) }, TEXT);
        let r = egui::Rect::from_min_max(egui::pos2(x, all.min.y + if on { 0.0 } else { 2.0 }), egui::pos2(x + g.size().x + 18.0, all.max.y));
        let resp = ui.interact(r, ui.scope_id().with(("tab", i)), Sense::click());
        ui.painter().rect_filled(r, 0, if on { BOARD } else if resp.hovered() { PICK } else { Color32::from_gray(238) });
        ui.painter().line(vec![r.left_bottom(), r.left_top(), r.right_top(), r.right_bottom()], base);
        if on { ui.painter().line_segment([r.left_bottom() + vec2(1.0, 0.0), r.right_bottom() - vec2(1.0, 0.0)], Stroke::new(2.0, BOARD)); }
        ui.painter().galley(r.center() - g.size() / 2.0, g, TEXT);
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, *n));
        if resp.clicked() { *at = i as u8 }
        x = r.max.x;
    }
}
/// A small upright cutter showing its real tip shape.
pub fn cutter(p: &egui::Painter, r: egui::Rect, c: &Cutter) {
    let (l, w, t, b) = (r.min.x + 1.0, r.max.x - 1.0, r.min.y, r.max.y);
    let m = r.center().x;
    let edge = Stroke::new(1.0, Color32::from_gray(80));
    let tip = match c {
        Cutter::EndMill => vec![egui::pos2(w, b), egui::pos2(l, b)],
        Cutter::BallNose => vec![egui::pos2(w, b - 4.0), egui::pos2(m + 2.0, b - 0.7), egui::pos2(m - 2.0, b - 0.7), egui::pos2(l, b - 4.0)],
        Cutter::VBit { .. } => vec![egui::pos2(w, b - 7.0), egui::pos2(m, b), egui::pos2(l, b - 7.0)],
        Cutter::Drill => vec![egui::pos2(w, b - 3.0), egui::pos2(m, b), egui::pos2(l, b - 3.0)],
    };
    let mut v = vec![egui::pos2(l, t), egui::pos2(w, t)];
    v.extend(tip);
    p.add(egui::Shape::convex_polygon(v, Color32::from_gray(196), edge));
    if !matches!(c, Cutter::VBit { .. }) { for y in [0.35, 0.6] { let y = t + (b - t) * y; p.line_segment([egui::pos2(l, y + 2.5), egui::pos2(w, y - 1.0)], edge); } }
}
pub const TEXT: Color32 = Color32::from_rgb(20, 20, 20);
pub const DIM: Color32 = Color32::from_rgb(100, 100, 100);
pub const LINE: Color32 = Color32::from_rgb(205, 205, 205);
pub const RED: Color32 = Color32::from_rgb(190, 32, 32);

pub fn apply(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    ctx.set_theme(egui::Theme::Light);
    ctx.global_style_mut(|s| {
        let v = &mut s.visuals;
        v.panel_fill = PANEL; v.window_fill = PANEL; v.extreme_bg_color = Color32::WHITE; v.faint_bg_color = Color32::from_gray(236);
        v.override_text_color = Some(TEXT);
        v.weak_text_color = Some(DIM);
        v.selection.bg_fill = PICK; v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open, &mut v.widgets.noninteractive] { w.corner_radius = 2.into(); }
        v.widgets.inactive.weak_bg_fill = Color32::from_gray(252); v.widgets.inactive.bg_fill = Color32::from_gray(240); v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_gray(172));
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(229, 241, 251); v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
        v.widgets.active.weak_bg_fill = PICK;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = 2.into(); v.menu_corner_radius = 0.into();
        s.spacing.item_spacing = vec2(6.0, 4.0); s.spacing.button_padding = vec2(8.0, 2.0); s.spacing.icon_width = 14.0; s.spacing.interact_size.y = 19.0;
        for (k, f) in s.text_styles.iter_mut() { f.size = match k { egui::TextStyle::Heading => { f.family = heavy_family(); 13.5 } egui::TextStyle::Small => 10.5, _ => 12.0 } }
    });
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool { Select, Nodes, Circle, Ellipse, Rect, Polygon, Star, Line, Arc, Curve, Text, Measure }
impl Tool {
    pub const ALL: [(Tool, &'static str, egui::Key); 12] = [(Tool::Select, "Select, move and resize", egui::Key::V), (Tool::Nodes, "Edit nodes", egui::Key::N), (Tool::Circle, "Draw circle", egui::Key::O), (Tool::Ellipse, "Draw ellipse", egui::Key::E), (Tool::Rect, "Draw rectangle", egui::Key::R),
        (Tool::Polygon, "Draw polygon", egui::Key::G), (Tool::Star, "Draw star", egui::Key::S), (Tool::Line, "Draw polyline", egui::Key::L), (Tool::Arc, "Draw arc", egui::Key::A), (Tool::Curve, "Draw smooth curve", egui::Key::C), (Tool::Text, "Create text", egui::Key::T), (Tool::Measure, "Measure", egui::Key::M)];
    pub fn info(self) -> (&'static str, egui::Key) { let t = Self::ALL.iter().find(|t| t.0 == self).unwrap(); (t.1, t.2) }
    pub fn icon(self) -> Icon { match self { Tool::Select => Icon::Select, Tool::Nodes => Icon::Nodes, Tool::Circle => Icon::Circle, Tool::Ellipse => Icon::Ellipse, Tool::Rect => Icon::Rect, Tool::Polygon => Icon::Polygon, Tool::Star => Icon::Star, Tool::Line => Icon::Line, Tool::Arc => Icon::Arc, Tool::Curve => Icon::Curve, Tool::Text => Icon::Text, Tool::Measure => Icon::Measure } }
}

/// Original line icons on a 24 x 24 grid: a main stroke, an accent stroke and an accent fill, as SVG paths.
macro_rules! icons { ($($n:ident: $a:literal, $b:literal, $c:literal;)*) => {
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)] pub enum Icon { $($n),* }
    impl Icon {
        #[cfg(test)] pub const ALL: &'static [Icon] = &[$(Icon::$n),*];
        fn art(self) -> [&'static str; 3] { match self { $(Icon::$n => [$a, $b, $c]),* } }
    }
} }
icons! {
    Job: "M3 7H16V20H3Z", "M3 3H16M3 1.8V4.2M16 1.8V4.2M20 7V20M18.8 7H21.2M18.8 20H21.2", "";
    Open: "M3 19V5H9L11 7.5H19V10M3 19L6.5 10H22L19 19Z", "", "";
    Save: "M4 4H17L20 7V20H4Z M8 4V9H15V4", "M7 20V13H17V20", "";
    ImportVector: "M4 14V20H20V14", "M12 3V14M8 10.5L12 14.5L16 10.5", "";
    ImportImage: "M3 5H21V19H3Z", "M3 17L9 11L13 15L16 12L21 17", "M16 7.2H18.6V9.8H16Z";
    ImportModel: "M12 3L20 7.5V16.5L12 21L4 16.5V7.5Z", "M4 7.5L12 12L20 7.5M12 12V21", "";
    Circle: "M21 12A9 9 0 1 1 3 12A9 9 0 1 1 21 12Z", "", "M11 11H13V13H11Z";
    Ellipse: "M22 12A10 6 0 1 1 2 12A10 6 0 1 1 22 12Z", "", "";
    Rect: "M3 6H21V18H3Z", "", "";
    Polygon: "M7 4H17L22 12L17 20H7L2 12Z", "", "";
    Star: "M12 2.5L14.8 8.9L21.7 9.6L16.5 14.2L18 21L12 17.4L6 21L7.5 14.2L2.3 9.6L9.2 8.9Z", "", "";
    Line: "M3 18L9 6L14 16L21 5", "", "M2 17H4V19H2ZM8 5H10V7H8ZM13 15H15V17H13ZM20 4H22V6H20Z";
    Arc: "M3 19A17 17 0 0 1 20 5", "", "M2 18H4V20H2ZM19 4H21V6H19Z";
    Curve: "M3 16C7 2 12 4 12 12C12 20 17 22 21 8", "", "";
    Text: "M5 4H19M12 4V20M8.5 20H15.5M5 4V7M19 4V7", "", "";
    Measure: "M3 9V15M21 9V15M3 12H21", "M6 9.5L3.5 12L6 14.5M18 9.5L20.5 12L18 14.5", "";
    Move: "M12 3V21M3 12H21", "M9.5 5.5L12 3L14.5 5.5M9.5 18.5L12 21L14.5 18.5M5.5 9.5L3 12L5.5 14.5M18.5 9.5L21 12L18.5 14.5", "";
    Size: "M3 10H14V21H3Z", "M3 3H21V21M11 13L20 4M15 4H20V9", "";
    Rotate: "M8 11H16V19H8Z", "M4 12A8.5 8.5 0 0 1 18 5.5M18.5 1.5V6H14", "";
    Mirror: "M9 6V18H3Z", "M15 6V18H21ZM12 3V5M12 8V10M12 13V15M12 18V20", "";
    Align: "M6 7H18V11H6ZM9 14H15V18H9Z", "M12 2V22", "";
    Select: "M6 3V19L10.2 15L13 21L15.6 19.8L12.9 14H18.5Z", "", "";
    Nodes: "M4 19C5 9 11 5 20 5", "M4 19V8", "M2.7 17.7H5.3V20.3H2.7ZM18.7 3.7H21.3V6.3H18.7ZM2.7 5.7H5.3V8.3H2.7Z";
    Weld: "M4 4H15V9H20V20H9V15H4Z", "", "";
    Subtract: "M4 4H15V9H9V15H4Z", "M9 9H20V20H9Z", "";
    Overlap: "M4 4H15V15H4ZM9 9H20V20H9Z", "", "M9 9H15V15H9Z";
    Join: "M3 17L10 12M14 12L21 7", "M10 12H14", "M9 11H11V13H9ZM13 11H15V13H13Z";
    Close: "M16 19H5V5H19V13", "M19 13L16 19", "";
    Fillet: "M4 20V13A9 9 0 0 1 13 4H20", "M4 9V4H9", "";
    Check: "M4 5H15V13M4 5V17H11", "M12 17L15.5 20.5L21.5 13.5", "";
    Offset: "M8 8H16V16H8Z", "M4 4H20V20H4Z", "";
    Array: "M3 13H11V21H3Z", "M3 3H11V10.5H3ZM13.5 3H21V10.5H13.5ZM13.5 13H21V21H13.5Z", "";
    Ring: "M9.5 2H14.5V7H9.5Z", "M17 9.5H22V14.5H17ZM9.5 17H14.5V22H9.5ZM2 9.5H7V14.5H2Z", "";
    Nest: "M3 3H21V21H3Z", "M5.5 18.5V5.5H9V15H14V18.5ZM18.5 5.5V14.5H15.5V9H12V5.5Z", "";
    Inlay: "M3 14V20H21V14H17L15 17H9L7 14Z", "M7 4H17L15 9H9Z", "";
    Dome: "M3 18H21", "M4 18C4 4 20 4 20 18", "";
    Bevel: "M3 18H21", "M4 18L12 6L20 18", "";
    Flat: "M3 18H21", "M6 18V9H18V18", "";
    Relief: "M3 20H21V16C17 16 17 7 12 7C7 7 7 16 3 16Z", "", "";
    ExportModel: "M10 6L16 9.4V16.2L10 19.6L4 16.2V9.4Z", "M14 5H21M18 2L21 5L18 8", "";
    Profile: "M8 8H16V16H8Z", "M12 3H20.5V20.5H3.5V3H9M9 1L11.5 3L9 5", "";
    Pocket: "M3 3H21V21H3Z", "M6.5 6.5H17.5V17.5H9.5V9.5H14.5V14.5H12", "";
    VCarve: "M2 7H7L12 18L17 7H22", "M12 2V14", "";
    Engrave: "M3 20H21", "M14 4L19 9L10 17L5.5 17.5L6 13Z", "";
    Drill: "M3 14H9V21H3ZM15 14H21V21H15Z", "M12 2V18M9.5 5L14.5 8M9.5 9L14.5 12", "";
    Rough: "M3 20V16H7V12H10V8H14V12H17V16H21V20Z", "", "";
    Finish: "M3 20V16C8 16 8 8 12 8C16 8 16 16 21 16V20Z", "M3 13C7 13 8 4.5 12 4.5C16 4.5 17 13 21 13", "";
    Tools: "M5 3V13L7 16L9 13V3ZM15 3V14C15 17 19 17 19 14V3Z", "M5 6L9 9M5 9.5L9 12.5", "";
    Edit: "M3 21L4 16L16 4L20 8L8 20Z", "M13.5 6.5L17.5 10.5", "";
    Copy: "M8 8H20V20H8Z", "M4 16V4H16", "";
    Delete: "M5 7H19L18 21H6ZM9 7V4H15V7", "M10 11V17M14 11V17", "";
    LoadTemplate: "M4 13V21H20V3H4V7", "M2 10H13M10 7L13 10L10 13", "";
    SaveTemplate: "M4 3H20V21H4Z", "M12 7V16M8.5 12.5L12 16L15.5 12.5", "";
    Sheet: "M5 3H15L19 7V21H5Z", "M8 10H16M8 13.5H16M8 17H13", "";
    Recalc: "M20 12A8 8 0 1 1 17 5.8", "M17.5 1.5V6.2H12.8", "";
    Play: "M3 5H21V19H3Z", "", "M10 8.5L16 12L10 15.5Z";
    Up: "M6 14L12 8L18 14", "", "";
    Down: "M6 10L12 16L18 10", "", "";
    Fit: "M3 8V3H8M16 3H21V8M21 16V21H16M8 21H3V16", "M8 8H16V16H8Z", "";
    ZoomSel: "M17 10.5A6.5 6.5 0 1 1 4 10.5A6.5 6.5 0 1 1 17 10.5ZM15.2 15.2L21 21", "M7.5 7.5H13.5V13.5H7.5Z", "";
    Grid: "M3 3H21V21H3Z", "M9 3V21M15 3V21M3 9H21M3 15H21", "";
    Snap: "M5 4V12A7 7 0 0 0 19 12V4H15V12A3 3 0 0 1 9 12V4Z", "M5 8H9M15 8H19", "";
    Paths: "M3 6H18A3 3 0 0 1 18 12H6A3 3 0 0 0 6 18H21", "", "";
    TileSide: "M3 4H21V20H3ZM12 4V20", "", "";
    TileStack: "M3 4H21V20H3ZM3 12H21", "", "";
    Top: "M4 4H20V20H4Z", "M8 8H16V16H8Z", "";
    Iso: "M12 3L20 7.5V16.5L12 21L4 16.5V7.5ZM4 7.5L12 12L20 7.5M12 12V21", "", "";
    DockLeft: "M3 4H21V20H3Z", "M9 4V20M17 9L14 12L17 15", "";
    DockRight: "M3 4H21V20H3Z", "M15 4V20M7 9L10 12L7 15", "";
    Layer: "M12 4L21 9L12 14L3 9Z", "M3 13L12 18L21 13", "";
    Plus: "M12 5V19M5 12H19", "", "";
}
type Lines = Vec<(Vec<[f32; 2]>, bool)>;
fn lines(d: &str) -> Lines {
    let mut v: Lines = vec![];
    if d.is_empty() { return v }
    kerf_core::kurbo::flatten(BezPath::from_svg(d).expect("icon path"), 0.05, |e| match e {
        PathEl::MoveTo(p) => v.push((vec![[p.x as f32, p.y as f32]], false)),
        PathEl::LineTo(p) => v.last_mut().unwrap().0.push([p.x as f32, p.y as f32]),
        PathEl::ClosePath => v.last_mut().unwrap().1 = true,
        _ => {}
    });
    v
}
/// Icons for things made of material sit on a piece of wood.
fn wooden(i: Icon) -> bool { matches!(i, Icon::Profile | Icon::Pocket | Icon::Drill | Icon::Engrave | Icon::VCarve | Icon::Rough | Icon::Finish | Icon::Inlay | Icon::Dome | Icon::Bevel | Icon::Flat | Icon::Relief | Icon::ExportModel | Icon::ImportModel) }
pub fn paint(p: &egui::Painter, icon: Icon, r: egui::Rect, enabled: bool) {
    thread_local! { static ART: RefCell<HashMap<Icon, [Lines; 3]>> = Default::default(); }
    let fade = |c: Color32| if enabled { c } else { c.gamma_multiply(0.35) };
    let wood = wooden(icon);
    let r = if wood {
        let d = r.width() * 0.09;
        let slab = r.expand(d * 0.6);
        p.rect_filled(slab.translate(vec2(0.0, d)), 2, fade(Color32::from_rgb(150, 104, 58)));
        p.rect_filled(slab, 2, fade(Color32::from_rgb(232, 196, 146)));
        r.shrink(r.width() * 0.07)
    } else { r };
    let k = r.width() / 24.0;
    ART.with_borrow_mut(|a| for (i, l) in a.entry(icon).or_insert_with(|| icon.art().map(lines)).iter().enumerate() {
        let c = fade(if i == 0 { if wood { Color32::from_rgb(84, 50, 22) } else { Color32::from_gray(64) } } else if wood { Color32::from_rgb(196, 42, 28) } else { Color32::from_rgb(30, 112, 214) });
        for (q, closed) in l {
            let v: Vec<_> = q.iter().map(|q| r.min + vec2(q[0], q[1]) * k).collect();
            p.add(if i == 2 { egui::Shape::convex_polygon(v, c, Stroke::NONE) } else if *closed { egui::Shape::closed_line(v, Stroke::new(1.5, c)) } else { egui::Shape::line(v, Stroke::new(1.5, c)) });
        }
    });
}
pub fn button(ui: &mut Ui, icon: Icon, tip: &str, on: bool, enabled: bool, size: f32) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), if enabled { Sense::click() } else { Sense::hover() });
    if on || enabled && resp.hovered() { ui.painter().rect(r, 2, if on { PICK } else { Color32::from_rgb(229, 241, 251) }, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside); }
    paint(ui.painter(), icon, r.shrink(size * 0.15), enabled);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, tip));
    resp.on_hover_text(tip)
}
/// A tab with its label turned to read downwards.
pub fn side_tab(ui: &mut Ui, label: &str, on: bool) -> bool {
    let c = if on { Color32::WHITE } else { TEXT };
    let g = ui.painter().layout_no_wrap(label.into(), egui::FontId::proportional(12.5), c);
    let (r, resp) = ui.allocate_exact_size(vec2(20.0, g.size().x + 16.0), Sense::click());
    ui.painter().rect_filled(r, 0, if on { TAB } else if resp.hovered() { PICK } else { Color32::from_gray(222) });
    let at = egui::pos2(r.center().x + g.size().y / 2.0, r.min.y + 8.0);
    ui.painter().add(egui::epaint::TextShape::new(at, g, c).with_angle(std::f32::consts::FRAC_PI_2));
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, label));
    resp.clicked()
}

/// The app mark: an amber cutter leaving a teal kerf.
pub fn app_icon() -> egui::IconData {
    let n = 64i32;
    let mut rgba = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n { for x in 0..n {
        let (u, v) = ((x as f32 + 0.5) / 32.0 - 1.0, (y as f32 + 0.5) / 32.0 - 1.0);
        let corner = (u.abs() - 0.72).max(0.0).hypot((v.abs() - 0.72).max(0.0)) < 0.26;
        let bit = u.abs() < 0.22 && v < -0.02 && v > -0.75 || v >= -0.02 && u.abs() < 0.22 - (v + 0.02) * 0.55 && v < 0.38;
        let kerf = v > 0.12 && v < 0.62 && (u.abs() - (0.62 - v) * 0.95).abs() < 0.09 || (v - 0.14).abs() < 0.06 && u.abs() > 0.45 && u.abs() < 0.85;
        let c = if !corner { [0, 0, 0, 0] } else if bit { [240, 168, 64, 255] } else if kerf { [94, 200, 190, 255] } else { [33, 38, 45, 255] };
        rgba.extend(c);
    } }
    egui::IconData { rgba, width: 64, height: 64 }
}
