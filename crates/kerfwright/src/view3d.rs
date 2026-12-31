use crate::{app::App, theme};
use eframe::{egui::{self, Color32, ColorImage, Sense, TextureHandle, vec2}, egui_glow, glow::{self, HasContext}};
use kerf_core::{cam::Kind, doc::Document, relief::{self, Field}, sim, tools::Tool};
use std::sync::{Arc, Mutex, mpsc};

type Mesh = (Vec<f32>, Vec<u32>);
#[derive(Default)]
struct Gpu { prog: Option<glow::Program>, vao: Option<glow::VertexArray>, vbo: Option<glow::Buffer>, ibo: Option<glow::Buffer>, count: i32, lines: i32, line_vao: Option<glow::VertexArray>, line_vbo: Option<glow::Buffer>, mesh: Option<Mesh>, path: Option<Vec<f32>>, error: Option<String> }
struct Run { field: Field, path: usize, at: usize }
pub struct View3d {
    yaw: f32, pitch: f32, dist: f32, look: egui::Vec2, gpu: Arc<Mutex<Gpu>>, field: Option<Field>, run: Option<Run>, done: bool, playing: bool, speed: f32, lines: bool, shown: bool,
    drawn: (u64, Vec<u64>), rx: Option<mpsc::Receiver<Field>>, pub finish_when_ready: bool, img: Option<(u64, Option<TextureHandle>)>,
}
impl Default for View3d { fn default() -> Self { View3d { yaw: -0.5, pitch: 0.95, dist: 1.75, look: egui::Vec2::ZERO, gpu: Default::default(), field: None, run: None, done: false, playing: false, speed: 0.6, lines: false, shown: false, drawn: (0, vec![]), rx: None, finish_when_ready: false, img: None } } }

/// Stock surface plus side walls, 9 floats per vertex: position, normal, colour.
fn mesh(f: &Field, thick: f32) -> Mesh {
    let (nx, ny, c) = (f.nx, f.ny, f.cell as f32);
    let mut v = Vec::with_capacity(nx * ny * 9);
    let z = |x: usize, y: usize| f.z[y * nx + x];
    for y in 0..ny { for x in 0..nx {
        let (x0, x1, y0, y1) = (x.saturating_sub(1), (x + 1).min(nx - 1), y.saturating_sub(1), (y + 1).min(ny - 1));
        let (a, b) = ((z(x0, y) - z(x1, y)) / ((x1 - x0) as f32 * c), (z(x, y0) - z(x, y1)) / ((y1 - y0) as f32 * c));
        let l = (a * a + b * b + 1.0).sqrt();
        let h = z(x, y);
        // Freshly cut wood is lighter; faint grain runs along X.
        let g = 0.03 * ((y as f32 * c * 0.9 + (x as f32 * c * 0.02).sin() * 2.0).sin() + (y as f32 * c * 2.3).sin() * 0.5);
        let col = if h < -0.01 { [0.86 + g, 0.68 + g, 0.46 + g] } else { [0.63 + g, 0.43 + g, 0.27 + g] };
        v.extend([(x as f32 + 0.5) * c, (y as f32 + 0.5) * c, h, a / l, b / l, 1.0 / l, col[0], col[1], col[2]]);
    } }
    let mut i = Vec::with_capacity(nx * ny * 6);
    for y in 0..ny - 1 { for x in 0..nx - 1 { let a = (y * nx + x) as u32; let n = nx as u32;
        // Cells cut right through are left open.
        if [a, a + 1, a + n, a + n + 1].iter().all(|k| f.z[*k as usize] <= -thick + 0.001) { continue }
        i.extend([a, a + 1, a + n + 1, a, a + n + 1, a + n]) } }
    let mut wall = |pts: Vec<(usize, usize)>, n: [f32; 3]| {
        let s = (v.len() / 9) as u32;
        for (x, y) in &pts { for h in [z(*x, *y).max(-thick), -thick] { v.extend([(*x as f32 + 0.5) * c, (*y as f32 + 0.5) * c, h, n[0], n[1], n[2], 0.55, 0.38, 0.24]) } }
        for k in 0..pts.len() as u32 - 1 { let a = s + k * 2; i.extend([a, a + 1, a + 3, a, a + 3, a + 2]) }
    };
    wall((0..nx).map(|x| (x, 0)).collect(), [0.0, -1.0, 0.0]);
    wall((0..nx).map(|x| (x, ny - 1)).collect(), [0.0, 1.0, 0.0]);
    wall((0..ny).map(|y| (0, y)).collect(), [-1.0, 0.0, 0.0]);
    wall((0..ny).map(|y| (nx - 1, y)).collect(), [1.0, 0.0, 0.0]);
    (v, i)
}

