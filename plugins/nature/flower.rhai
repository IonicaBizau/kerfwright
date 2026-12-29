fn draw(a) {
    let p = pen(); let q = pen(); let w = a.width;
    q.move_to(0.0, 0.0); q.curve_to(0.3, w, 0.8, w * 1.2, 1.0, w * a.notch); q.quad_to(1.0 - a.notch * 0.35, 0.0, 1.0, -w * a.notch); q.curve_to(0.8, -w * 1.2, 0.3, -w, 0.0, 0.0); q.close();
    for i in 0..a.n { p = p.union(q.rotated(90.0 + 360.0 * i / a.n)); }
    let c = pen(); c.circle(0.0, 0.0, a.eye); p = p.subtract(c); let d = pen(); d.circle(0.0, 0.0, a.eye * 0.72); p = p.union(d);
    if a.stem > 0.0 {
        let s = pen(); s.move_to(-0.04, -0.4); s.quad_to(0.1, -1.0, -0.04, -a.stem); s.line_to(0.05, -a.stem); s.quad_to(0.2, -1.0, 0.04, -0.4); s.close();
        let l = pen(); l.move_to(0.05, -a.stem * 0.8); l.curve_to(0.3, -a.stem * 0.85, 0.7, -a.stem * 0.7, 0.8, -a.stem * 0.5); l.curve_to(0.5, -a.stem * 0.5, 0.2, -a.stem * 0.55, 0.05, -a.stem * 0.8); l.close();
        p = p.union(s).union(l);
    }
    p
}
