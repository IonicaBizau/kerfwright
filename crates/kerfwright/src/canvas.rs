use crate::{app::App, theme::{self, Icon, Tool}};
use eframe::egui::{self, Align2, Color32, FontId, Key, Pos2, Sense, Shape, Stroke, StrokeKind, pos2, vec2};
use kerf_core::{cam::Kind, doc::make, geom, kurbo::{Affine, Arc, BezPath, CubicBez, Line, ParamCurve, ParamCurveNearest, PathEl, PathSeg, Point, QuadBez, Rect, Vec2}, text};

#[derive(Default, Clone)]
pub enum Drag { #[default] None, Move(Point), Marquee(Point), /// `axis` is 1 for X only, 2 for Y only and 0 for both.
    Scale { fixed: Point, last: Point, axis: u8 }, Rotate { c: Point, last: f64 }, Node { id: u64, el: usize, part: usize }, Draw(Point) }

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
/// A place on a vector: a point, or part way along the piece that ends at an element.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot { Node(usize), Span(usize, f64) }
/// The pieces of a path: the element each one ends at, where it starts, and the element that drew it.
fn spans(p: &BezPath) -> Vec<(usize, PathSeg)> {
    let (mut at, mut start, mut v) = (Point::ZERO, Point::ZERO, vec![]);
    for (i, e) in p.elements().iter().enumerate() {
        let s = match *e { PathEl::MoveTo(a) => { at = a; start = a; continue } PathEl::LineTo(a) => PathSeg::Line(Line::new(at, a)), PathEl::QuadTo(a, b) => PathSeg::Quad(QuadBez::new(at, a, b)), PathEl::CurveTo(a, b, c) => PathSeg::Cubic(CubicBez::new(at, a, b, c)), PathEl::ClosePath => PathSeg::Line(Line::new(at, start)) };
        at = s.end();
        v.push((i, s));
    }
    v
}
fn drawn(s: PathSeg) -> PathEl { match s { PathSeg::Line(l) => PathEl::LineTo(l.p1), PathSeg::Quad(q) => PathEl::QuadTo(q.p1, q.p2), PathSeg::Cubic(c) => PathEl::CurveTo(c.p1, c.p2, c.p3) } }
pub fn spot(p: &BezPath, q: Point, reach: f64) -> Option<Spot> {
    if let Some(n) = nodes(p).into_iter().filter(|n| n.3 && n.2.distance(q) < reach).min_by(|a, b| a.2.distance(q).total_cmp(&b.2.distance(q))) { return Some(Spot::Node(n.0)) }
    spans(p).into_iter().map(|(i, s)| { let n = s.nearest(q, 1e-3); (n.distance_sq, i, n.t) }).filter(|n| n.0 < reach * reach).min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| Spot::Span(n.1, n.2))
}
/// Splits the piece ending at element `el`. The outline keeps its shape.
pub fn insert_node(p: &mut BezPath, el: usize, t: f64) -> bool {
    let Some((_, s)) = spans(p).into_iter().find(|s| s.0 == el) else { return false };
    let t = t.clamp(0.01, 0.99);
    let mut v = p.elements().to_vec();
    v.insert(el, drawn(s.subsegment(0.0..t)));
    // The closing line needs no second half: closing draws it.
    if v[el + 1] != PathEl::ClosePath { v[el + 1] = drawn(s.subsegment(t..1.0)) }
    *p = BezPath::from_vec(v);
    true
}
/// Removes the point at the end of element `el`, joining its neighbours. Refuses to leave fewer than two points.
pub fn delete_node(p: &mut BezPath, el: usize) -> bool {
    let mut v = p.elements().to_vec();
    let first = (0..=el).rev().find(|i| matches!(v[*i], PathEl::MoveTo(_))).unwrap_or(0);
    let end = (first + 1..v.len()).find(|i| matches!(v[*i], PathEl::MoveTo(_))).unwrap_or(v.len());
    let closed = v[end - 1] == PathEl::ClosePath;
    let last = if closed { end - 2 } else { end - 1 };
    let tip = |e: PathEl| match e { PathEl::MoveTo(a) | PathEl::LineTo(a) | PathEl::QuadTo(_, a) | PathEl::CurveTo(_, _, a) => a, PathEl::ClosePath => Point::ZERO };
    // Closed outlines often draw back to their first point, which is then one point stored twice.
    let twin = closed && last > first && tip(v[first]).distance(tip(v[last])) < 1e-6;
    if last - first + 1 - (twin as usize) < 3 { return false }
    // Pulls element `b` back to start where `a` started, keeping the outer curve handles.
    let merge = |a: PathEl, b: PathEl| match (a, b) {
        (PathEl::CurveTo(h, _, _), PathEl::CurveTo(_, k, e)) => PathEl::CurveTo(h, k, e),
        (_, b) => PathEl::LineTo(tip(b)),
    };
    if el == first || twin && el == last {
        let new = tip(v[first + 1]);
        if twin { v[last] = merge(v[last], v[first + 1]) }
        v[first] = PathEl::MoveTo(new);
        v.remove(first + 1);
    } else if el == last { v.remove(el); } else { v[el] = merge(v[el], v[el + 1]); v.remove(el + 1); }
    *p = BezPath::from_vec(v);
    true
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
/// Arc from `a` to `b` through `c`.
pub fn arc3(a: Point, b: Point, c: Point) -> Option<BezPath> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-9 { return None }
    let q = |p: Point| p.x * p.x + p.y * p.y;
    let o = Point::new((q(a) * (b.y - c.y) + q(b) * (c.y - a.y) + q(c) * (a.y - b.y)) / d, (q(a) * (c.x - b.x) + q(b) * (a.x - c.x) + q(c) * (b.x - a.x)) / d);
    let t = std::f64::consts::TAU;
    let s = (a - o).atan2();
    let (e, m) = (((b - o).atan2() - s).rem_euclid(t), ((c - o).atan2() - s).rem_euclid(t));
    let r = a.distance(o);
    let mut p = BezPath::new();
    p.move_to(a);
    p.extend(Arc::new(o, (r, r), s, if m < e { e } else { e - t }, 0.0).append_iter(0.01));
    Some(p)
}
/// Sizing handles as (place, fixed place, axis), and the rotation handles outside the corners.
fn grips(b: Rect, zoom: f32) -> (Vec<(Point, Point, u8)>, [Point; 4]) {
    let (c, far) = (b.center(), (15.0 / zoom) as f64);
    let (p, turn) = ([Point::new(b.x0, b.y0), Point::new(b.x1, b.y0), Point::new(b.x1, b.y1), Point::new(b.x0, b.y1)], [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]);
    let mut v: Vec<_> = (0..4).map(|i| (p[i], p[(i + 2) % 4], 0)).collect();
    // Side handles stretch one way. They would crowd a small shape.
    let room = (45.0 / zoom) as f64;
    if b.width() > room && b.height() > 1e-6 { v.extend([(Point::new(c.x, b.y0), Point::new(c.x, b.y1), 2), (Point::new(c.x, b.y1), Point::new(c.x, b.y0), 2)]) }
    if b.height() > room && b.width() > 1e-6 { v.extend([(Point::new(b.x0, c.y), Point::new(b.x1, c.y), 1), (Point::new(b.x1, c.y), Point::new(b.x0, c.y), 1)]) }
    (v, [0, 1, 2, 3].map(|i| p[i] + Vec2::new(turn[i].0, turn[i].1) * far))
}
fn segs(els: &[(u64, Vec<geom::Contour>)], id: u64) -> impl Iterator<Item = &geom::Contour> { els.iter().filter(move |e| e.0 == id).flat_map(|e| &e.1) }

