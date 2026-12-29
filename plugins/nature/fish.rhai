fn draw(a) {
    let p = pen(); let f = a.fat; p.move_to(-0.55, 0.0); p.curve_to(-0.3, f, 0.35, f * 1.3, 0.6, 0.0); p.curve_to(0.35, -f * 1.3, -0.3, -f, -0.55, 0.0); p.close();
    let t = pen(); t.move_to(-0.42, 0.0); t.quad_to(-0.7, 0.1, -0.85, a.tail); t.quad_to(-0.72, 0.0, -0.85, -a.tail); t.quad_to(-0.7, -0.1, -0.42, 0.0); t.close();
    let d = pen(); d.move_to(-0.2, f * 0.5); d.quad_to(-0.15, f + a.fin, 0.1, f + a.fin); d.quad_to(0.1, f * 0.9, 0.3, f * 0.5); d.close();
    p = p.union(t).union(d); let c = pen(); c.circle(0.4, f * 0.25, 0.035);
    for i in 0..a.stripes { let x = 0.2 - i * 0.14; let s = pen(); s.move_to(x, f * 0.55); s.quad_to(x + 0.09, 0.0, x, -f * 0.55); s.quad_to(x + 0.045, 0.0, x, f * 0.55); s.close(); c.add(s); }
    p.subtract(c)
}
