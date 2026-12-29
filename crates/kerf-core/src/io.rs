use crate::{geom::{self, Contour}, relief::{Field, Raster}};
use anyhow::{Context, Result, ensure};
use kurbo::{Affine, BezPath, Point, Shape as _};
use std::{fmt::Write, path::Path};

/// Reads an SVG at 96 px per inch, flipped so Y points up.
pub fn import_svg(p: &Path) -> Result<Vec<BezPath>> {
    let tree = usvg::Tree::from_data(&std::fs::read(p)?, &usvg::Options::default(), &usvg::Resolvers::default()).context("This SVG could not be read.")?;
    let k = 25.4 / 96.0;
    let place = Affine::new([k, 0.0, 0.0, -k, 0.0, tree.size().height() as f64 * k]);
    fn walk(g: &usvg::Group, place: Affine, out: &mut Vec<BezPath>) {
        for n in g.children() {
            match n {
                usvg::Node::Group(g) => walk(g, place, out),
                usvg::Node::Path(p) if p.is_visible() => {
                    use usvg::tiny_skia_path::PathSegment as S;
                    let t = p.abs_transform();
                    let a = place * Affine::new([t.sx, t.ky, t.kx, t.sy, t.tx, t.ty].map(|v| v as f64));
                    let q = |p: usvg::tiny_skia_path::Point| a * Point::new(p.x as f64, p.y as f64);
                    let mut b = BezPath::new();
                    for s in p.data().segments() {
                        match s {
                            S::MoveTo(p) => b.move_to(q(p)), S::LineTo(p) => b.line_to(q(p)), S::QuadTo(c, p) => b.quad_to(q(c), q(p)),
                            S::CubicTo(c, d, p) => b.curve_to(q(c), q(d), q(p)), S::Close => b.close_path(),
                        }
                    }
                    out.push(b);
                }
                _ => {}
            }
        }
    }
    let mut out = vec![];
    walk(tree.root(), place, &mut out);
    ensure!(!out.is_empty(), "This SVG has no paths. Convert any text to outlines first.");
    Ok(out)
}

fn arc(c: Point, r: f64, a0: f64, sweep: f64) -> Vec<Point> {
    let n = ((sweep.abs() / (2.0 * (1.0 - (0.01 / r.max(0.011)).min(0.9)).acos())).ceil() as usize).clamp(4, 2000);
    (0..=n).map(|i| { let a = a0 + sweep * i as f64 / n as f64; Point::new(c.x + r * a.cos(), c.y + r * a.sin()) }).collect()
}
fn bulged(v: &[(f64, f64, f64)], closed: bool) -> Contour {
    let n = v.len();
    let mut pts: Vec<Point> = vec![];
    for i in 0..n {
        let (a, b) = (Point::new(v[i].0, v[i].1), Point::new(v[(i + 1) % n].0, v[(i + 1) % n].1));
        pts.push(a);
        let g = v[i].2;
        if g.abs() > 1e-9 && a != b && (closed || i + 1 < n) {
            let sweep = 4.0 * g.atan();
            let d = b - a;
            let c = a.midpoint(b) + kurbo::Vec2::new(-d.y, d.x) * ((1.0 - g * g) / (4.0 * g));
            let s = a - c;
            let mut m = arc(c, s.hypot(), s.y.atan2(s.x), sweep);
            m.pop();
            pts.extend(m.into_iter().skip(1));
        }
    }
    Contour { pts, closed }
}

