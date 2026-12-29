fn edge(p, x, y, dx, dy, len, n, t, male, fit) { // finger edge; outward is to the right of travel
    let s = len / n;
    for i in 0..n { let out = (i % 2 == 0) == male; let o = if out { t } else { 0.0 }; let g = if out { -fit / 2.0 } else { fit / 2.0 }; let b = if i == 0 { 0.0 } else { s * i - g }; let e = if i == n - 1 { len } else { s * (i + 1) + g };
        p.line_to(x + dx * b + dy * o, y + dy * b - dx * o); p.line_to(x + dx * e + dy * o, y + dy * e - dx * o); }
    p
}
fn side(x, y, w, h, n, t, male, fit) { let p = pen(); p.line_to(x, y); p.line_to(x + w, y); p = edge(p, x + w, y, 0.0, 1.0, h, n, t, male, fit); p.line_to(x + w, y + h); p.line_to(x, y + h); p = edge(p, x, y + h, 0.0, -1.0, h, n, t, male, fit); p.close(); p }
fn run(a, selection, job) {
    let n = a.fingers * 2 + 1; let t = a.thick; let g = a.gap; let p = pen(); let y = g; let iw = a.width - 2.0 * t; let id = a.depth - 2.0 * t;
    for k in 0..2 { p.add(side(g + t, y, iw, a.height, n, t, true, a.fit)); p.add(side(g * 2.0 + a.width + t, y, id, a.height, n, t, false, a.fit)); y += a.height + g; }
    p.rect(g, y, a.width, a.depth); p
}
