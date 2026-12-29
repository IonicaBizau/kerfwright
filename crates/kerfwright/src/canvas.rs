use crate::{app::{App, Dialog, Stage}, theme::{self, Tool}};
use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, Sense, Shape, Stroke, StrokeKind, pos2, vec2};
use kerf_core::{cam::Kind, doc::make, geom, kurbo::{Affine, BezPath, PathEl, Point, Rect, Vec2}, text};

#[derive(Default, Clone)]
pub enum Drag { #[default] None, Move(Point), Marquee(Point), Scale { fixed: Point, last: Point }, Rotate { c: Point, last: f64 }, Node { id: u64, el: usize, part: usize }, Draw(Point) }

#[derive(Clone, Copy)]
struct Map { o: Pos2, z: f32 }
impl Map {
    fn to(&self, p: Point) -> Pos2 { pos2(self.o.x + p.x as f32 * self.z, self.o.y - p.y as f32 * self.z) }
    fn from(&self, p: Pos2) -> Point { Point::new(((p.x - self.o.x) / self.z) as f64, ((self.o.y - p.y) / self.z) as f64) }
}
/// Editable points of a path: (element, part, position). The last part of a curve is its end point.
fn nodes(p: &BezPath) -> Vec<(usize, usize, Point, bool)> {
    let mut v = vec![];
    for (i, e) in p.elements().iter().enumerate() { match *e {
        PathEl::MoveTo(a) | PathEl::LineTo(a) => v.push((i, 0, a, true)),
        PathEl::QuadTo(a, b) => { v.push((i, 0, a, false)); v.push((i, 1, b, true)) }
        PathEl::CurveTo(a, b, c) => { v.push((i, 0, a, false)); v.push((i, 1, b, false)); v.push((i, 2, c, true)) }
        PathEl::ClosePath => {}
    } }
    v
}
fn move_node(p: &mut BezPath, el: usize, part: usize, to: Point) {
    let old = nodes(p).iter().find(|n| n.0 == el && n.1 == part).map(|n| n.2);
    let end = nodes(p).iter().any(|n| n.0 == el && n.1 == part && n.3);
    let Some(old) = old else { return };
    let set = |e: &mut PathEl, k: usize| match (e, k) {
        (PathEl::MoveTo(a) | PathEl::LineTo(a) | PathEl::QuadTo(a, _) | PathEl::CurveTo(a, _, _), 0) => *a = to,
        (PathEl::QuadTo(_, a) | PathEl::CurveTo(_, a, _), 1) | (PathEl::CurveTo(_, _, a), 2) => *a = to,
        _ => {}
    };
    // A closed outline often repeats its start as the last end point; keep both together.
    let twins: Vec<(usize, usize)> = if end { nodes(p).iter().filter(|n| n.3 && n.2.distance(old) < 1e-6).map(|n| (n.0, n.1)).collect() } else { vec![(el, part)] };
    for (e, k) in twins { set(&mut p.elements_mut()[e], k) }
}
pub fn smooth(v: &[Point], closed: bool) -> BezPath {
    let n = v.len() as isize;
    let g = |i: isize| if closed { v[i.rem_euclid(n) as usize] } else { v[i.clamp(0, n - 1) as usize] };
    let mut p = BezPath::new();
    p.move_to(v[0]);
    for i in 0..if closed { n } else { n - 1 } { let (a, b, c, d) = (g(i - 1), g(i), g(i + 1), g(i + 2)); p.curve_to(b + (c - a) / 6.0, c - (d - b) / 6.0, c) }
    if closed { p.close_path() }
    p
}
fn segs(els: &[(u64, Vec<geom::Contour>)], id: u64) -> impl Iterator<Item = &geom::Contour> { els.iter().filter(move |e| e.0 == id).flat_map(|e| &e.1) }

impl App {
    pub fn canvas(&mut self, ui: &mut egui::Ui) {
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.canvas_centre = rect.center();
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0, theme::BG);
        let (w, h) = (self.doc.job.width, self.doc.job.height);
        if std::mem::take(&mut self.fit) {
            self.zoom = ((rect.width() - 90.0) / w as f32).min((rect.height() - 90.0) / h as f32).max(0.001);
            self.pan = vec2(-(w as f32) * self.zoom / 2.0, h as f32 * self.zoom / 2.0);
        }
        let hover = resp.hover_pos();
        if let Some(m) = hover {
            let (s, z) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let f = (s * 0.0025).exp() * z;
            if f != 1.0 { let k = (self.zoom * f).clamp(0.02, 400.0) / self.zoom; let c = m - rect.center() - self.pan; self.pan -= c * (k - 1.0); self.zoom *= k }
        }
        let space = ui.input(|i| i.key_down(Key::Space));
        let panning = resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) || space && resp.dragged_by(egui::PointerButton::Primary);
        if panning { self.pan += resp.drag_delta() }
        let m = Map { o: rect.center() + self.pan, z: self.zoom };

