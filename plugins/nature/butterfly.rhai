fn draw(a) {
    let w = pen(); w.move_to(0.03, 0.05); w.curve_to(0.15, 0.5 * a.upper, 0.55, 0.9 * a.upper, 0.95, 0.72 * a.upper); w.curve_to(1.02, 0.45, 0.7, 0.1, 0.5, 0.02);
    w.curve_to(0.85, -0.1, 0.75, -0.55 * a.lower, 0.5, -0.62 * a.lower); w.curve_to(0.3, -0.65 * a.lower, 0.12, -0.3, 0.03, -0.08); w.close();
    let h = pen(); h.circle(0.68, 0.48 * a.upper, a.spot); h.circle(0.45, 0.3 * a.upper, a.spot * 0.6); h.circle(0.5, -0.32 * a.lower, a.spot * 0.8); w = w.subtract(h);
    let p = w.union(w.scaled(-1.0, 1.0)); let b = pen(); b.move_to(0.0, -0.45); b.curve_to(0.08, -0.2, 0.07, 0.2, 0.0, 0.32); b.curve_to(-0.07, 0.2, -0.08, -0.2, 0.0, -0.45); b.close(); p = p.union(b);
    for s in [1.0, -1.0] { let f = pen(); f.move_to(0.0, 0.26); f.quad_to(0.06 * s, 0.5, 0.25 * s, 0.66); f.line_to(0.27 * s, 0.63); f.quad_to(0.1 * s, 0.48, 0.03 * s, 0.25); f.close(); p = p.union(f); }
    p
}
