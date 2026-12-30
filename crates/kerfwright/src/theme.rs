use eframe::egui::{self, Color32, Response, Sense, Stroke, Ui, vec2};
use kerf_core::kurbo::{BezPath, PathEl};
use std::{cell::RefCell, collections::HashMap};

/// Warnings that must stay readable on a light panel.
pub const AMBER: Color32 = Color32::from_rgb(176, 92, 0);
pub const TEAL: Color32 = Color32::from_rgb(0, 128, 122);
pub const ACCENT: Color32 = Color32::from_rgb(28, 104, 146);
pub const SELECT: Color32 = Color32::from_rgb(222, 28, 150);
/// Fill behind a chosen item.
pub const PICK: Color32 = Color32::from_rgb(196, 222, 236);
pub const BG: Color32 = Color32::from_rgb(222, 226, 230);
pub const PANEL: Color32 = Color32::from_rgb(241, 243, 245);
pub const BOARD: Color32 = Color32::WHITE;
pub const TEXT: Color32 = Color32::from_rgb(28, 34, 42);
pub const DIM: Color32 = Color32::from_rgb(92, 102, 114);
pub const LINE: Color32 = Color32::from_rgb(202, 208, 214);
pub const RED: Color32 = Color32::from_rgb(190, 32, 32);

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.global_style_mut(|s| {
        let v = &mut s.visuals;
        v.panel_fill = PANEL; v.window_fill = PANEL; v.extreme_bg_color = Color32::WHITE; v.faint_bg_color = Color32::from_rgb(232, 236, 239);
        v.override_text_color = Some(TEXT);
        v.weak_text_color = Some(DIM);
        v.selection.bg_fill = PICK; v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT;
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open, &mut v.widgets.noninteractive] { w.corner_radius = 2.into(); }
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(250, 251, 252); v.widgets.inactive.bg_fill = Color32::from_rgb(229, 234, 238); v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(176, 184, 192));
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(228, 239, 246); v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
        v.widgets.active.weak_bg_fill = PICK;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
        s.spacing.item_spacing = vec2(7.0, 5.0); s.spacing.button_padding = vec2(8.0, 3.0);
        for (k, f) in s.text_styles.iter_mut() { f.size = match k { egui::TextStyle::Heading => 16.0, egui::TextStyle::Small => 10.5, _ => 12.5 } }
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
pub fn paint(p: &egui::Painter, icon: Icon, r: egui::Rect, enabled: bool) {
    thread_local! { static ART: RefCell<HashMap<Icon, [Lines; 3]>> = Default::default(); }
    let k = r.width() / 24.0;
    let fade = |c: Color32| if enabled { c } else { c.gamma_multiply(0.35) };
    ART.with_borrow_mut(|a| for (i, l) in a.entry(icon).or_insert_with(|| icon.art().map(lines)).iter().enumerate() {
        let c = fade(if i == 0 { Color32::from_rgb(58, 70, 84) } else { Color32::from_rgb(214, 104, 26) });
        for (q, closed) in l {
            let v: Vec<_> = q.iter().map(|q| r.min + vec2(q[0], q[1]) * k).collect();
            p.add(if i == 2 { egui::Shape::convex_polygon(v, c, Stroke::NONE) } else if *closed { egui::Shape::closed_line(v, Stroke::new(1.5, c)) } else { egui::Shape::line(v, Stroke::new(1.5, c)) });
        }
    });
}
pub fn button(ui: &mut Ui, icon: Icon, tip: &str, on: bool, enabled: bool, size: f32) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), if enabled { Sense::click() } else { Sense::hover() });
    if on || enabled && resp.hovered() { ui.painter().rect(r, 2, if on { PICK } else { Color32::from_rgb(228, 239, 246) }, Stroke::new(1.0, ACCENT), egui::StrokeKind::Inside); }
    paint(ui.painter(), icon, r.shrink(size * 0.13), enabled);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, tip));
    resp.on_hover_text(tip)
}
/// A tab with its label turned to read downwards.
pub fn side_tab(ui: &mut Ui, label: &str, on: bool) -> bool {
    let c = if on { Color32::WHITE } else { TEXT };
    let g = ui.painter().layout_no_wrap(label.into(), egui::FontId::proportional(12.5), c);
    let (r, resp) = ui.allocate_exact_size(vec2(20.0, g.size().x + 16.0), Sense::click());
    ui.painter().rect_filled(r, 0, if on { Color32::from_rgb(48, 58, 70) } else if resp.hovered() { PICK } else { Color32::from_rgb(222, 227, 231) });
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