/// Reads DXF outlines, joining loose lines and arcs into closed loops where they meet.
pub fn import_dxf(p: &Path) -> Result<Vec<BezPath>> {
    use dxf::{entities::EntityType as E, enums::Units as U};
    let d = dxf::Drawing::load_file(p).map_err(|e| anyhow::anyhow!("This DXF could not be read: {e}"))?;
    let k = match d.header.default_drawing_units { U::Inches => 25.4, U::Feet => 304.8, U::Centimeters => 10.0, U::Meters => 1000.0, _ => 1.0 };
    let pt = |p: &dxf::Point| Point::new(p.x, p.y);
    let mut cs = vec![];
    for e in d.entities() {
        match &e.specific {
            E::Line(l) => cs.push(Contour { pts: vec![pt(&l.p1), pt(&l.p2)], closed: false }),
            E::Circle(c) => { let mut pts = arc(pt(&c.center), c.radius, 0.0, std::f64::consts::TAU); pts.pop(); cs.push(Contour { pts, closed: true }) }
            E::Arc(a) => { let s = a.start_angle.to_radians(); let mut w = a.end_angle.to_radians() - s; if w <= 0.0 { w += std::f64::consts::TAU } cs.push(Contour { pts: arc(pt(&a.center), a.radius, s, w), closed: false }) }
            E::LwPolyline(l) => cs.push(bulged(&l.vertices.iter().map(|v| (v.x, v.y, v.bulge)).collect::<Vec<_>>(), l.is_closed())),
            E::Polyline(l) => cs.push(bulged(&l.vertices().map(|v| (v.location.x, v.location.y, v.bulge)).collect::<Vec<_>>(), l.is_closed())),
            E::Ellipse(l) => {
                let (m, r) = (kurbo::Vec2::new(l.major_axis.x, l.major_axis.y), l.minor_axis_ratio);
                let (c, minor) = (pt(&l.center), kurbo::Vec2::new(-m.y, m.x) * r);
                let mut w = l.end_parameter - l.start_parameter;
                if w <= 0.0 { w += std::f64::consts::TAU }
                cs.push(Contour { pts: (0..=128).map(|i| { let a = l.start_parameter + w * i as f64 / 128.0; c + m * a.cos() + minor * a.sin() }).collect(), closed: false })
            }
            E::Spline(s) => cs.push(Contour { pts: spline(s.degree_of_curve.max(1) as usize, &s.knot_values, &s.control_points.iter().map(pt).collect::<Vec<_>>()), closed: false }),
            _ => {}
        }
    }
    cs.retain(|c| c.pts.len() > 1);
    ensure!(!cs.is_empty(), "This DXF has no lines, arcs, circles, polylines or splines.");
    cs.iter_mut().flat_map(|c| &mut c.pts).for_each(|p| *p = Point::new(p.x * k, p.y * k));
    Ok(geom::join(cs, 0.05).iter().map(|c| geom::to_path(std::slice::from_ref(c))).collect())
}
fn spline(d: usize, k: &[f64], c: &[Point]) -> Vec<Point> {
    if c.len() <= d || k.len() < c.len() + d + 1 { return c.to_vec() }
    let (a, b, n) = (k[d], k[c.len()], c.len() * 12);
    (0..=n).map(|i| {
        let u = a + (b - a) * i as f64 / n as f64;
        let s = (d..c.len()).rev().find(|s| k[*s] <= u && k[*s] < k[*s + 1]).unwrap_or(d);
        let mut q: Vec<Point> = c[s - d..=s].to_vec();
        for r in 1..=d { for j in (r..=d).rev() { let (l, h) = (k[j + s - d], k[j + 1 + s - r]); q[j] = q[j - 1].lerp(q[j], if h > l { (u - l) / (h - l) } else { 0.0 }) } }
        q[d]
    }).collect()
}

pub fn export_svg(p: &Path, w: f64, h: f64, paths: &[BezPath]) -> Result<()> {
    let mut s = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n");
    for b in paths { writeln!(s, "<path fill=\"none\" stroke=\"black\" stroke-width=\"0.2\" d=\"{}\"/>", (Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, h]) * b.clone()).to_svg())? }
    s.push_str("</svg>\n");
    Ok(std::fs::write(p, s)?)
}
pub fn export_dxf(p: &Path, paths: &[BezPath]) -> Result<()> {
    let mut s = String::from("0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n");
    for c in paths.iter().flat_map(|b| geom::flatten(b, geom::TOL)) {
        write!(s, "0\nPOLYLINE\n8\n0\n66\n1\n70\n{}\n", c.closed as u8)?;
        for q in &c.pts { write!(s, "0\nVERTEX\n8\n0\n10\n{:.5}\n20\n{:.5}\n30\n0.0\n", q.x, q.y)? }
        s.push_str("0\nSEQEND\n8\n0\n");
    }
    s.push_str("0\nENDSEC\n0\nEOF\n");
    Ok(std::fs::write(p, s)?)
}

/// Loads a picture as heights: white is high, transparent is low.
pub fn import_image(p: &Path) -> Result<Raster> {
    let im = image::open(p).context("This picture could not be read.")?;
    let im = if im.width().max(im.height()) > 1024 { im.resize(1024, 1024, image::imageops::FilterType::Triangle) } else { im };
    let g = im.to_luma_alpha16();
    let px = g.rows().rev().flat_map(|r| r.map(|p| (p[0] as u32 * p[1] as u32 / 65535) as u16)).collect();
    Ok(Raster { w: g.width() as usize, h: g.height() as usize, px })
}