impl App {
    pub fn canvas(&mut self, ui: &mut egui::Ui) {
        let (full, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let rect = egui::Rect::from_min_max(full.min + vec2(20.0, 20.0), full.max);
        let resp = ui.interact(rect, ui.scope_id().with("drawing"), Sense::click_and_drag());
        self.canvas_centre = rect.center();
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 0, theme::BG);
        let (w, h) = (self.doc.job.width, self.doc.job.height);
        if std::mem::take(&mut self.fit) {
            self.zoom = ((rect.width() - 90.0) / w as f32).min((rect.height() - 90.0) / h as f32).max(0.001);
            self.pan = vec2(-(w as f32) * self.zoom / 2.0, h as f32 * self.zoom / 2.0);
        }
        if let Some(b) = self.zoom_to.take() {
            self.zoom = ((rect.width() * 0.7) / b.width().max(0.5) as f32).min((rect.height() * 0.7) / b.height().max(0.5) as f32).clamp(0.02, 400.0);
            self.pan = vec2(-b.center().x as f32, b.center().y as f32) * self.zoom;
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
        if self.show_grid { for (n, vertical) in [(w, true), (h, false)] { for i in 1..(n / step).ceil() as i64 {
            let c = if i % 5 == 0 { Color32::from_gray(222) } else { Color32::from_gray(241) };
            let q = i as f64 * step;
            let (a, b) = if vertical { (Point::new(q, 0.0), Point::new(q, h)) } else { (Point::new(0.0, q), Point::new(w, q)) };
            p.line_segment([m.to(a), m.to(b)], Stroke::new(1.0, c));
        } } }
        let guide = Stroke::new(1.0, Color32::from_gray(200));
        let zero = m.to(self.doc.job.origin_xy());
        p.line_segment([pos2(zero.x, rect.min.y), pos2(zero.x, rect.max.y)], guide);
        p.line_segment([pos2(rect.min.x, zero.y), pos2(rect.max.x, zero.y)], guide);
        p.rect_stroke(board, 0, Stroke::new(1.0, Color32::BLACK), StrokeKind::Middle);
        p.line_segment([board.right_top(), board.right_bottom()], Stroke::new(2.0, Color32::BLACK));
        let o = m.to(self.doc.job.origin_xy());
        p.line_segment([o, o + vec2(26.0, 0.0)], Stroke::new(2.0, theme::RED));
        p.line_segment([o, o - vec2(0.0, 26.0)], Stroke::new(2.0, theme::TEAL));
        p.circle_stroke(o, 4.0, Stroke::new(1.5, theme::SELECT));

        if !self.doc.relief.parts.is_empty() { if let Some(t) = self.view.relief_image(ui.ctx(), &self.doc, self.rev) { p.image(t.id(), board, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); } }
        // Vectors
        self.contours();
        for s in &self.doc.shapes {
            let l = &self.doc.layers[s.layer];
            if !l.visible { continue }
            let on = self.sel.contains(&s.id);
            let c = if on { theme::SELECT } else { Color32::from_rgb(l.color[0], l.color[1], l.color[2]) };
            for q in segs(&self.cache.1, s.id) {
                let v: Vec<Pos2> = q.pts.iter().map(|a| m.to(*a)).collect();
                let st = Stroke::new(if on { 1.5 } else { 1.2 }, c);
                if on { let mut v = v; if q.closed { v.push(v[0]) } p.extend(Shape::dashed_line(&v, st, 5.0, 3.0)); continue }
                p.add(if q.closed { Shape::closed_line(v, st) } else { Shape::line(v, st) });
            }
        }
        if self.show_paths {
            for (i, t) in self.doc.toolpaths.iter().enumerate().filter(|(_, t)| t.visible && !t.stale) {
                let chosen = self.chosen == Some(i);
                let st = Stroke::new(1.0, if chosen { Color32::from_rgb(20, 60, 220) } else { Color32::from_rgb(178, 118, 112) });
                let (mut run, mut starts, mut gone) = (vec![], vec![], 0.0f32);
                let (mut heads, mut taken) = (vec![], std::collections::HashSet::new());
                for a in t.moves.windows(2) {
                    let (s, e) = (m.to(Point::new(a[0].x, a[0].y)), m.to(Point::new(a[1].x, a[1].y)));
                    if a[1].kind == Kind::Rapid { if run.len() > 1 { p.add(Shape::line(std::mem::take(&mut run), st)); } run.clear(); p.line_segment([s, e], Stroke::new(0.7, Color32::from_rgba_unmultiplied(200, 40, 40, 90))); continue }
                    if a[0].kind == Kind::Rapid && chosen { starts.push(s); gone = 0.0 }
                    if run.is_empty() { run.push(s) }
                    if run.last() != Some(&e) { run.push(e) }
                    if !chosen || s == e { continue }
                    // One arrowhead per patch of screen, however many passes go over it.
                    let len = s.distance(e);
                    let mut at = 45.0 - gone;
                    while at < len { let q = s + (e - s) * (at / len); if rect.contains(q) && taken.insert(((q.x / 40.0) as i32, (q.y / 40.0) as i32)) { heads.push((q, (e - s) / len)) } at += 45.0; if heads.len() > 4000 { break } }
                    gone = (gone + len) % 45.0;
                }
                if run.len() > 1 { p.add(Shape::line(run, st)); }
                for (q, d) in heads { let n = vec2(-d.y, d.x); p.line(vec![q - d * 6.0 + n * 4.0, q, q - d * 6.0 - n * 4.0], Stroke::new(1.4, Color32::BLACK)); }
                let mut seen: Vec<Pos2> = vec![];
                for q in starts { if seen.iter().any(|s| s.distance(q) < 3.0) { continue } seen.push(q); p.rect(egui::Rect::from_center_size(q, vec2(6.0, 6.0)), 0, Color32::from_rgb(0, 200, 0), Stroke::new(1.0, Color32::BLACK), StrokeKind::Middle); }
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
            grips(b, m.z)
        });
        let start = ui.input(|i| i.pointer.press_origin()).map(|q| m.from(q));
        // The click that closes a menu does nothing else.
        let blocked = self.dialog.modal() || space || resp.context_menu_opened();
        if resp.drag_started_by(egui::PointerButton::Primary) && !blocked {
            if let Some(s) = start {
                self.drag = match self.tool {
                    Tool::Select => {
                        let near = |q: Point| q.distance(s) < reach * 1.3;
                        if let Some(c) = handles.as_ref().filter(|h| h.1.iter().any(|q| near(*q))).map(|_| self.bounds().unwrap().center()) { Drag::Rotate { c, last: (s - c).atan2() } }
                        else if let Some(h) = handles.as_ref().and_then(|h| h.0.iter().find(|h| near(h.0))) { Drag::Scale { fixed: h.1, last: h.0, axis: h.2 } }
                        else if let Some(id) = self.hit(s, reach) { if !self.sel.contains(&id) { if !shift { self.sel.clear() } self.sel.push(id) } Drag::Move(s) }
                        else { Drag::Marquee(s) }
                    }
                    Tool::Nodes => self.sel.iter().filter_map(|id| self.doc.shape(*id)).flat_map(|x| nodes(&x.path).into_iter().map(move |n| (x.id, n)))
                        .filter(|(_, n)| n.2.distance(s) < reach * 1.3).min_by(|a, b| a.1.2.distance(s).total_cmp(&b.1.2.distance(s))).map_or(Drag::None, |(id, n)| Drag::Node { id, el: n.0, part: n.1 }),
                    Tool::Rect | Tool::Circle | Tool::Ellipse | Tool::Polygon | Tool::Star => Drag::Draw(grid(s)),
                    _ => Drag::None,
                };
            }
        }
        if let (Some(q), Some(g), true) = (raw, snapped, resp.dragged_by(egui::PointerButton::Primary)) {
            match self.drag.clone() {
                Drag::Move(last) => { let mut d = q - last; if self.snap && !ui.input(|i| i.modifiers.alt) { if let Some(b) = self.bounds() { let a = b.origin() + d; d = grid(a) - b.origin() } } if d.hypot() > 1e-9 { self.transform(Affine::translate(d)); self.drag = Drag::Move(last + d) } }
                Drag::Scale { fixed, last, axis } => {
                    let f = |a: f64, b: f64| if b.abs() < 1e-6 { 1.0 } else { a / b };
                    let (mut x, mut y) = (f(g.x - fixed.x, last.x - fixed.x), f(g.y - fixed.y, last.y - fixed.y));
                    if axis == 1 { y = 1.0 } else if axis == 2 { x = 1.0 } else if !shift { let k = if (last.x - fixed.x).abs() > (last.y - fixed.y).abs() { x } else { y }; x = k; y = k }
                    let small = |s: f64, e: f64| s <= 0.0 || e.abs() > 1e-6 && (e * s).abs() < 0.05;
                    if !small(x, last.x - fixed.x) && !small(y, last.y - fixed.y) && (x != 1.0 || y != 1.0) {
                        let v = fixed.to_vec2();
                        self.transform(Affine::translate(v) * Affine::scale_non_uniform(x, y) * Affine::translate(-v));
                        self.drag = Drag::Scale { fixed, last: Point::new(fixed.x + (last.x - fixed.x) * x, fixed.y + (last.y - fixed.y) * y), axis };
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
                Tool::Circle => Some(make::circle(a, a.distance(b))),
                Tool::Polygon => Some(make::star(a, a.distance(b), self.sides, 1.0)),
                Tool::Star => Some(make::star(a, a.distance(b), self.sides, self.inner.min(0.99))),
                _ => None,
            }
        };
        let ghost = |path: &BezPath| for c in geom::flatten(path, 0.05) { let v: Vec<Pos2> = c.pts.iter().map(|a| m.to(*a)).collect(); p.add(if c.closed { Shape::closed_line(v, Stroke::new(1.5, theme::SELECT)) } else { Shape::line(v, Stroke::new(1.5, theme::SELECT)) }); };
        let mut made = None;
        if let (Drag::Draw(a), Some(g)) = (&self.drag, snapped) {
            if let Some(b) = shape(*a, g) {
                ghost(&b);
                p.text(m.to(g) + vec2(14.0, 14.0), Align2::LEFT_TOP, format!("{:.2} x {:.2}", (g.x - a.x).abs() / u, (g.y - a.y).abs() / u), FontId::monospace(12.0), theme::TEXT);
                if resp.drag_stopped() { made = Some(b) }
            }
        }
        if let Some(b) = made { let n = match self.tool { Tool::Rect => "Rectangle", Tool::Circle => "Circle", Tool::Ellipse => "Ellipse", Tool::Polygon => "Polygon", _ => "Star" }; self.sel = vec![self.doc.add(n, b, self.layer)]; self.touch(true) }
        if let (Drag::Marquee(a), Some(q)) = (&self.drag, raw) {
            let r = Rect::from_points(*a, q);
            let v = egui::Rect::from_two_pos(m.to(*a), m.to(q));
            p.rect_filled(v, 0, Color32::from_rgba_unmultiplied(28, 104, 146, 28));
            p.rect_stroke(v, 0, Stroke::new(1.0, theme::SELECT), StrokeKind::Middle);
            if resp.drag_stopped() {
                // Dragging left picks anything touched; dragging right needs full enclosure.
                let touch = q.x < a.x;
                let hit: Vec<u64> = self.doc.shapes.iter().filter(|s| self.usable(s.layer) && { let b = s.bounds(); if touch { b.x0 <= r.x1 && b.x1 >= r.x0 && b.y0 <= r.y1 && b.y1 >= r.y0 } else { b.x0 >= r.x0 && b.x1 <= r.x1 && b.y0 >= r.y0 && b.y1 <= r.y1 } }).map(|s| s.id).collect();
                if !shift { self.sel.clear() }
                for i in hit { if !self.sel.contains(&i) { self.sel.push(i) } }
            }
        }
        if resp.drag_stopped() { self.drag = Drag::None }

        if resp.secondary_clicked() { if let Some(q) = raw {
            if self.tool == Tool::Nodes { self.node_at = self.sel.iter().filter_map(|i| self.doc.shape(*i)).find_map(|s| Some((s.id, spot(&s.path, q, reach * 1.3)?))) }
            // A menu opened over an unselected vector is about that vector.
            else if let Some(i) = self.hit(q, reach) { if !self.sel.contains(&i) { self.sel = vec![i] } }
        } }
        crate::menus::context(&resp, |ui| self.view_menu(ui));

        // Clicks
        if resp.clicked() && !blocked { if let (Some(q), Some(g)) = (raw, snapped) { match self.tool {
            Tool::Select | Tool::Nodes => { let h = self.hit(q, reach); match h { Some(i) if shift => if let Some(k) = self.sel.iter().position(|s| *s == i) { self.sel.remove(k); } else { self.sel.push(i) }, Some(i) => self.sel = vec![i], None if !shift => self.sel.clear(), _ => {} } }
            Tool::Line | Tool::Curve => { if self.draft.len() > 2 && self.draft[0].distance(q) < reach * 1.5 { self.finish_draft(true) } else if self.draft.last().is_none_or(|l| l.distance(g) > 1e-6) { self.draft.push(g) } }
            Tool::Text => { let mut t = self.text.clone(); t.placement = Affine::translate(g.to_vec2()).as_coeffs(); match text::outline(&t) { Ok(b) if !b.is_empty() => { let i = self.doc.add("Text", b, self.layer); self.doc.shape_mut(i).unwrap().text = Some(t); self.sel = vec![i]; self.tool = Tool::Select; self.touch(true) } Ok(_) => self.fail("Type some text in the panel first."), Err(e) => self.fail(e) } }
            Tool::Arc => { if self.draft.last().is_none_or(|l| l.distance(g) > 1e-6) { self.draft.push(g) } if self.draft.len() == 3 { let d = std::mem::take(&mut self.draft); match arc3(d[0], d[1], d[2]) { Some(b) => { self.sel = vec![self.doc.add("Arc", b, self.layer)]; self.touch(true) } None => self.fail("The three points are in a line.") } } }
            Tool::Measure => { if self.draft.len() > 1 { self.draft.clear() } self.draft.push(g) }
            _ => {}
        } } }
        if self.tool == Tool::Measure && !self.draft.is_empty() {
            let a = self.draft[0];
            if let Some(b) = self.draft.get(1).copied().or(snapped) {
                p.line_segment([m.to(a), m.to(b)], Stroke::new(1.5, theme::ACCENT));
                p.text(m.to(b) + vec2(12.0, 10.0), Align2::LEFT_TOP, format!("{:.3}   X {:.3}   Y {:.3}", a.distance(b) / u, (b.x - a.x).abs() / u, (b.y - a.y).abs() / u), FontId::proportional(13.0), theme::ACCENT);
            }
            if ui.input(|i| i.key_pressed(Key::Escape)) { self.draft.clear() }
        } else if !self.draft.is_empty() {
            if self.tool != Tool::Arc && (resp.double_clicked() || ui.input(|i| i.key_pressed(Key::Enter))) { self.finish_draft(false) }
            else if ui.input(|i| i.key_pressed(Key::Escape)) { self.draft.clear() }
            else if let Some(g) = snapped { let mut v = self.draft.clone(); v.push(g); ghost(&if let (Tool::Arc, [a, b, c]) = (self.tool, &v[..]) { arc3(*a, *b, *c).unwrap_or_default() } else if self.tool == Tool::Curve { smooth(&v, false) } else { geom::to_path(&[geom::Contour { pts: v, closed: false }]) }); }
            for q in &self.draft { p.circle_filled(m.to(*q), 3.5, theme::SELECT); }
        } else if resp.hovered() && ui.input(|i| i.key_pressed(Key::Escape)) { self.sel.clear(); self.tool = Tool::Select }

        // Handles
        if let Some(b) = self.bounds().filter(|_| self.tool == Tool::Select) {
            let (size, turn) = grips(b, m.z);
            let edge = Stroke::new(1.0, Color32::BLACK);
            for (q, _, _) in size { p.circle(m.to(q), 3.5, Color32::WHITE, edge); }
            for q in turn { p.rect_filled(egui::Rect::from_center_size(m.to(q), vec2(6.0, 6.0)), 0, Color32::from_rgb(0, 0, 200)); }
            p.rect(egui::Rect::from_center_size(m.to(b.center()), vec2(6.0, 6.0)), 0, Color32::WHITE, edge, StrokeKind::Middle);
        }
        if self.tool == Tool::Nodes { for s in self.doc.shapes.iter().filter(|s| self.sel.contains(&s.id)) { for (_, _, q, end) in nodes(&s.path) { if end { p.rect_filled(egui::Rect::from_center_size(m.to(q), vec2(7.0, 7.0)), 1, theme::SELECT); } else { p.circle_stroke(m.to(q), 3.0, Stroke::new(1.2, theme::TEAL)); } } } }
        self.cursor = raw;
        if self.doc.shapes.is_empty() && self.draft.is_empty() { p.text(rect.center_bottom() - vec2(0.0, 14.0), Align2::CENTER_BOTTOM, "Draw a shape, add clipart, or import a file", FontId::proportional(13.0), theme::DIM); }

        // Rulers
        let r = ui.painter_at(full);
        let (top, left) = (egui::Rect::from_min_max(full.min, pos2(full.max.x, rect.min.y)), egui::Rect::from_min_max(full.min, pos2(rect.min.x, full.max.y)));
        for q in [top, left] { r.rect_filled(q, 0, theme::PANEL); }
        let org = self.doc.job.origin_xy();
        let big = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 5000.0].into_iter().map(|s| s * if u > 1.0 { 0.1 } else { 1.0 }).find(|s| (*s * u) as f32 * m.z > 55.0).unwrap_or(1e4);
        let tick = Stroke::new(1.0, theme::DIM);
        for x_axis in [true, false] {
            let (a, b) = if x_axis { (m.from(rect.min).x - org.x, m.from(rect.max).x - org.x) } else { (m.from(rect.max).y - org.y, m.from(rect.min).y - org.y) };
            for i in (a / u / big * 10.0).floor() as i64..=(b / u / big * 10.0).ceil() as i64 {
                let v = i as f64 * big / 10.0;
                let q = m.to(org + Vec2::new(v * u, v * u));
                let l = if i % 10 == 0 { 9.0 } else if i % 5 == 0 { 6.0 } else { 3.5 };
                let g = || r.layout_no_wrap(format!("{}", (v * 1e4).round() / 1e4), FontId::proportional(10.0), theme::TEXT);
                if x_axis && q.x > rect.min.x { r.line_segment([pos2(q.x, rect.min.y - l), pos2(q.x, rect.min.y)], tick); if i % 10 == 0 { r.galley(pos2(q.x + 3.0, full.min.y), g(), theme::TEXT); } }
                if !x_axis && q.y > rect.min.y { r.line_segment([pos2(rect.min.x - l, q.y), pos2(rect.min.x, q.y)], tick); if i % 10 == 0 { let g = g(); r.add(egui::epaint::TextShape::new(pos2(full.min.x, q.y - 3.0), g, theme::TEXT).with_angle(-std::f32::consts::FRAC_PI_2)); } }
            }
        }
        if let Some(q) = hover { r.line_segment([pos2(q.x, full.min.y), pos2(q.x, rect.min.y)], Stroke::new(1.0, theme::SELECT)); r.line_segment([pos2(full.min.x, q.y), pos2(rect.min.x, q.y)], Stroke::new(1.0, theme::SELECT)); }
        r.rect_filled(egui::Rect::from_min_max(full.min, rect.min), 0, theme::PANEL);

        // View buttons over the drawing
        let bar = |ui: &mut egui::Ui, x: f32, n: f32, f: &mut dyn FnMut(&mut egui::Ui)| {
            let b = egui::Rect::from_min_size(pos2(x, rect.min.y + 6.0), vec2(n * 30.0 + 6.0, 32.0));
            ui.painter().rect_filled(b, 3, theme::PANEL.gamma_multiply(0.94));
            ui.scope_builder(egui::UiBuilder::new().max_rect(b.shrink(3.0)).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| { ui.spacing_mut().item_spacing.x = 4.0; f(ui) });
        };
        bar(ui, rect.min.x + 6.0, 3.0, &mut |ui| {
            if theme::button(ui, Icon::Grid, "Show grid", self.show_grid, true, 26.0).clicked() { self.show_grid = !self.show_grid }
            if theme::button(ui, Icon::Snap, "Snap to grid (F4). Hold Alt to switch off for one move", self.snap, true, 26.0).clicked() { self.snap = !self.snap }
            if theme::button(ui, Icon::Paths, "Show toolpaths in the 2D view", self.show_paths, true, 26.0).clicked() { self.show_paths = !self.show_paths }
        });
        bar(ui, rect.max.x - 72.0, 2.0, &mut |ui| {
            if theme::button(ui, Icon::Fit, "Zoom to the stock (F)", false, true, 26.0).clicked() { self.fit = true }
            if theme::button(ui, Icon::ZoomSel, "Zoom to the selection", false, !self.sel.is_empty(), 26.0).clicked() { self.zoom_selection() }
        });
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