        // Stock, grid and origin
        let board = egui::Rect::from_two_pos(m.to(Point::ZERO), m.to(Point::new(w, h)));
        p.rect_filled(board, 0, theme::BOARD);
        let u = self.doc.job.units.scale();
        let step = [0.1, 0.5, 1.0, 5.0, 10.0, 50.0, 100.0, 500.0].iter().map(|s| s * u).find(|s| *s as f32 * m.z > 9.0).unwrap_or(1000.0 * u);
        for (n, vertical) in [(w, true), (h, false)] { for i in 1..(n / step).ceil() as i64 {
            let c = Color32::from_rgb(54, 61, 71).lerp_to_gamma(Color32::from_rgb(76, 85, 98), if i % 5 == 0 { 0.7 } else { 0.0 });
            let q = i as f64 * step;
            let (a, b) = if vertical { (Point::new(q, 0.0), Point::new(q, h)) } else { (Point::new(0.0, q), Point::new(w, q)) };
            p.line_segment([m.to(a), m.to(b)], Stroke::new(1.0, c));
        } }
        p.rect_stroke(board, 0, Stroke::new(1.5, theme::DIM), StrokeKind::Middle);
        let o = m.to(self.doc.job.origin_xy());
        p.line_segment([o, o + vec2(26.0, 0.0)], Stroke::new(2.0, theme::RED));
        p.line_segment([o, o - vec2(0.0, 26.0)], Stroke::new(2.0, theme::TEAL));
        p.circle_stroke(o, 4.0, Stroke::new(1.5, theme::AMBER));

        if self.stage == Stage::Relief { if let Some(t) = self.view.relief_image(ui.ctx(), &self.doc, self.rev) { p.image(t.id(), board, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); } }
        // Vectors
        self.contours();
        for s in &self.doc.shapes {
            let l = &self.doc.layers[s.layer];
            if !l.visible { continue }
            let on = self.sel.contains(&s.id);
            let c = if on { theme::AMBER } else { Color32::from_rgb(l.color[0], l.color[1], l.color[2]) };
            for q in segs(&self.cache.1, s.id) {
                let v: Vec<Pos2> = q.pts.iter().map(|a| m.to(*a)).collect();
                let st = Stroke::new(if on { 2.0 } else { 1.4 }, c);
                p.add(if q.closed { Shape::closed_line(v, st) } else { Shape::line(v, st) });
            }
        }
        if self.stage == Stage::Toolpaths {
            for t in self.doc.toolpaths.iter().filter(|t| t.visible && !t.stale) {
                let mut run = vec![];
                for a in t.moves.windows(2) {
                    let (s, e) = (m.to(Point::new(a[0].x, a[0].y)), m.to(Point::new(a[1].x, a[1].y)));
                    if a[1].kind == Kind::Rapid { if run.len() > 1 { p.add(Shape::line(std::mem::take(&mut run), Stroke::new(1.0, Color32::from_rgb(120, 170, 255)))); } run.clear(); p.line_segment([s, e], Stroke::new(0.7, Color32::from_rgba_unmultiplied(240, 110, 100, 90))); }
                    else { if run.is_empty() { run.push(s) } if run.last() != Some(&e) { run.push(e) } }
                }
                if run.len() > 1 { p.add(Shape::line(run, Stroke::new(1.0, Color32::from_rgb(120, 170, 255)))); }
            }
        }

