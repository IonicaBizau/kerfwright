use crate::{cam::*, doc::*, geom, io, post, relief::*, sim, text};
use kurbo::{Affine, Point, Rect, Shape as _};
use std::sync::Arc;

fn doc() -> Document { Document { job: Job { width: 100.0, height: 80.0, ..Default::default() }, ..Default::default() } }
fn run(d: &Document, op: Operation, tool: usize, ids: &[u64]) -> Vec<Move> { calculate(d, &op, tool, ids).unwrap() }
fn simulate(d: &Document, m: &[Move], tool: usize) -> Field { let mut f = sim::stock(&d.job, 0.25); sim::cut(&mut f, m, &d.tools[tool]); f }
fn no_rapid_in_stock(m: &[Move]) {
    for w in m.windows(2) { if w[1].kind == Kind::Rapid && (w[0].x, w[0].y) != (w[1].x, w[1].y) { assert!(w[0].z > 0.0 && w[1].z > 0.0, "rapid through stock {w:?}") } }
}
/// The sample sign from the app plus one of every other toolpath: the yardstick for optimisations.
fn sample_job() -> Document {
    use crate::plugin::*;
    let l = Library::load(None);
    let item = |n: &str| l.items.iter().find(|i| i.name == n).unwrap_or_else(|| panic!("no library item {n}")).clone();
    let place = |i: &Item, s: f64, x: f64, y: f64| Affine::translate((x, y)) * Affine::scale(s) * i.vector().unwrap();
    let mut d = Document::default();
    let edge = d.add("Plaque", place(&item("Plain scooped wide plaque"), 260.0, 150.0, 100.0), 0);
    let rosette = d.add("Rosette", place(&item("Full 8-fold rosette"), 46.0, 66.0, 100.0), 0);
    let t = text::TextSpec { text: "Oak & Ash".into(), family: "Arial".into(), size: 32.0, bold: true, spacing: 0.0, placement: Affine::translate((102.0, 89.0)).as_coeffs() };
    // Machines without fonts (build servers) get a scroll instead of lettering.
    let text = d.add("Text", text::outline(&t).unwrap_or_else(|_| place(&item("Curved leafy scroll"), 120.0, 160.0, 80.0)), 0);
    let pocket = d.add("Pocket", make::rect(Rect::new(200.0, 18.0, 280.0, 58.0), 6.0), 0);
    let island = d.add("Island", make::circle(Point::new(240.0, 38.0), 8.0), 0);
    let holes: Vec<u64> = (0..6).map(|i| d.add("Hole", make::circle(Point::new(30.0 + 30.0 * i as f64, 22.0), 2.5), 0)).collect();
    let medal = item("Soft 12-fold medallion").heightmap(192).unwrap();
    d.relief.parts.push(Component { name: "Medallion".into(), source: Source::Image { data: Arc::new(medal), x: 20.0, y: 110.0, w: 70.0, h: 70.0, invert: false }, height: 6.0, base: 0.0, combine: Combine::Highest, visible: true });
    let mk = |name: &str, op, tool, s: Vec<u64>| Toolpath { name: name.into(), op, tool, sources: s, visible: true, moves: Default::default(), stale: true };
    d.toolpaths = vec![
        mk("Carve lettering", Operation::VCarve { start: 0.0, flat_depth: None, from_surface: false, cleared_by: None }, 5, vec![text, rosette]),
        mk("Pocket", Operation::Pocket { start: 0.0, depth: 6.0, fill: Fill::Offset, angle: 0.0, climb: true, allowance: 0.0, skip_tight: false }, 1, vec![pocket, island]),
        mk("Raster pocket", Operation::Pocket { start: 0.0, depth: 4.0, fill: Fill::Raster, angle: 45.0, climb: true, allowance: 0.0, skip_tight: false }, 1, vec![pocket, island]),
        mk("Engrave", Operation::Engrave { start: 0.0, depth: 1.0 }, 1, vec![rosette]),
        mk("Drill", Operation::Drill { start: 0.0, depth: 18.0, peck: 5.0 }, 7, holes),
        mk("Rough medallion", Operation::ReliefRough { allowance: 0.5 }, 0, vec![]),
        mk("Finish medallion", Operation::ReliefFinish { along_y: false }, 3, vec![]),
        mk("Cut out", Operation::Profile { side: Side::Outside, start: 0.0, depth: 18.0, climb: true, allowance: 0.0, ramp: 20.0, tabs: 4, tab_len: 8.0, tab_height: 3.0, finish: Default::default() }, 0, vec![edge]),
    ];
    d
}
#[derive(Debug, Clone, Copy)]
struct Metrics { seconds: f64, cut: f64, rapid: f64, retracts: usize, plunge_seconds: f64, moves: usize, lines: usize }
/// Calculates a toolpath and measures it; the G-code line count uses the GRBL post.
fn measure(d: &mut Document, i: usize) -> Metrics {
    let t = &d.toolpaths[i];
    let m = calculate(d, &t.op, t.tool, &t.sources).unwrap_or_else(|e| panic!("{}: {e:#}", t.name));
    no_rapid_in_stock(&m);
    let tool = &d.tools[t.tool];
    let s = Toolpath { moves: Arc::new(m.clone()), stale: false, ..t.clone() }.stats(tool);
    let retracts = m.windows(2).filter(|w| w[1].kind == Kind::Rapid && w[1].z >= d.job.safe_z - 1e-9 && w[0].z < d.job.safe_z - 1e-9).count();
    let plunge_seconds: f64 = m.windows(2).filter(|w| w[1].kind == Kind::Plunge).map(|w| ((w[1].x - w[0].x).powi(2) + (w[1].y - w[0].y).powi(2) + (w[1].z - w[0].z).powi(2)).sqrt() / tool.plunge * 60.0).sum();
    d.toolpaths[i].moves = Arc::new(m); d.toolpaths[i].stale = false;
    let lines = post::gcode(d, &[&d.toolpaths[i]], &post::POSTS[0]).unwrap().lines().count();
    Metrics { seconds: s.seconds, cut: s.cut, rapid: s.rapid, retracts, plunge_seconds, moves: d.toolpaths[i].moves.len(), lines }
}
/// Prints the yardstick: run with --nocapture to read it.
#[test] fn sample_job_metrics() {
    let mut d = sample_job();
    println!("{:<18} {:>7} {:>8} {:>8} {:>8} {:>8} {:>7} {:>7}", "toolpath", "seconds", "cut mm", "rapid mm", "retracts", "plunge s", "moves", "lines");
    let mut total = 0.0;
    for i in 0..d.toolpaths.len() {
        let m = measure(&mut d, i);
        total += m.seconds;
        println!("{:<18} {:>7.0} {:>8.0} {:>8.0} {:>8} {:>8.1} {:>7} {:>7}", d.toolpaths[i].name, m.seconds, m.cut, m.rapid, m.retracts, m.plunge_seconds, m.moves, m.lines);
    }
    println!("total {:.0} s", total);
}
/// Largest distance from any vertex of `a` to the polyline `b`, in 3D. Buckets by XY so long paths stay quick.
fn deviation(a: &[Move], b: &[Move]) -> f64 {
    let cell = 4.0;
    let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> = Default::default();
    for (i, w) in b.windows(2).enumerate() {
        let (x0, x1) = (w[0].x.min(w[1].x), w[0].x.max(w[1].x));
        let (y0, y1) = (w[0].y.min(w[1].y), w[0].y.max(w[1].y));
        for gx in ((x0 / cell).floor() as i64)..=((x1 / cell).floor() as i64) { for gy in ((y0 / cell).floor() as i64)..=((y1 / cell).floor() as i64) { grid.entry((gx, gy)).or_default().push(i) } }
    }
    let dist = |p: &Move, w: &[Move]| {
        let (ax, ay, az) = (w[0].x, w[0].y, w[0].z);
        let (dx, dy, dz) = (w[1].x - ax, w[1].y - ay, w[1].z - az);
        let l = dx * dx + dy * dy + dz * dz;
        let t = if l > 0.0 { ((p.x - ax) * dx + (p.y - ay) * dy + (p.z - az) * dz) / l } else { 0.0 }.clamp(0.0, 1.0);
        ((p.x - ax - dx * t).powi(2) + (p.y - ay - dy * t).powi(2) + (p.z - az - dz * t).powi(2)).sqrt()
    };
    a.iter().map(|p| {
        let (gx, gy) = ((p.x / cell).floor() as i64, (p.y / cell).floor() as i64);
        let mut best = f64::MAX;
        for dx in -1..=1 { for dy in -1..=1 { if let Some(v) = grid.get(&(gx + dx, gy + dy)) { for i in v { best = best.min(dist(p, &b[*i..*i + 2])) } } } }
        if best == f64::MAX { b.windows(2).map(|w| dist(p, w)).fold(f64::MAX, f64::min) } else { best }
    }).fold(0.0, f64::max)
}
/// Writes a toolpath with a post, reads the file back, and returns the moves in stock coordinates.
fn round_trip(d: &Document, t: &Toolpath, p: &post::Post) -> (String, Vec<Move>) {
    let g = post::gcode(d, &[t], p).unwrap();
    let r = crate::gcode::read(&g, 0.001).unwrap_or_else(|e| panic!("{}: {e}", p.name));
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    let o = d.job.origin_xy();
    let dz = if d.job.z_zero == ZZero::MachineBed { d.job.thickness } else { 0.0 };
    (g, r.moves.into_iter().map(|m| Move { x: m.x + o.x, y: m.y + o.y, z: m.z - dz, ..m }).collect())
}
#[test] fn gcode_files_say_what_the_moves_say() {
    let mut d = sample_job();
    d.job.origin = Origin::Centre;
    d.job.z_zero = ZZero::MachineBed;
    for i in 0..d.toolpaths.len() { measure(&mut d, i); }
    for p in post::POSTS {
        for t in &d.toolpaths {
            let (_, back) = round_trip(&d, t, p);
            // Inch files round to 0.0001 in, metric ones to 0.001 mm.
            let tol = if p.inch { 0.004 } else { 0.0011 };
            let (a, b) = (deviation(&back, &t.moves), deviation(&t.moves, &back));
            assert!(a < tol && b < tol, "{} with {}: {a:.4} / {b:.4} mm off", t.name, p.name);
            let first = back.iter().position(|m| m.kind != Kind::Rapid).unwrap();
            assert!(back[..first].iter().all(|m| m.z > 0.0), "{}: cuts before reaching the material", t.name);
            no_rapid_in_stock(&back);
        }
    }
    // The reader itself: arcs both ways, a full-circle helix, the radius form, then inches with absolute centres.
    let r = crate::gcode::read("G21 G90 G91.1\nG0 X10 Y0 Z1\nG1 Z-1 F300\nG3 X0 Y10 I-10 J0 F800\nG2 X10 Y0 I0 J-10\nG2 X10 Y0 I-10 J0 Z-3\nG3 X0 Y10 R10", 0.0005).unwrap();
    let m = &r.moves;
    assert!(r.warnings.is_empty() && m[0].kind == Kind::Rapid && m[1].z == -1.0 && r.feeds[2] == 800.0);
    let on = |m: &Move, cx: f64, cy: f64, rad: f64| ((m.x - cx).hypot(m.y - cy) - rad).abs() < 1e-6;
    assert!(m[2..].iter().all(|q| on(q, 0.0, 0.0, 10.0)), "every arc point sits on the circle");
    assert!(m.iter().any(|q| (q.x - 7.0710678).hypot(q.y - 7.0710678) < 0.15), "quarter arc passes 45 degrees");
    let helix: Vec<&Move> = m.iter().filter(|q| q.z < -1.0 && q.z >= -3.0).collect();
    assert!(helix.len() > 50 && (helix.last().unwrap().z + 3.0).abs() < 1e-9, "full circle helix");
    assert!(m.iter().filter(|q| q.z == -3.0 && q.x > 0.0 && q.y > 0.0).count() > 10, "R+ takes the short way, 90 degrees in the first quadrant");
    // R- takes the long way: 270 degrees around the other centre.
    let r = crate::gcode::read("G21 G90\nG0 X0 Y10 Z-3\nG2 X10 Y0 R-10", 0.0005).unwrap();
    assert!(r.moves.len() > 30 && r.moves[1..].iter().all(|q| on(q, 10.0, 10.0, 10.0)) && r.moves.iter().any(|q| q.x > 15.0) && r.moves.iter().any(|q| q.y > 15.0), "{:?}", r.moves.len());
    let r = crate::gcode::read("G20 G90.1\nG0 X0 Y0 Z0\nG2 X0.3937008 Y0 I0.1968504 J0 Z-0.1", 0.0005).unwrap();
    let last = r.moves.last().unwrap();
    assert!(r.moves[1..].iter().all(|q| on(q, 5.0, 0.0, 5.0) && q.y > -1e-9), "{:?}", r.moves);
    assert!((last.x - 10.0).abs() < 1e-3 && last.y.abs() < 1e-6 && (last.z + 2.54).abs() < 1e-6, "{last:?}");
    assert!(crate::gcode::read("X5", 0.01).is_err() && crate::gcode::read("G0 X0 Y0
G2 X10 Y0 I3 J0", 0.01).is_err() && crate::gcode::read("G91
G0 X1", 0.01).is_err());
}
fn profile(tabs: u32, ramp: f64) -> Operation { Operation::Profile { side: Side::Outside, start: 0.0, depth: 18.0, climb: true, allowance: 0.0, ramp, tabs, tab_len: 6.0, tab_height: 3.0, finish: Default::default() } }

#[test] fn outside_profile_keeps_part_whole() {
    let mut d = doc();
    let id = d.add("r", make::rect(Rect::new(30.0, 20.0, 70.0, 60.0), 0.0), 0);
    for (tabs, ramp) in [(0, 0.0), (4, 0.0), (4, 25.0)] {
        let m = run(&d, profile(tabs, ramp), 0, &[id]);
        no_rapid_in_stock(&m);
        let f = simulate(&d, &m, 0);
        let mut tabbed = 0;
        for i in 0..f.z.len() {
            let p = f.pos(i);
            let out = (30.0 - p.x).max(p.x - 70.0).max((20.0 - p.y).max(p.y - 60.0));
            if out < -0.02 { assert_eq!(f.z[i], 0.0, "gouge at {p:?}") }
            if (2.8..3.2).contains(&out) && (30.0..70.0).contains(&p.x) && f.z[i] > -17.9 { tabbed += 1; assert!((f.z[i] + 15.0).abs() < 0.01, "{} at {p:?}", f.z[i]) }
        }
        assert_eq!(tabbed > 0, tabs > 0);
    }
}
#[test] fn pocket_clears_floor_and_keeps_walls_and_island() {
    let mut d = doc();
    let a = d.add("o", make::rect(Rect::new(10.0, 10.0, 90.0, 70.0), 0.0), 0);
    let b = d.add("i", make::circle(Point::new(50.0, 40.0), 10.0), 0);
    for fill in [Fill::Offset, Fill::Raster] {
        let m = run(&d, Operation::Pocket { start: 0.0, depth: 5.0, fill, angle: 30.0, climb: true, allowance: 0.0, skip_tight: false }, 0, &[a, b]);
        no_rapid_in_stock(&m);
        let f = simulate(&d, &m, 0);
        for i in 0..f.z.len() {
            let p = f.pos(i);
            let wall = (p.x - 10.0).min(90.0 - p.x).min(p.y - 10.0).min(70.0 - p.y);
            let isl = p.distance(Point::new(50.0, 40.0)) - 10.0;
            if wall < -0.02 || isl < -0.05 { assert_eq!(f.z[i], 0.0, "gouge {fill:?} {p:?}") }
            let corner = (p.x - 10.0).min(90.0 - p.x) < 3.0 && (p.y - 10.0).min(70.0 - p.y) < 3.0;
            if wall > 0.1 && isl > 0.1 && !corner { assert!((f.z[i] + 5.0).abs() < 1e-4, "left {} {fill:?} {p:?}", f.z[i]) }
        }
    }
}
#[test] fn vcarve_square_meets_walls_exactly() {
    let mut d = doc();
    let id = d.add("s", make::rect(Rect::new(40.0, 30.0, 50.0, 40.0), 0.0), 0);
    let f = simulate(&d, &run(&d, Operation::VCarve { start: 0.0, flat_depth: None, from_surface: false, cleared_by: None }, 6, &[id]), 6);
    for i in 0..f.z.len() {
        let p = f.pos(i);
        let w = (p.x - 40.0).min(50.0 - p.x).min(p.y - 30.0).min(40.0 - p.y).max(0.0);
        assert!((f.z[i] as f64 + w).abs() < 0.12, "{} want {} at {p:?}", f.z[i], -w);
    }
}
#[test] fn vcarve_flat_depth_and_circle() {
    let mut d = doc();
    let id = d.add("c", make::circle(Point::new(50.0, 40.0), 15.0), 0);
    let f = simulate(&d, &run(&d, Operation::VCarve { start: 0.0, flat_depth: Some(3.0), from_surface: false, cleared_by: None }, 6, &[id]), 6);
    assert!((f.z.iter().cloned().fold(0.0, f32::min) + 3.0).abs() < 0.2);
    for i in 0..f.z.len() { let r = f.pos(i).distance(Point::new(50.0, 40.0)); if r > 15.05 { assert_eq!(f.z[i], 0.0) } if r < 11.5 { assert!(f.z[i] < -2.4, "{} at {r}", f.z[i]) } }
    let c = d.add("c", make::circle(Point::new(20.0, 20.0), 5.0), 0);
    let m = run(&d, Operation::VCarve { start: 0.0, flat_depth: None, from_surface: false, cleared_by: None }, 6, &[c]);
    assert!((m.iter().map(|m| m.z).fold(0.0, f64::min) + 5.0).abs() < 0.05);
}
#[test] fn vcarve_text_never_leaves_the_letters() {
    let mut d = doc();
    let s = text::TextSpec { text: "Rag&8".into(), family: "Arial".into(), size: 30.0, bold: true, spacing: 0.0, placement: Affine::translate((5.0, 25.0)).as_coeffs() };
    let Ok(p) = text::outline(&s) else { return };
    let id = d.add("t", p, 0);
    let mp = geom::region(&d.contours(&[id]));
    let walls = geom::Walls::new(&geom::rings(&mp));
    let f = simulate(&d, &run(&d, Operation::VCarve { start: 0.0, flat_depth: None, from_surface: false, cleared_by: None }, 5, &[id]), 5);
    let mut cut = 0;
    for i in 0..f.z.len() {
        if f.z[i] == 0.0 { continue }
        let p = f.pos(i);
        if geom::inside(&mp, p) { cut += 1 } else { assert!(walls.dist(p) < 0.08, "gouge {} mm out", walls.dist(p)) }
    }
    let cells = geom::area(&mp) / 0.0625;
    assert!(cut as f64 > cells * 0.93, "carved {cut} of {cells}");
}
#[test] fn drilling_pecks() {
    let mut d = doc();
    let id = d.add("h", make::circle(Point::new(20.0, 20.0), 2.5), 0);
    let m = run(&d, Operation::Drill { start: 0.0, depth: 12.0, peck: 4.0 }, 7, &[id]);
    assert_eq!(m.iter().filter(|m| m.kind == Kind::Plunge).map(|m| m.z).collect::<Vec<_>>(), [-4.0, -8.0, -12.0]);
}
#[test] fn relief_finish_respects_surface() {
    let mut d = doc();
    let c = Point::new(50.0, 40.0);
    let id = d.add("c", make::circle(c, 25.0), 0);
    d.relief.parts.push(Component { name: "dome".into(), source: Source::Vectors { ids: vec![id], profile: Profile::Dome, angle: 45.0 }, height: 8.0, base: 0.0, combine: Combine::Add, visible: true });
    let s = surface(&d).unwrap();
    assert!(s.at(c).abs() < 0.05 && (s.at(Point::new(5.0, 5.0)) + 8.0).abs() < 1e-3);
    let (rough, fine) = (run(&d, Operation::ReliefRough { allowance: 0.5 }, 0, &[]), run(&d, Operation::ReliefFinish { along_y: false }, 3, &[]));
    no_rapid_in_stock(&rough); no_rapid_in_stock(&fine);
    let (r, f) = (simulate(&d, &rough, 0), simulate(&d, &fine, 3));
    for i in 0..f.z.len() {
        let p = f.pos(i);
        let edge = (p.distance(c) - 25.0).abs();
        if edge < 1.5 { continue }
        let want = s.at(p);
        assert!(r.z[i] as f64 > want - 0.05, "rough gouge {} {want} {p:?}", r.z[i]);
        assert!(f.z[i] as f64 > want - 0.1, "finish gouge {} {want} {p:?}", f.z[i]);
        if edge > 4.0 { assert!((f.z[i] as f64) < want + 0.15, "finish left {} {want} {p:?}", f.z[i]) }
    }
}
#[test] fn gcode_offsets_units_and_refusals() {
    let mut d = doc();
    let id = d.add("r", make::rect(Rect::new(30.0, 20.0, 70.0, 60.0), 0.0), 0);
    let op = Operation::Engrave { start: 0.0, depth: 1.0 };
    let mut tp = Toolpath { name: "a (b)".into(), moves: Arc::new(run(&d, op.clone(), 1, &[id])), op, tool: 1, sources: vec![id], visible: true, stale: false };
    d.job.origin = Origin::Centre;
    d.job.z_zero = ZZero::MachineBed;
    let g = post::gcode(&d, &[&tp], &post::POSTS[0]).unwrap();
    assert!(g.contains("G21") && g.contains("X-20.000 Y-20.000") && g.contains("Z17.000 F400.0") && g.contains("G0 Z23.000"), "{g}");
    assert!(post::gcode(&d, &[&tp], &post::POSTS[1]).unwrap().contains("X-0.7874 Y-0.7874"));
    let mut other = tp.clone();
    other.tool = 0;
    assert!(post::gcode(&d, &[&tp, &other], &post::POSTS[0]).is_err() && post::gcode(&d, &[&tp, &other], &post::POSTS[2]).is_ok());
    tp.stale = true;
    assert!(post::gcode(&d, &[&tp], &post::POSTS[0]).is_err());
}
#[test] fn bad_settings_are_refused() {
    let mut d = doc();
    let id = d.add("r", make::rect(Rect::new(30.0, 20.0, 34.0, 24.0), 0.0), 0);
    let p = |depth| Operation::Pocket { start: 0.0, depth, fill: Fill::Offset, angle: 0.0, climb: true, allowance: 0.0, skip_tight: false };
    assert!(calculate(&d, &p(5.0), 0, &[id]).is_err(), "tool too big");
    assert!(calculate(&d, &p(50.0), 1, &[id]).is_err(), "below stock");
    assert!(calculate(&d, &p(5.0), 1, &[]).is_err(), "nothing selected");
    assert!(calculate(&d, &Operation::VCarve { start: 0.0, flat_depth: None, from_surface: false, cleared_by: None }, 0, &[id]).is_err(), "wrong cutter");
}
#[test] fn files_round_trip() {
    let dir = std::env::temp_dir().join(format!("kerf-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut d = doc();
    d.add("c", make::circle(Point::new(50.0, 40.0), 10.0), 0);
    for _ in 0..2 { d.save(&dir.join("a.kerf")).unwrap() }
    assert_eq!(Document::load(&dir.join("a.kerf")).unwrap().shapes[0].path, d.shapes[0].path);
    let paths = [d.shapes[0].path.clone()];
    io::export_svg(&dir.join("a.svg"), 100.0, 80.0, &paths).unwrap();
    io::export_dxf(&dir.join("a.dxf"), &paths).unwrap();
    for got in [io::import_svg(&dir.join("a.svg")).unwrap(), io::import_dxf(&dir.join("a.dxf")).unwrap()] {
        let b = got[0].bounding_box();
        assert!(b.center().distance(Point::new(50.0, 40.0)) < 0.02 && (b.width() - 20.0).abs() < 0.05, "{b:?}");
    }
    let f = Field { nx: 3, ny: 3, cell: 1.0, z: vec![0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0] };
    io::export_stl(&dir.join("a.stl"), &f).unwrap();
    let (r, size) = io::import_stl(&dir.join("a.stl")).unwrap();
    assert!((size[2] - 2.0).abs() < 1e-6 && r.px[r.h / 2 * r.w + r.w / 2] > 64000);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test] fn booleans_and_join() {
    let sq = |x: f64| geom::flatten(&make::rect(Rect::new(x, 0.0, x + 10.0, 10.0), 0.0), 0.1);
    for (op, a) in [(geom::Bool::Union, 150.0), (geom::Bool::Subtract, 50.0), (geom::Bool::Intersect, 50.0)] {
        assert!((geom::area(&geom::boolean(&[sq(0.0), sq(5.0)], op)) - a).abs() < 1e-3);
    }
    let l = |a: (f64, f64), b: (f64, f64)| geom::Contour { pts: vec![a.into(), b.into()], closed: false };
    let j = geom::join(vec![l((0.0, 0.0), (1.0, 0.0)), l((1.0, 1.0), (1.0, 0.0)), l((1.0, 1.0), (0.0, 0.0))], 0.01);
    assert!(j.len() == 1 && j[0].closed && j[0].pts.len() == 3, "{j:?}");
}

#[test] fn every_library_item_renders() {
    use crate::plugin::*;
    use rayon::prelude::*;
    let l = Library::load(None);
    assert!(l.errors.is_empty() && l.items.len() > 300, "{:?}", l.errors);
    let d = doc();
    let bad: Vec<String> = l.items.par_iter().filter_map(|i| match i.kind {
        ItemKind::Vector => i.vector().err(),
        ItemKind::Heightmap => i.heightmap(24).err().or_else(|| { let r = i.heightmap(24).unwrap(); (r.px.iter().max() == r.px.iter().min()).then(|| anyhow::anyhow!("flat")) }),
        ItemKind::Gadget => { let mut d = d.clone(); let id = d.add("r", make::rect(Rect::new(30.0, 20.0, 70.0, 60.0), 0.0), 0); i.gadget(&d, &[id]).err() }
    }.map(|e| format!("{}: {e:#}", i.name))).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}