/// Turns an STL seen from above into heights. Also returns its size (x, y, z).
pub fn import_stl(p: &Path) -> Result<(Raster, [f64; 3])> {
    let b = std::fs::read(p)?;
    let mut v: Vec<[f64; 3]> = vec![];
    let n = b.get(80..84).map_or(0, |s| u32::from_le_bytes(s.try_into().unwrap()) as usize);
    if n > 0 && b.len() == 84 + n * 50 {
        for t in b[84..].chunks_exact(50) { for q in t[12..48].chunks_exact(12) { v.push([0, 4, 8].map(|i| f32::from_le_bytes(q[i..i + 4].try_into().unwrap()) as f64)) } }
    } else {
        let s = std::str::from_utf8(&b).context("This STL is damaged.")?;
        for l in s.lines().filter_map(|l| l.trim().strip_prefix("vertex")) {
            let f: Vec<f64> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            ensure!(f.len() == 3, "This STL is damaged.");
            v.push([f[0], f[1], f[2]]);
        }
    }
    ensure!(v.len() > 2 && v.iter().flatten().all(|x| x.is_finite()), "This STL has no usable triangles.");
    let lo = [0, 1, 2].map(|i| v.iter().map(|p| p[i]).fold(f64::MAX, f64::min));
    let size = [0, 1, 2].map(|i| v.iter().map(|p| p[i]).fold(f64::MIN, f64::max) - lo[i]);
    ensure!(size.iter().all(|s| *s > 1e-9), "This model is flat.");
    let k = 768.0 / size[0].max(size[1]);
    let (w, h) = ((size[0] * k).ceil().max(2.0) as usize, (size[1] * k).ceil().max(2.0) as usize);
    let mut z = vec![0f64; w * h];
    for t in v.chunks_exact(3) {
        let q = [0, 1, 2].map(|i| ((t[i][0] - lo[0]) * k, (t[i][1] - lo[1]) * k, (t[i][2] - lo[2]) / size[2]));
        let den = (q[1].1 - q[2].1) * (q[0].0 - q[2].0) + (q[2].0 - q[1].0) * (q[0].1 - q[2].1);
        if den.abs() < 1e-12 { continue }
        let span = |f: fn(&(f64, f64, f64)) -> f64, n: usize| (q.iter().map(f).fold(f64::MAX, f64::min).max(0.0) as usize, (q.iter().map(f).fold(0.0, f64::max).ceil() as usize).min(n));
        let ((x0, x1), (y0, y1)) = (span(|p| p.0, w), span(|p| p.1, h));
        for y in y0..y1 { for x in x0..x1 {
            let (px, py) = (x as f64 + 0.5 - q[2].0, y as f64 + 0.5 - q[2].1);
            let a = ((q[1].1 - q[2].1) * px + (q[2].0 - q[1].0) * py) / den;
            let b = ((q[2].1 - q[0].1) * px + (q[0].0 - q[2].0) * py) / den;
            if a >= -1e-9 && b >= -1e-9 && a + b <= 1.0 + 1e-9 { let i = y * w + x; z[i] = z[i].max(a * q[0].2 + b * q[1].2 + (1.0 - a - b) * q[2].2) }
        } }
    }
    Ok((Raster { w, h, px: z.iter().map(|z| (z.clamp(0.0, 1.0) * 65535.0) as u16).collect() }, size))
}

/// Writes a height field as a binary STL surface.
pub fn export_stl(p: &Path, f: &Field) -> Result<()> {
    let mut b = vec![0u8; 80];
    b.extend((((f.nx - 1) * (f.ny - 1) * 2) as u32).to_le_bytes());
    let v = |x: usize, y: usize| { let q = f.pos(y * f.nx + x); [q.x as f32, q.y as f32, f.z[y * f.nx + x]] };
    for y in 0..f.ny - 1 { for x in 0..f.nx - 1 {
        for t in [[v(x, y), v(x + 1, y), v(x + 1, y + 1)], [v(x, y), v(x + 1, y + 1), v(x, y + 1)]] {
            for c in [[0f32; 3], t[0], t[1], t[2]] { for q in c { b.extend(q.to_le_bytes()) } }
            b.extend([0, 0]);
        }
    } }
    Ok(std::fs::write(p, b)?)
}

pub fn bounds(paths: &[BezPath]) -> Option<kurbo::Rect> { paths.iter().map(|p| p.bounding_box()).reduce(|a, b| a.union(b)) }