        // Pointer
        let raw = hover.or(resp.interact_pointer_pos()).map(|q| m.from(q));
        let snap = self.snap;
        let grid = |q: Point| if snap && !ui.input(|i| i.modifiers.alt) { Point::new((q.x / step).round() * step, (q.y / step).round() * step) } else { q };
        let snapped = raw.map(grid);
        let shift = ui.input(|i| i.modifiers.shift);
        let reach = (7.0 / m.z) as f64;
        let handles = self.bounds().filter(|_| self.tool == Tool::Select).map(|b| {
            let c = [Point::new(b.x0, b.y0), Point::new(b.x1, b.y0), Point::new(b.x1, b.y1), Point::new(b.x0, b.y1)];
            (b, c, Point::new(b.center().x, b.y1 + (24.0 / m.z) as f64))
        });
        let start = ui.input(|i| i.pointer.press_origin()).map(|q| m.from(q));
        let blocked = self.dialog != Dialog::None || space;
        if resp.drag_started_by(egui::PointerButton::Primary) && !blocked {
            if let Some(s) = start {
                self.drag = match self.tool {
                    Tool::Select => {
                        let near = |q: Point| q.distance(s) < reach * 1.3;
                        if let Some((b, _, r)) = handles.filter(|h| near(h.2)) { let c = b.center(); let _ = r; Drag::Rotate { c, last: (s - c).atan2() } }
                        else if let Some((_, c, _)) = handles.filter(|h| h.1.iter().any(|q| near(*q))) { let i = c.iter().position(|q| near(*q)).unwrap(); Drag::Scale { fixed: c[(i + 2) % 4], last: c[i] } }
                        else if let Some(id) = self.hit(s, reach) { if !self.sel.contains(&id) { if !shift { self.sel.clear() } self.sel.push(id) } Drag::Move(s) }
                        else { Drag::Marquee(s) }
                    }
                    Tool::Nodes => self.sel.iter().filter_map(|id| self.doc.shape(*id)).flat_map(|x| nodes(&x.path).into_iter().map(move |n| (x.id, n)))
                        .filter(|(_, n)| n.2.distance(s) < reach * 1.3).min_by(|a, b| a.1.2.distance(s).total_cmp(&b.1.2.distance(s))).map_or(Drag::None, |(id, n)| Drag::Node { id, el: n.0, part: n.1 }),
                    Tool::Rect | Tool::Ellipse | Tool::Polygon | Tool::Star => Drag::Draw(grid(s)),
                    _ => Drag::None,
                };
            }
        }
        if let (Some(q), Some(g), true) = (raw, snapped, resp.dragged_by(egui::PointerButton::Primary)) {
            match self.drag.clone() {
                Drag::Move(last) => { let mut d = q - last; if self.snap && !ui.input(|i| i.modifiers.alt) { if let Some(b) = self.bounds() { let a = b.origin() + d; d = grid(a) - b.origin() } } if d.hypot() > 1e-9 { self.transform(Affine::translate(d)); self.drag = Drag::Move(last + d) } }
                Drag::Scale { fixed, last } => {
                    let f = |a: f64, b: f64| if b.abs() < 1e-6 { 1.0 } else { a / b };
                    let (mut x, mut y) = (f(g.x - fixed.x, last.x - fixed.x), f(g.y - fixed.y, last.y - fixed.y));
                    if !shift { let k = if (last.x - fixed.x).abs() > (last.y - fixed.y).abs() { x } else { y }; x = k; y = k }
                    let small = |s: f64, e: f64| s <= 0.0 || e.abs() > 1e-6 && (e * s).abs() < 0.05;
                    if !small(x, last.x - fixed.x) && !small(y, last.y - fixed.y) && (x != 1.0 || y != 1.0) {
                        let v = fixed.to_vec2();
                        self.transform(Affine::translate(v) * Affine::scale_non_uniform(x, y) * Affine::translate(-v));
                        self.drag = Drag::Scale { fixed, last: Point::new(fixed.x + (last.x - fixed.x) * x, fixed.y + (last.y - fixed.y) * y) };
                    }
                }
                Drag::Rotate { c, last } => {
                    let mut a = (q - c).atan2();
                    if shift { let k = 15f64.to_radians(); a = last + ((a - last) / k).round() * k }
                    if a != last { self.transform(Affine::rotate_about(a - last, c)); self.drag = Drag::Rotate { c, last: a } }
                }
                Drag::Node { id, el, part } => { if let Some(s) = self.doc.shape_mut(id) { move_node(&mut s.path, el, part, g); s.text = None; self.touch(true) } }
                _ => {}
            }
        }
        let shape = |a: Point, b: Point| -> Option<BezPath> {
            let mut b = b;
            if shift { let d = (b.x - a.x).abs().max((b.y - a.y).abs()); b = Point::new(a.x + d * (b.x - a.x).signum(), a.y + d * (b.y - a.y).signum()) }
            let r = Rect::from_points(a, b);
            if a.distance(b) < 0.05 { return None }
            match self.tool {
                Tool::Rect if r.width() > 0.0 && r.height() > 0.0 => Some(make::rect(r, self.corner.min(r.width() / 2.0).min(r.height() / 2.0))),
                Tool::Ellipse if r.width() > 0.0 && r.height() > 0.0 => Some(make::ellipse(r)),
                Tool::Polygon => Some(make::star(a, a.distance(b), self.sides, 1.0)),
                Tool::Star => Some(make::star(a, a.distance(b), self.sides, self.inner.min(0.99))),
                _ => None,
            }
        };
        let ghost = |path: &BezPath| for c in geom::flatten(path, 0.05) { let v: Vec<Pos2> = c.pts.iter().map(|a| m.to(*a)).collect(); p.add(if c.closed { Shape::closed_line(v, Stroke::new(1.5, theme::AMBER)) } else { Shape::line(v, Stroke::new(1.5, theme::AMBER)) }); };
        let mut made = None;
        if let (Drag::Draw(a), Some(g)) = (&self.drag, snapped) {
            if let Some(b) = shape(*a, g) {
                ghost(&b);
                p.text(m.to(g) + vec2(14.0, 14.0), Align2::LEFT_TOP, format!("{:.2} x {:.2}", (g.x - a.x).abs() / u, (g.y - a.y).abs() / u), FontId::monospace(12.0), theme::TEXT);
                if resp.drag_stopped() { made = Some(b) }
            }
        }
        if let Some(b) = made { let n = match self.tool { Tool::Rect => "Rectangle", Tool::Ellipse => "Ellipse", Tool::Polygon => "Polygon", _ => "Star" }; self.sel = vec![self.doc.add(n, b, self.layer)]; self.touch(true) }
        if let (Drag::Marquee(a), Some(q)) = (&self.drag, raw) {
            let r = Rect::from_points(*a, q);
            let v = egui::Rect::from_two_pos(m.to(*a), m.to(q));
            p.rect_filled(v, 0, Color32::from_rgba_unmultiplied(240, 168, 64, 25));
            p.rect_stroke(v, 0, Stroke::new(1.0, theme::AMBER), StrokeKind::Middle);
            if resp.drag_stopped() {
                // Dragging left picks anything touched; dragging right needs full enclosure.
                let touch = q.x < a.x;
                let hit: Vec<u64> = self.doc.shapes.iter().filter(|s| self.usable(s.layer) && { let b = s.bounds(); if touch { b.x0 <= r.x1 && b.x1 >= r.x0 && b.y0 <= r.y1 && b.y1 >= r.y0 } else { b.x0 >= r.x0 && b.x1 <= r.x1 && b.y0 >= r.y0 && b.y1 <= r.y1 } }).map(|s| s.id).collect();
                if !shift { self.sel.clear() }
                for i in hit { if !self.sel.contains(&i) { self.sel.push(i) } }
            }
        }
        if resp.drag_stopped() { self.drag = Drag::None }

