use eframe::egui::{self, Color32, Painter, Pos2, Rect, Stroke, pos2, vec2};
pub const AMBER: Color32 = Color32::from_rgb(240, 168, 64);
pub const TEAL: Color32 = Color32::from_rgb(94, 200, 190);
pub const BG: Color32 = Color32::from_rgb(24, 28, 33);
pub const PANEL: Color32 = Color32::from_rgb(33, 38, 45);
pub const BOARD: Color32 = Color32::from_rgb(43, 49, 57);
pub const TEXT: Color32 = Color32::from_rgb(220, 226, 232);
pub const DIM: Color32 = Color32::from_rgb(150, 160, 172);
pub const RED: Color32 = Color32::from_rgb(240, 110, 100);

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|s| {
        let v = &mut s.visuals;
        v.panel_fill = PANEL; v.window_fill = PANEL; v.extreme_bg_color = BG; v.faint_bg_color = BOARD;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = Color32::from_rgb(122, 82, 26); v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = AMBER;
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(52, 59, 69); v.widgets.inactive.bg_fill = Color32::from_rgb(52, 59, 69);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(66, 75, 87); v.widgets.hovered.bg_stroke = Stroke::new(1.0, AMBER);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(122, 82, 26);
        s.spacing.item_spacing = vec2(8.0, 6.0); s.spacing.button_padding = vec2(9.0, 5.0);
    });
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool { Select, Nodes, Rect, Ellipse, Polygon, Star, Line, Curve, Text }
impl Tool {
    pub const ALL: [(Tool, &'static str, egui::Key); 9] = [(Tool::Select, "Select, move and resize", egui::Key::V), (Tool::Nodes, "Edit nodes", egui::Key::N), (Tool::Rect, "Rectangle", egui::Key::R), (Tool::Ellipse, "Ellipse (hold Shift for a circle)", egui::Key::E),
        (Tool::Polygon, "Polygon", egui::Key::G), (Tool::Star, "Star", egui::Key::S), (Tool::Line, "Polyline", egui::Key::L), (Tool::Curve, "Smooth curve", egui::Key::C), (Tool::Text, "Text", egui::Key::T)];
    pub fn icon(self, p: &Painter, r: Rect, c: Color32) {
        let s = Stroke::new(1.8, c);
        let m = r.center();
        let k = r.width() * 0.32;
        let at = |x: f32, y: f32| pos2(m.x + x * k, m.y - y * k);
        let line = |v: Vec<Pos2>, closed: bool| { p.add(if closed { egui::Shape::closed_line(v, s) } else { egui::Shape::line(v, s) }); };
        let star = |n: usize, inner: f32| (0..n * 2).map(|i| { let a = std::f32::consts::PI * i as f32 / n as f32; let q = if i % 2 == 1 { inner } else { 1.05 }; at(q * a.sin(), q * a.cos()) }).collect::<Vec<_>>();
        match self {
            Tool::Select => { line(vec![at(-0.6, 1.0), at(-0.6, -0.7), at(-0.15, -0.3), at(0.75, -0.25)], true); line(vec![at(0.05, -0.35), at(0.4, -1.0)], false) }
            Tool::Nodes => { line(vec![at(-0.8, -0.7), at(-0.2, 0.7), at(0.8, 0.2)], false); for q in [at(-0.8, -0.7), at(-0.2, 0.7), at(0.8, 0.2)] { p.rect_filled(Rect::from_center_size(q, vec2(5.0, 5.0)), 1, c); } }
            Tool::Rect => { p.rect_stroke(Rect::from_center_size(m, vec2(k * 2.1, k * 1.5)), 1, s, egui::StrokeKind::Middle); }
            Tool::Ellipse => { p.add(egui::Shape::ellipse_stroke(m, vec2(k * 1.1, k * 0.8), s)); }
            Tool::Polygon => line((0..6).map(|i| { let a = std::f32::consts::TAU * i as f32 / 6.0; at(a.cos(), a.sin()) }).collect(), true),
            Tool::Star => line(star(5, 0.45), true),
            Tool::Line => line(vec![at(-1.0, -0.7), at(-0.3, 0.6), at(0.3, -0.4), at(1.0, 0.8)], false),
            Tool::Curve => line((0..=20).map(|i| { let x = i as f32 / 10.0 - 1.0; at(x, (x * 3.1).sin() * 0.7) }).collect(), false),
            Tool::Text => { line(vec![at(-0.8, 0.9), at(0.8, 0.9)], false); line(vec![at(0.0, 0.9), at(0.0, -0.9)], false); line(vec![at(-0.35, -0.9), at(0.35, -0.9)], false) }
        }
    }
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