#[test] fn user_plugins_load_and_are_contained() {
    use crate::plugin::*;
    let dir = std::env::temp_dir().join(format!("kerf-plug-{}", std::process::id()));
    for (n, script, body) in [("good", "a.rhai", "fn draw(a) { let p = pen(); p.rect(0.0, 0.0, a.w, 1.0); p }"), ("escape", "../good/a.rhai", ""), ("endless", "a.rhai", "fn draw(a) { loop {} }")] {
        let d = dir.join(n);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.rhai"), body).unwrap();
        std::fs::write(d.join("plugin.json"), format!(r#"{{"name":"{n}","items":[{{"kind":"vector","category":"Mine","name":"{n}","script":"{script}","params":[{{"name":"w","label":"W","default":2,"min":1,"max":3}}]}}]}}"#)).unwrap();
    }
    let l = Library::load(Some(&dir));
    let get = |n: &str| l.items.iter().find(|i| i.name == n);
    assert!((get("good").unwrap().vector().unwrap().bounding_box().height() - 0.5).abs() < 1e-9);
    assert!(get("escape").is_none() && l.errors.len() == 1);
    assert!(get("endless").unwrap().vector().is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test] fn nesting_keeps_gap_and_margin() {
    use crate::nest::*;
    let l = geom::flatten(&{ let mut p = kurbo::BezPath::new(); for (i, q) in [(0., 0.), (40., 0.), (40., 10.), (10., 10.), (10., 40.), (0., 40.)].iter().enumerate() { if i == 0 { p.move_to(*q) } else { p.line_to(*q) } } p.close_path(); p }, 0.1);
    let star = geom::flatten(&make::star(Point::new(0.0, 0.0), 14.0, 5, 0.45), 0.05);
    let parts: Vec<_> = (0..14).map(|i| if i % 2 == 0 { l.clone() } else { star.clone() }).collect();
    for turns in [1, 4, 8] {
        let o = Options { width: 200.0, height: 150.0, gap: 5.0, margin: 8.0, turns };
        let r = nest(&parts, &o);
        assert!(r.iter().all(|a| a.is_some()), "turns {turns}: {} placed", r.iter().flatten().count());
        let placed: Vec<Vec<Point>> = parts.iter().zip(&r).map(|(p, a)| p[0].pts.iter().map(|q| a.unwrap() * *q).collect()).collect();
        let walls: Vec<_> = placed.iter().map(|p| geom::Walls::new(&[geom::Contour { pts: p.clone(), closed: true }])).collect();
        for (i, p) in placed.iter().enumerate() {
            for q in p { assert!(q.x >= 8.0 - 1e-6 && q.y >= 8.0 - 1e-6 && q.x <= 192.0 + 1e-6 && q.y <= 142.0 + 1e-6, "outside {q:?}") }
            for (j, w) in walls.iter().enumerate() { if i != j { for q in p { assert!(w.dist(*q) >= 5.0 - 1e-6, "gap {} between {i} and {j}", w.dist(*q)) } } }
        }
    }
    // L shapes interlock, which bounding boxes could not do in this space.
    let o = Options { width: 60.0, height: 60.0, gap: 2.0, margin: 0.0, turns: 4 };
    assert_eq!(nest(&[l.clone(), l.clone()], &o).iter().flatten().count(), 2);
    assert_eq!(nest(&[l.clone(), l], &Options { width: 30.0, ..o }).iter().flatten().count(), 0);
    let c = |x: f64, r: f64| geom::flatten(&make::circle(Point::new(x, 0.0), r), 0.05);
    assert_eq!(group(&[c(0.0, 2.0), c(0.0, 10.0), c(30.0, 3.0), c(4.0, 1.0)]), [vec![1, 0, 3], vec![2]]);
}
fn inlay_doc() -> (Document, Vec<u64>) {
    let mut d = Document { job: Job { width: 240.0, height: 90.0, ..Default::default() }, ..Default::default() };
    // Sharp and re-entrant corners, a hole, and no left-right symmetry.
    let mut p = make::star(Point::new(45.0, 45.0), 26.0, 5, 0.5);
    p.extend(make::rect(Rect::new(55.0, 38.0, 82.0, 52.0), 0.0));
    let r = geom::rings(&geom::region(&geom::flatten(&p, 0.02)));
    let a = d.add("s", geom::to_path(&geom::rings(&geom::boolean(&r.iter().map(|c| vec![c.clone()]).collect::<Vec<_>>(), geom::Bool::Union))), 0);
    let b = d.add("h", make::circle(Point::new(43.0, 45.0), 5.0), 0);
    // Too tight for the clearing mill.
    let c = d.add("dot", make::circle(Point::new(16.0, 68.0), 3.0), 0);
    (d, vec![a, b, c])
}
/// Cuts the given toolpaths and returns the finished board.
fn board(d: &Document, pick: impl Fn(&str) -> bool) -> Field {
    let mut f = sim::stock(&d.job, 0.1);
    for t in d.toolpaths.iter().filter(|t| pick(&t.name)) { let m = calculate(d, &t.op, t.tool, &t.sources).unwrap(); no_rapid_in_stock(&m); sim::cut(&mut f, &m, &d.tools[t.tool]) }
    f
}
#[test] fn v_inlay_halves_fit_together() {
    use crate::inlay::*;
    for clear in [None, Some(1)] { for separate in [false, true] {
        let (mut d, ids) = inlay_doc();
        let (depth, glue, saw) = (4.0, 0.5, 1.5);
        let (_, other) = create(&mut d, &ids, &Kind::V { depth, glue, saw, tool: 5, clear }, separate).unwrap();
        assert_eq!(other.is_some(), separate);
        assert_eq!(d.toolpaths.iter().chain(other.iter().flat_map(|o| &o.toolpaths)).filter(|t| t.name.ends_with("clearing")).count(), if clear.is_some() { 2 } else { 0 });
        let female = board(&d, |n| n.starts_with("Inlay pocket"));
        let pd = other.as_ref().unwrap_or(&d);
        let male = board(pd, |n| n.starts_with("Inlay plug"));
        let border = pd.shapes.iter().find(|s| s.name.starts_with("Inlay plug border")).unwrap().bounds();
        let own = d.bounds(&ids).unwrap();
        let start = depth - glue;
        let region = geom::region(&d.contours(&ids));
        let walls = geom::Walls::new(&geom::rings(&region));
        let (mut wall, mut worst, mut floor) = (0, 0f64, 0);
        for i in 0..female.z.len() {
            let p = female.pos(i);
            if !own.inflate(1.0, 1.0).contains(p) { continue }
            // Turn the plug over onto the pocket.
            let q = Point::new(border.center().x - (p.x - own.center().x), border.center().y + p.y - own.center().y);
            let f = female.at(p);
            let h = -start - male.at(q);
            assert!(h >= f - 0.15, "collision {} at {p:?}", f - h);
            let deep = if geom::inside(&region, p) { walls.dist(p) / 30f64.to_radians().tan() } else { 0.0 };
            if deep < depth - 0.3 { assert!((f + deep).abs() < 0.12, "pocket wall off by {} at {p:?}", f + deep) }
            if f < -0.5 && f > -start + 0.5 { wall += 1; worst = worst.max(h - f); }
            if f < -depth + 0.02 && h < -start + 0.02 { floor += 1 }
        }
        assert!(wall > 1000 && worst < 0.25, "clear {clear:?}: wall gap {worst} over {wall}");
        assert!(floor > 1000, "no glue floor");
    } }
}
#[test] fn straight_inlay_plug_drops_in() {
    use crate::inlay::*;
    let (mut d, ids) = inlay_doc();
    let gap = 0.1;
    let (rep, _) = create(&mut d, &ids, &Kind::Straight { depth: 5.0, gap, tool: 1 }, false).unwrap();
    assert!(rep.lost > 0.0 && rep.lost < 0.05, "{}", rep.lost);
    let (female, male) = (board(&d, |n| n == "Inlay pocket"), board(&d, |n| n.starts_with("Inlay plug")));
    let (a, b) = (d.shape(rep.new[0]).unwrap().bounds(), d.shape(rep.new[1]).unwrap().bounds());
    let shape = geom::region(&d.contours(&[rep.new[1]]));
    let walls = geom::Walls::new(&geom::rings(&shape));
    let mut plug = 0;
    for i in 0..female.z.len() {
        let p = female.pos(i);
        let q = p + (b.center() - a.center());
        if !d.job_rect().contains(q) || !geom::inside(&shape, q) { continue }
        plug += 1;
        // Plug wood must be whole, and the pocket fully open around it.
        if walls.dist(q) > 0.075 { assert_eq!(male.z[male_index(&male, q)], 0.0, "plug damaged at {q:?}") }
        assert!((female.z[i] + 5.0).abs() < 1e-3, "pocket not open at {p:?}: {}", female.z[i]);
    }
    assert!(plug > 5000);
}
fn male_index(f: &Field, p: Point) -> usize { (p.y / f.cell) as usize * f.nx + (p.x / f.cell) as usize }
#[test] fn impossible_inlays_change_nothing() {
    use crate::inlay::*;
    let (mut d, ids) = inlay_doc();
    let n = (d.shapes.len(), d.toolpaths.len());
    for k in [Kind::V { depth: 4.0, glue: 0.1, saw: 1.0, tool: 5, clear: None }, Kind::V { depth: 12.0, glue: 0.5, saw: 1.0, tool: 5, clear: None }, Kind::V { depth: 4.0, glue: 0.5, saw: 1.0, tool: 0, clear: None }, Kind::Straight { depth: 30.0, gap: 0.1, tool: 1 }] { assert!(create(&mut d, &ids, &k, false).is_err()) }
    d.job.width = 100.0;
    assert!(create(&mut d, &ids, &Kind::Straight { depth: 5.0, gap: 0.1, tool: 1 }, false).is_err());
    assert_eq!(n, (d.shapes.len(), d.toolpaths.len()));
}