        // Clicks
        if resp.clicked() && !blocked { if let (Some(q), Some(g)) = (raw, snapped) { match self.tool {
            Tool::Select | Tool::Nodes => { let h = self.hit(q, reach); match h { Some(i) if shift => if let Some(k) = self.sel.iter().position(|s| *s == i) { self.sel.remove(k); } else { self.sel.push(i) }, Some(i) => self.sel = vec![i], None if !shift => self.sel.clear(), _ => {} } }
            Tool::Line | Tool::Curve => { if self.draft.len() > 2 && self.draft[0].distance(q) < reach * 1.5 { self.finish_draft(true) } else if self.draft.last().is_none_or(|l| l.distance(g) > 1e-6) { self.draft.push(g) } }
            Tool::Text => { let mut t = self.text.clone(); t.placement = Affine::translate(g.to_vec2()).as_coeffs(); match text::outline(&t) { Ok(b) if !b.is_empty() => { let i = self.doc.add("Text", b, self.layer); self.doc.shape_mut(i).unwrap().text = Some(t); self.sel = vec![i]; self.tool = Tool::Select; self.touch(true) } Ok(_) => self.fail("Type some text in the panel first."), Err(e) => self.fail(e) } }
            _ => {}
        } } }
        if !self.draft.is_empty() {
            if resp.double_clicked() || ui.input(|i| i.key_pressed(Key::Enter)) { self.finish_draft(false) }
            else if ui.input(|i| i.key_pressed(Key::Escape)) { self.draft.clear() }
            else if let Some(g) = snapped { let mut v = self.draft.clone(); v.push(g); ghost(&if self.tool == Tool::Curve { smooth(&v, false) } else { geom::to_path(&[geom::Contour { pts: v, closed: false }]) }); }
            for q in &self.draft { p.circle_filled(m.to(*q), 3.5, theme::AMBER); }
        } else if resp.hovered() && ui.input(|i| i.key_pressed(Key::Escape)) { self.sel.clear(); self.tool = Tool::Select }