impl Gpu {
    unsafe fn draw(&mut self, gl: &glow::Context, mvp: [f32; 16], eye: [f32; 3]) { unsafe {
        if self.error.is_some() { return }
        if self.prog.is_none() {
            let head = if gl.version().is_embedded { "#version 300 es\nprecision highp float;\n" } else { "#version 330 core\n" };
            let vs = "layout(location=0) in vec3 p; layout(location=1) in vec3 n; layout(location=2) in vec3 c; uniform mat4 m; out vec3 vn; out vec3 vc; out vec3 vp; void main(){ gl_Position = m * vec4(p,1.0); vn=n; vc=c; vp=p; }";
            let fs = "in vec3 vn; in vec3 vc; in vec3 vp; uniform vec3 eye; uniform float flat_; out vec4 o; void main(){ if(flat_>0.5){o=vec4(vc,1.0);return;} vec3 n=normalize(vn); vec3 l=normalize(vec3(-0.45,0.35,0.8)); vec3 v=normalize(eye-vp); float d=max(dot(n,l),0.0); float s=pow(max(dot(n,normalize(l+v)),0.0),24.0); o=vec4(vc*(0.32+0.78*d)+vec3(0.10*s),1.0); }";
            let r = (|| -> Result<glow::Program, String> {
                let p = gl.create_program()?;
                for (k, s) in [(glow::VERTEX_SHADER, vs), (glow::FRAGMENT_SHADER, fs)] { let h = gl.create_shader(k)?; gl.shader_source(h, &format!("{head}{s}")); gl.compile_shader(h); if !gl.get_shader_compile_status(h) { return Err(gl.get_shader_info_log(h)) } gl.attach_shader(p, h); gl.delete_shader(h) }
                gl.link_program(p);
                if !gl.get_program_link_status(p) { return Err(gl.get_program_info_log(p)) }
                self.vao = Some(gl.create_vertex_array()?); self.vbo = Some(gl.create_buffer()?); self.ibo = Some(gl.create_buffer()?); self.line_vao = Some(gl.create_vertex_array()?); self.line_vbo = Some(gl.create_buffer()?);
                for (a, b) in [(self.vao, self.vbo), (self.line_vao, self.line_vbo)] {
                    gl.bind_vertex_array(a); gl.bind_buffer(glow::ARRAY_BUFFER, b);
                    for k in 0..3 { gl.enable_vertex_attrib_array(k); gl.vertex_attrib_pointer_f32(k, 3, glow::FLOAT, false, 36, 12 * k as i32) }
                }
                Ok(p)
            })();
            match r { Ok(p) => self.prog = Some(p), Err(e) => { self.error = Some(e); return } }
        }
        if let Some((v, i)) = self.mesh.take() {
            gl.bind_vertex_array(self.vao); gl.bind_buffer(glow::ARRAY_BUFFER, self.vbo); gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytemuck::cast_slice(&v), glow::DYNAMIC_DRAW);
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, self.ibo); gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytemuck::cast_slice(&i), glow::DYNAMIC_DRAW);
            self.count = i.len() as i32;
        }
        if let Some(v) = self.path.take() { gl.bind_vertex_array(self.line_vao); gl.bind_buffer(glow::ARRAY_BUFFER, self.line_vbo); gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytemuck::cast_slice(&v), glow::STATIC_DRAW); self.lines = (v.len() / 9) as i32 }
        gl.enable(glow::DEPTH_TEST); gl.depth_mask(true); gl.depth_func(glow::LEQUAL); gl.clear_depth_f32(1.0); gl.clear(glow::DEPTH_BUFFER_BIT); gl.disable(glow::BLEND); gl.disable(glow::CULL_FACE);
        gl.use_program(self.prog);
        let p = self.prog.unwrap();
        gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(p, "m").as_ref(), false, &mvp);
        gl.uniform_3_f32_slice(gl.get_uniform_location(p, "eye").as_ref(), &eye);
        gl.uniform_1_f32(gl.get_uniform_location(p, "flat_").as_ref(), 0.0);
        gl.bind_vertex_array(self.vao); gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, self.ibo);
        gl.draw_elements(glow::TRIANGLES, self.count, glow::UNSIGNED_INT, 0);
        if self.lines > 0 { gl.uniform_1_f32(gl.get_uniform_location(p, "flat_").as_ref(), 1.0); gl.bind_vertex_array(self.line_vao); gl.draw_arrays(glow::LINES, 0, self.lines) }
        gl.bind_vertex_array(None); gl.disable(glow::DEPTH_TEST); gl.enable(glow::BLEND);
    } }
}