fn finished(side: Side, tabs: u32, ramp: f64, finish: Finish) -> Operation { Operation::Profile { side, start: 0.0, depth: 18.0, climb: true, allowance: 0.0, ramp, tabs, tab_len: 6.0, tab_height: 3.0, finish } }
/// Cuts a 40 mm square (or L shape) and checks the part is whole, its edge is fully cut, and tabs still hold it.
#[test] fn ramps_leads_and_last_pass_cut_the_same_part() {
    let square = make::rect(Rect::new(30.0, 20.0, 70.0, 60.0), 0.0);
    let ell = kurbo::BezPath::from_svg("M30 20H70V40H50V60H30Z").unwrap();
    let leads = [Lead::None, Lead::Straight { angle: 45.0 }, Lead::Circular { radius: 4.0 }];
    use rayon::prelude::*;
    let mut cases = vec![];
    for shape in [&square, &ell] { for side in [Side::Outside, Side::Inside] { for ramp in [Ramp::Smooth, Ramp::ZigZag, Ramp::Spiral] { for lead in leads { for last in [0.0, 0.5] { for rev in [false, true] { cases.push((shape, side, ramp, lead, last, rev)) } } } } } }
    cases.par_iter().for_each(|&(shape, side, ramp, lead, last, rev)| {
        let mut d = doc();
        let id = d.add("r", shape.clone(), 0);
        let f = Finish { last, last_reverse: rev, ramp, lead, lead_len: 3.0, lead_out: true, overcut: if rev { 2.0 } else { 0.0 }, ..Default::default() };
        let what = format!("{side:?} {f:?}");
        let m = calculate(&d, &finished(side, 2, 20.0, f), 1, &[id]).unwrap_or_else(|e| panic!("{e}: {what}"));
        no_rapid_in_stock(&m);
        // With ramps nothing plunges straight into the material, except down the side of a tab.
        for w in m.windows(2) { if w[1].kind == Kind::Plunge && w[0].z < 0.0 && (w[0].x - w[1].x).hypot(w[0].y - w[1].y) < 1e-6 { assert!(w[0].z - w[1].z < 1e-5 || (w[0].z + 15.0).abs() < 1e-5, "plunge {w:?} {what}") } }
        let cut = simulate(&d, &m, 1);
        let walls = geom::Walls::new(&d.contours(&[id]));
        let area = geom::region(&d.contours(&[id]));
        let (mut through, mut held) = (0, 0);
        for i in 0..cut.z.len() {
            let p = cut.pos(i);
            let waste = geom::inside(&area, p) == (side == Side::Inside);
            let l = walls.dist(p);
            if !waste && l > 0.06 { assert_eq!(cut.z[i], 0.0, "gouge at {p:?} {what}") }
            // Right beside the edge, clear of corners.
            if waste && (1.3..1.7).contains(&l) { if cut.z[i] < -17.99 { through += 1 } else { assert!(cut.z[i] <= -14.99 || side == Side::Inside, "uncut at {p:?}: {} {what}", cut.z[i]); held += 1 } }
        }
        let all = (through + held) as f64;
        assert!(held as f64 > all * 0.05 && (held as f64) < all * 0.25, "{held} of {all} held by tabs {what}");
    });
}
#[test] fn last_pass_is_thin_and_never_cuts_solid_material() {
    let mut d = doc();
    let id = d.add("r", make::rect(Rect::new(30.0, 20.0, 70.0, 60.0), 0.0), 0);
    let f = Finish { last: 0.5, ..Default::default() };
    let m = run(&d, finished(Side::Outside, 0, 0.0, f), 0, &[id]);
    // Rough passes run half a millimetre further out, then one lap at full depth on the line.
    let left = |z: f64| m.iter().filter(|q| (q.z - z).abs() < 1e-6).map(|q| q.x).fold(f64::MAX, f64::min);
    assert!((left(-3.0) - 26.5).abs() < 0.03 && (left(-15.0) - 26.5).abs() < 0.03);
    assert!(m.iter().filter(|q| q.z < -17.9).any(|q| (q.x - 27.0).abs() < 0.01));
    assert!(!m.iter().any(|q| q.z < -0.1 && q.z > -17.9 && (q.x - 27.0).abs() < 0.01 && q.y > 25.0 && q.y < 55.0));
    // The rough passes do not fit this slot, so the final size must step down instead of diving to full depth.
    let slot = d.add("slot", make::rect(Rect::new(10.0, 5.0, 60.0, 11.5), 0.0), 0);
    let m = run(&d, finished(Side::Inside, 0, 0.0, f), 0, &[slot]);
    let mut z: Vec<i64> = m.iter().filter(|q| q.z < 0.0).map(|q| (q.z * 1000.0).round() as i64).collect();
    z.sort(); z.dedup();
    assert_eq!(z, [-18000, -15000, -12000, -9000, -6000, -3000]);
}
#[test] fn ramp_angle_and_cutting_order() {
    let mut d = doc();
    let ids: Vec<u64> = [(70.0, 10.0), (10.0, 50.0), (40.0, 30.0)].map(|(x, y)| d.add("r", make::rect(Rect::new(x, y, x + 12.0, y + 12.0), 0.0), 0)).into();
    for ramp in [Ramp::Smooth, Ramp::ZigZag] {
        let m = run(&d, finished(Side::Outside, 0, 10.0, Finish { ramp, ramp_angle: Some(10.0), ..Default::default() }), 1, &ids[..1]);
        let steep = m.windows(2).filter(|w| w[1].z < w[0].z - 1e-9 && (w[0].x - w[1].x).hypot(w[0].y - w[1].y) > 1e-6).map(|w| ((w[0].z - w[1].z) / Point::new(w[0].x, w[0].y).distance(Point::new(w[1].x, w[1].y))).atan().to_degrees()).fold(0.0, f64::max);
        assert!((steep - 10.0).abs() < 0.1, "{steep}");
    }
    let first = |order| {
        let m = run(&d, finished(Side::Outside, 0, 0.0, Finish { order, ..Default::default() }), 1, &ids);
        let mut v: Vec<usize> = m.iter().filter(|q| q.z < 0.0).map(|q| if q.x < 30.0 { 1 } else if q.x < 60.0 { 2 } else { 0 }).collect();
        v.dedup(); v
    };
    assert_eq!(first(Order::Selection), [0, 1, 2]);
    assert_eq!(first(Order::LeftToRight), [1, 2, 0]);
    assert_eq!(first(Order::BottomToTop), [0, 2, 1]);
    // Leads that cannot fit are refused, not squeezed in.
    let e = calculate(&d, &finished(Side::Inside, 0, 0.0, Finish { lead: Lead::Straight { angle: 90.0 }, lead_len: 30.0, ..Default::default() }), 1, &ids).unwrap_err();
    assert!(e.to_string().contains("no room"), "{e}");
}
#[test] fn older_projects_without_finish_options_open() {
    let new = serde_json::to_value(profile(2, 5.0)).unwrap();
    let mut old = new.clone();
    old["Profile"].as_object_mut().unwrap().remove("finish").unwrap();
    assert_eq!(serde_json::from_value::<Operation>(old).unwrap(), profile(2, 5.0));
}
#[test] fn templates_and_job_sheet() {
    use crate::{sheet, template, tools::Cutter};
    let mut d = doc();
    let id = d.add("r", make::rect(Rect::new(30.0, 20.0, 70.0, 60.0), 0.0), 0);
    d.tools[0].name = "My <mill>".into();
    d.tools[0].feed = 1234.0;
    let op = finished(Side::Outside, 3, 10.0, Finish { last: 0.3, ..Default::default() });
    assert!(template::save(&d).is_err() && sheet::html(&d, "x").is_err());
    d.toolpaths.push(Toolpath { name: "Cut & go".into(), op: op.clone(), tool: 0, sources: vec![id], visible: true, moves: Default::default(), stale: true });
    assert!(sheet::html(&d, "x").is_err(), "uncalculated paths must be refused");
    let bytes = template::save(&d).unwrap();
    // Another project: the tool is added once, and the vectors come from the same layer name or the selection.
    let mut e = doc();
    assert!(template::load(&mut e, &bytes, &[]).is_err());
    assert!(e.toolpaths.is_empty() && e.tools.len() == doc().tools.len());
    let other = e.add("o", make::circle(Point::new(50.0, 40.0), 15.0), 0);
    assert_eq!(template::load(&mut e, &bytes, &[]).unwrap(), 1);
    assert_eq!(template::load(&mut e, &bytes, &[other]).unwrap(), 1);
    assert_eq!(e.tools.len(), doc().tools.len() + 1);
    let t = &e.toolpaths[1];
    assert_eq!((&t.op, &t.sources[..], e.tools[t.tool].feed, e.tools[t.tool].cutter, t.stale), (&op, &[other][..], 1234.0, Cutter::EndMill, true));
    assert!(template::load(&mut e, b"{}", &[]).is_err());
    let m = run(&d, op, 0, &[id]);
    d.toolpaths[0].moves = Arc::new(m); d.toolpaths[0].stale = false;
    let h = sheet::html(&d, "Job <1>").unwrap();
    for s in ["Job &lt;1&gt;", "Cut &amp; go", "My &lt;mill&gt;", "3 tabs, last pass", "18 mm", "1234 / 600 mm/min"] { assert!(h.contains(s), "{s}") }
    assert!(!h.contains("<mill>"));
}
/// Slope of the steepest cutting move in degrees, straight plunges into fresh material included.
fn steepest(m: &[Move]) -> f64 {
    let mut floor: std::collections::HashMap<(i64, i64), f64> = Default::default();
    let key = |q: &Move| ((q.x * 100.0).round() as i64, (q.y * 100.0).round() as i64);
    let mut worst: f64 = 0.0;
    for w in m.windows(2) {
        let xy = Point::new(w[0].x, w[0].y).distance(Point::new(w[1].x, w[1].y));
        let cut = floor.get(&key(&w[1])).copied().unwrap_or(0.0);
        // Only what lies below earlier cuts at the same place counts as fresh material.
        if w[1].z < w[0].z - 1e-6 && (xy > 1e-6 || w[1].z < cut - 1e-3) { worst = worst.max((w[0].z - w[1].z).atan2(xy).to_degrees()) }
        for q in w { let f = floor.entry(key(q)).or_insert(0.0); *f = f.min(q.z) }
    }
    worst
}
#[test] fn ramps_keep_their_slope_on_short_and_open_vectors() {
    let mut d = doc();
    let small = d.add("small", make::circle(Point::new(50.0, 40.0), 6.0), 0);
    let line = d.add("line", kurbo::BezPath::from_svg("M20 20H50").unwrap(), 0);
    let mut bad = vec![];
    for (name, id, side) in [("closed", small, Side::Inside), ("open", line, Side::On)] { for ramp in [Ramp::Smooth, Ramp::ZigZag, Ramp::Spiral] { for angle in [None, Some(1.5)] {
        let m = run(&d, finished(side, 0, 20.0, Finish { ramp, ramp_angle: angle, ..Default::default() }), 1, &[id]);
        let s = steepest(&m);
        // Spirals set their own slope from the length of the vector.
        let limit = match (ramp, angle) { (Ramp::Spiral, _) => 45.0, (_, Some(a)) => a + 0.1, _ => (3.0f64 / 20.0).atan().to_degrees() + 0.1 };
        if s > limit { bad.push(format!("{name} {ramp:?} {angle:?}: {s:.1} degrees, limit {limit:.1}")) }
    } } }
    assert!(bad.is_empty(), "{bad:#?}");
}
#[test] fn smooth_ramps_do_not_retract_between_passes() {
    let mut d = doc();
    let id = d.add("r", make::rect(Rect::new(30.0, 20.0, 70.0, 60.0), 0.0), 0);
    for ramp in [Ramp::Smooth, Ramp::ZigZag, Ramp::Spiral] {
        let m = run(&d, finished(Side::Outside, 2, 20.0, Finish { ramp, ..Default::default() }), 1, &[id]);
        let lifts = m.windows(2).filter(|w| w[1].kind == Kind::Rapid && w[0].z < 0.0).count();
        assert!(lifts <= 1, "{ramp:?} lifts {lifts} times");
    }
}
#[test] fn ramps_run_at_the_plunge_rate_and_can_follow_the_lead() {
    let mut d = doc();
    let id = d.add("r", make::rect(Rect::new(30.0, 20.0, 70.0, 60.0), 0.0), 0);
    for ramp in [Ramp::Smooth, Ramp::ZigZag, Ramp::Spiral] {
        let m = run(&d, finished(Side::Outside, 0, 20.0, Finish { ramp, ..Default::default() }), 1, &[id]);
        for w in m.windows(2) { if w[1].z < w[0].z - 1e-6 && w[1].z < 0.0 { assert_eq!(w[1].kind, Kind::Plunge, "{ramp:?} {w:?}") } }
        assert!(m.iter().any(|q| q.kind == Kind::Cut));
    }
    let f = Finish { lead: Lead::Straight { angle: 45.0 }, lead_len: 8.0, ramp_on_lead: true, ..Default::default() };
    let m = run(&d, finished(Side::Outside, 0, 20.0, f), 1, &[id]);
    let walls = geom::Walls::new(&d.contours(&[id]));
    let radius = d.tools[1].radius();
    // Every descent happens out in the waste; along the part the cutter stays level.
    for w in m.windows(2) { if w[1].z < w[0].z - 1e-6 && w[1].z < 0.0 { assert!(w.iter().any(|q| walls.dist(Point::new(q.x, q.y)) > radius + 0.1), "{w:?}") } }
    assert!(steepest(&m) < 25.0, "{}", steepest(&m));
    // With ordinary ramps the lead must not become a hidden plunge either.
    for lead in [Lead::Straight { angle: 45.0 }, Lead::Circular { radius: 6.0 }] { for ramp in [Ramp::Smooth, Ramp::ZigZag, Ramp::Spiral] {
        let m = run(&d, finished(Side::Outside, 0, 20.0, Finish { ramp, ramp_angle: Some(8.0), lead, lead_len: 6.0, lead_out: true, ..Default::default() }), 1, &[id]);
        assert!(steepest(&m) < 8.2, "{lead:?} {ramp:?} {}", steepest(&m));
    } }
    let deepest = m.iter().map(|q| q.z).fold(0.0, f64::min);
    assert!((deepest + 18.0).abs() < 1e-6);
}