        // Handles
        if let Some((_, c, r)) = self.bounds().filter(|_| self.tool == Tool::Select).map(|b| (b, [Point::new(b.x0, b.y0), Point::new(b.x1, b.y0), Point::new(b.x1, b.y1), Point::new(b.x0, b.y1)], Point::new(b.center().x, b.y1))) {
            p.rect_stroke(egui::Rect::from_two_pos(m.to(c[0]), m.to(c[2])), 0, Stroke::new(1.0, Color32::from_rgba_unmultiplied(240, 168, 64, 110)), StrokeKind::Middle);
            for q in c { p.rect_filled(egui::Rect::from_center_size(m.to(q), vec2(8.0, 8.0)), 2, theme::AMBER); }
            let t = m.to(r) - vec2(0.0, 24.0);
            p.line_segment([m.to(r), t], Stroke::new(1.0, theme::AMBER));
            p.circle_filled(t, 5.0, theme::AMBER);
        }
        if self.tool == Tool::Nodes { for s in self.doc.shapes.iter().filter(|s| self.sel.contains(&s.id)) { for (_, _, q, end) in nodes(&s.path) { if end { p.rect_filled(egui::Rect::from_center_size(m.to(q), vec2(7.0, 7.0)), 1, theme::AMBER); } else { p.circle_stroke(m.to(q), 3.0, Stroke::new(1.2, theme::TEAL)); } } } }
        if let Some(q) = raw { let o = self.doc.job.origin_xy(); p.text(rect.right_bottom() - vec2(10.0, 8.0), Align2::RIGHT_BOTTOM, format!("X {:.2}  Y {:.2} {}", (q.x - o.x) / u, (q.y - o.y) / u, self.doc.job.units.label()), FontId::monospace(12.0), theme::DIM); }
        if self.doc.shapes.is_empty() && self.draft.is_empty() && self.stage == Stage::Draw { p.text(rect.center_top() + vec2(0.0, 14.0), Align2::CENTER_TOP, "Draw a shape, add one from the library, or import a file", FontId::proportional(14.0), theme::DIM); }
    }
    fn usable(&self, l: usize) -> bool { let l = &self.doc.layers[l]; l.visible && !l.locked }
    /// Topmost shape at a point: outlines first, then the smallest filled shape around it.
    fn hit(&mut self, q: Point, reach: f64) -> Option<u64> {
        self.contours();
        let ok: Vec<u64> = self.doc.shapes.iter().rev().filter(|s| self.usable(s.layer) && s.bounds().inflate(reach, reach).contains(q)).map(|s| s.id).collect();
        let line = ok.iter().filter_map(|i| { let v: Vec<_> = segs(&self.cache.1, *i).cloned().collect(); let d = geom::Walls::new(&v).dist(q); (d < reach).then_some((*i, d)) }).min_by(|a, b| a.1.total_cmp(&b.1));
        line.map(|l| l.0).or_else(|| ok.into_iter().filter(|i| { let v: Vec<_> = segs(&self.cache.1, *i).cloned().collect(); geom::inside(&geom::region(&v), q) }).min_by(|a, b| { let s = |i: &u64| self.doc.shape(*i).map_or(0.0, |s| s.bounds().area()); s(a).total_cmp(&s(b)) }))
    }
    fn finish_draft(&mut self, closed: bool) {
        let v = std::mem::take(&mut self.draft);
        if v.len() < 2 { return }
        let (n, b) = if self.tool == Tool::Curve { ("Curve", smooth(&v, closed)) } else { ("Polyline", geom::to_path(&[geom::Contour { pts: v, closed }])) };
        self.sel = vec![self.doc.add(n, b, self.layer)];
        self.touch(true);
    }
    pub fn nudge_to(&mut self, d: Vec2) { self.transform(Affine::translate(d)) }
}