impl View3d {
    pub fn reset(&mut self) { self.field = None; self.run = None; self.done = false; self.playing = false; self.rx = None; self.shown = false }
    pub fn aim(&mut self, top: bool) { let d = View3d::default(); self.dist = d.dist; self.look = d.look; if top { self.yaw = 0.0; self.pitch = 1.55 } else { self.yaw = d.yaw; self.pitch = d.pitch } }
    pub fn working(&self) -> bool { self.rx.is_some() || self.finish_when_ready }
    /// Shaded picture of the relief for the 2D view.
    pub fn relief_image(&mut self, ctx: &egui::Context, doc: &Document, rev: u64) -> Option<TextureHandle> {
        if self.img.as_ref().is_none_or(|i| i.0 != rev) && !ctx.input(|i| i.pointer.any_down()) {
            let t = relief::surface(doc).map(|f| {
                let c = f.cell as f32;
                let px = (0..f.ny).rev().flat_map(|y| (0..f.nx).map(move |x| (x, y))).map(|(x, y)| {
                    let z = |a: usize, b: usize| f.z[b.min(f.ny - 1) * f.nx + a.min(f.nx - 1)];
                    let l = (125.0 + 6.0 * z(x, y) + 90.0 * ((z(x + 1, y) - z(x, y)) - (z(x, y + 1) - z(x, y))) / c).clamp(15.0, 255.0);
                    Color32::from_rgb(l as u8, (l * 0.85) as u8, (l * 0.66) as u8)
                }).collect();
                ctx.load_texture("relief", ColorImage::new([f.nx, f.ny], px), Default::default())
            });
            self.img = Some((rev, t));
        }
        self.img.as_ref()?.1.clone()
    }
}

