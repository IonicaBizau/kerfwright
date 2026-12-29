fn curl(turns, w, size) {
    let l = []; let r = []; let n = 60;
    for i in 0..=n {
        let t = i.to_float() / n; let g = size * (1.0 - t) ** 1.3 + 0.03; let u = t * turns * 2.0 * PI();
        let h = w * (0.25 + 0.75 * sin(PI() * (1.0 - t * 0.85)));
        l.push([(g + h) * cos(u), (g + h) * sin(u)]); r.push([(g - h * 0.6) * cos(u), (g - h * 0.6) * sin(u)]);
    }
    r.reverse(); l.append(r); let p = pen(); p.smooth(l, true); p
}
fn draw(a) {
    let c = curl(a.turns, a.width, 0.5); let p = c.moved(0.55, 0.0);
    if a.leaf > 0.0 { let q = pen(); q.move_to(1.1, 0.0); q.curve_to(1.2, 0.3 * a.leaf, 1.5, 0.35 * a.leaf, 1.7, 0.6 * a.leaf); q.curve_to(1.6, 0.1, 1.4, -0.1, 1.1, 0.0); q.close(); p = p.union(q); }
    let out = p;
    if a.fold >= 2 { out = out.union(p.scaled(-1.0, 1.0)); }
    if a.fold >= 4 { out = out.union(out.scaled(1.0, -1.0).moved(0.0, -a.width)); }
    out
}
