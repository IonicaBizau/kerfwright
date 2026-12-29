fn band(pts, w) { let l = []; let r = []; let n = pts.len(); let p = pen(); for q in pts { l.push([q[0], q[1] + w]); r.push([q[0], q[1] - w]); } r.reverse(); l.append(r); for q in l { p.line_to(q[0], q[1]); } p.close(); p }
fn draw(a) {
    let p = pen(); let w = a.width; let h = a.height;
    if a.style == 0 {
        for i in 0..a.n { let k = [[0.0, 0.0], [0.0, 1.0], [0.8, 1.0], [0.8, 0.3], [0.45, 0.3], [0.45, 0.65]]; let b = pen();
            for j in 0..5 { let s = k[j]; let e = k[j + 1]; let x0 = min(s[0], e[0]); let y0 = min(s[1], e[1]); let r = pen(); r.rect(x0 * h - w / 2.0, y0 * h - w / 2.0, abs(s[0] - e[0]) * h + w, abs(s[1] - e[1]) * h + w); b = b.union(r); }
            let f = pen(); f.rect(-w / 2.0, -w / 2.0, h * 1.15 + w, w); p = p.union(b.union(f).moved(i * h * 1.15, 0.0)); }
    } else if a.style == 1 || a.style == 2 {
        for s in 0..a.style { let v = []; for i in 0..=(a.n * 24) { let x = i / 24.0; v.push([x * h * 2.0, h * 0.5 * sin(2.0 * PI() * x + s * PI())]); } p = if s == 0 { band(v, w) } else { p.union(band(v, w)) }; }
    } else if a.style == 3 {
        for i in 0..a.n { let c = pen(); c.circle(i * h * 0.75, 0.0, h * 0.5); let d = pen(); d.circle(i * h * 0.75, 0.0, h * 0.5 - w); p = p.union(c.subtract(d)); }
    } else {
        for i in 0..a.n { let d = pen(); let x = i * h; d.move_to(x - h / 2.0, 0.0); d.line_to(x, h / 2.0); d.line_to(x + h / 2.0, 0.0); d.line_to(x, -h / 2.0); d.close(); p.add(d); p.add(d.offset(-w)); }
    }
    p
}