impl App {
    fn active(&self) -> Vec<(Tool, Arc<Vec<kerf_core::cam::Move>>)> { self.doc.toolpaths.iter().filter(|t| t.visible && !t.stale).map(|t| (self.doc.tools[t.tool].clone(), t.moves.clone())).collect() }
    fn fresh(&self) -> Field { let j = &self.doc.job; sim::stock(j, (j.width * j.height / 420_000.0).sqrt().max(0.1)) }
    pub fn preview_controls(&mut self, ui: &mut egui::Ui) {
        ui.weak("Cuts a virtual board with the real tool shapes. Rapid moves cut too, so collisions show up.");
        let ready = !self.active().is_empty();
        ui.add_enabled_ui(ready && self.view.rx.is_none(), |ui| {
            ui.horizontal(|ui| {
                if ui.button(if self.view.playing { "Pause" } else { "Play" }).clicked() {
                    if self.view.done { self.view.reset() }
                    self.view.playing = !self.view.playing;
                    if self.view.run.is_none() { self.view.run = Some(Run { field: self.fresh(), path: 0, at: 0 }) }
                }
                if ui.button("Show result").clicked() { self.finish() }
                if ui.button("Reset").clicked() { self.view.reset() }
            });
            ui.add(egui::Slider::new(&mut self.view.speed, 0.0..=1.0).show_value(false).text("Speed"));
        });
        if ui.checkbox(&mut self.view.lines, "Show cutter paths").changed() { self.view.shown = false }
        if !ready { ui.colored_label(theme::DIM, "Calculate a toolpath to preview it.") ; }
        ui.separator();
        let mut total = 0.0;
        for t in &self.doc.toolpaths { if t.visible && !t.stale {
            let s = t.stats(&self.doc.tools[t.tool]); total += s.seconds;
            ui.label(theme::bold(&t.name));
            ui.weak(format!("{}  -  {:.1} m cutting  -  deepest {:.2} mm", crate::panels::time(s.seconds), s.cut / 1000.0, -s.deepest));
        } }
        if total > 0.0 { ui.separator(); ui.label(format!("Estimated machining time: {}", crate::panels::time(total))); ui.weak("Excludes acceleration and tool changes.") ; }
        if let Some(e) = &self.view.gpu.lock().unwrap().error { ui.colored_label(theme::RED, format!("3D view unavailable: {e}")); }
    }
    fn finish(&mut self) {
        let (tx, rx) = mpsc::channel();
        let (paths, mut f) = (self.active(), self.fresh());
        self.view.playing = false; self.view.run = None; self.view.rx = Some(rx);
        std::thread::spawn(move || { for (t, m) in paths { sim::cut(&mut f, &m, &t) } let _ = tx.send(f); });
    }
    pub fn preview(&mut self, ui: &mut egui::Ui) {
        if self.view.finish_when_ready && !self.busy() { self.view.finish_when_ready = false; self.finish() }
        if let Some(f) = self.view.rx.as_ref().and_then(|r| r.try_recv().ok()) { self.view.field = Some(f); self.view.rx = None; self.view.done = true; self.view.shown = false; self.preview_finished() }
        if self.view.rx.is_some() { ui.ctx().request_repaint_after(std::time::Duration::from_millis(40)) }
        if self.view.playing { if let Some(mut r) = self.view.run.take() {
            let paths = self.active();
            let t0 = std::time::Instant::now();
            let mut budget = 2.0 * 2000f64.powf(self.view.speed as f64);
            while budget > 0.0 && t0.elapsed().as_millis() < 18 && r.path < paths.len() {
                let (t, m) = &paths[r.path];
                let e = (r.at + 1).min(m.len());
                if e >= m.len() { r.path += 1; r.at = 0; continue }
                let w = &m[r.at..=e];
                budget -= (w[1].x - w[0].x).hypot(w[1].y - w[0].y) + (w[1].z - w[0].z).abs();
                sim::cut(&mut r.field, w, t);
                r.at = e;
            }
            if r.path >= paths.len() { self.view.playing = false; self.view.done = true; self.view.field = Some(r.field); self.preview_finished() } else { self.view.field = Some(r.field.clone()); self.view.run = Some(r) }
            self.view.shown = false;
            ui.ctx().request_repaint();
        } }
        let j = self.doc.job.clone();
        let key = (self.rev, self.sel.clone());
        // While something is being dragged, keep the last surface instead of rebuilding it every frame.
        let hold = self.view.field.is_none() && self.view.gpu.lock().unwrap().count > 0 && ui.input(|i| i.pointer.any_down());
        if !self.view.shown && !hold || self.view.drawn != key {
            let surface = !self.view.shown && !hold;
            // Before cutting, show the relief design if there is one, else plain stock.
            if surface && self.view.field.is_none() { self.view.field = Some(if self.page != crate::app::Page::Preview { relief::surface(&self.doc).unwrap_or_else(|| self.fresh()) } else { self.fresh() }) }
            let mut g = self.view.gpu.lock().unwrap();
            if surface { g.mesh = Some(mesh(self.view.field.as_ref().unwrap(), j.thickness as f32)); }
            let mut v: Vec<f32> = vec![];
            for s in self.doc.shapes.iter().filter(|s| self.doc.layers[s.layer].visible) {
                let l = self.doc.layers[s.layer].color;
                let c = if self.sel.contains(&s.id) { [1.0, 0.0, 1.0] } else { l.map(|c| c as f32 / 255.0) };
                let top = |q: &kerf_core::kurbo::Point| self.view.field.as_ref().map_or(0.0, |f| if self.view.done || self.view.run.is_some() { 0.0 } else { f.at(*q) as f32 });
                for k in s.contours() { let n = k.pts.len(); for i in 0..if k.closed { n } else { n - 1 } { for q in [&k.pts[i], &k.pts[(i + 1) % n]] { v.extend([q.x as f32, q.y as f32, top(q) + 0.15, 0.0, 0.0, 1.0]); v.extend(c) } } }
            }
            if self.view.lines { for (_, m) in self.active() { for w in m.windows(2) { let c = if w[1].kind == Kind::Rapid { [0.78, 0.16, 0.16] } else { [0.08, 0.36, 0.84] }; for q in w { v.extend([q.x as f32, q.y as f32, q.z as f32 + 0.05, 0.0, 0.0, 1.0]); v.extend(c) } } } }
            g.path = Some(v);
            drop(g);
            if surface { self.view.shown = true }
            self.view.drawn = key;
        }
        let (rect, resp) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let v = &mut self.view;
        if resp.dragged_by(egui::PointerButton::Primary) { v.yaw += resp.drag_delta().x * 0.008; v.pitch = (v.pitch + resp.drag_delta().y * 0.008).clamp(0.05, 1.55) }
        if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) { let d = resp.drag_delta() * v.dist * 0.0012; let (s, c) = v.yaw.sin_cos(); v.look += vec2(-d.x * c + d.y * s, d.x * s + d.y * c) }
        if resp.hovered() { v.dist = (v.dist * (-ui.input(|i| i.smooth_scroll_delta.y) * 0.002).exp()).clamp(0.08, 6.0) }
        if resp.double_clicked() { let f = View3d::default(); v.yaw = f.yaw; v.pitch = f.pitch; v.dist = f.dist; v.look = f.look }
        crate::menus::context(&resp, |ui| self.view_menu(ui));
        let v = &mut self.view;
        ui.painter().rect_filled(rect, 0, theme::BG);
        let size = j.width.max(j.height) as f32;
        let t = [j.width as f32 / 2.0 + v.look.x * size, j.height as f32 / 2.0 + v.look.y * size, -j.thickness as f32 / 2.0];
        let r = v.dist * size;
        let (sy, cy) = v.yaw.sin_cos();
        let (sp, cp) = v.pitch.sin_cos();
        let back = [-sy * cp, -cy * cp, sp];
        let eye = [t[0] + back[0] * r, t[1] + back[1] * r, t[2] + back[2] * r];
        let right = [cy, -sy, 0.0];
        let up = [back[1] * right[2] - back[2] * right[1], back[2] * right[0] - back[0] * right[2], back[0] * right[1] - back[1] * right[0]];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let (near, far) = (size * 0.01, size * 12.0);
        let k = 1.0 / (0.6f32 / 2.0).tan();
        let a = rect.width() / rect.height();
        // Narrow views zoom out so the whole board still fits.
        let k = k * (a / 1.35).min(1.0);
        let row = |v: [f32; 3], s: f32| [v[0] * s, v[1] * s, v[2] * s, -dot(v, eye) * s];
        let (x, y, z) = (row(right, k / a), row(up, k), row(back, 1.0));
        let (p, q) = ((far + near) / (near - far), 2.0 * far * near / (near - far));
        let mut m = [0f32; 16];
        for c in 0..4 { m[c * 4] = x[c]; m[c * 4 + 1] = y[c]; m[c * 4 + 2] = p * z[c] + if c == 3 { q } else { 0.0 }; m[c * 4 + 3] = -z[c] }
        let gpu = v.gpu.clone();
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(egui_glow::CallbackFn::new(move |_, painter| unsafe { gpu.lock().unwrap().draw(painter.gl(), m, eye) })) });
        let b = egui::Rect::from_min_size(rect.right_top() + vec2(-72.0, 6.0), vec2(66.0, 32.0));
        ui.painter().rect_filled(b, 3, theme::PANEL);
        ui.scope_builder(egui::UiBuilder::new().max_rect(b.shrink(3.0)).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            if theme::button(ui, theme::Icon::Iso, "Angled view", false, true, 26.0).clicked() { self.view.aim(false) }
            if theme::button(ui, theme::Icon::Top, "View from above", false, true, 26.0).clicked() { self.view.aim(true) }
        });
        ui.painter().text(rect.left_bottom() + vec2(12.0, -10.0), egui::Align2::LEFT_BOTTOM, "Drag to orbit, right-drag to pan, scroll to zoom, double-click to reset", egui::FontId::proportional(12.0), theme::DIM);
    }
}
