fn draw(a) {
    let p = pen();
    if a.style == 0 {
        p.rect(-0.05, -0.25, 0.1, 0.35);
        for i in 0..a.tiers { let y = i * 0.8 / a.tiers; let w = a.width * (1.0 - 0.75 * i / a.tiers); let t = pen(); t.move_to(-w, y); t.quad_to(0.0, y - 0.08, w, y); t.quad_to(w * 0.3, y + 0.2, 0.0, y + 1.25 / a.tiers); t.quad_to(-w * 0.3, y + 0.2, -w, y); t.close(); p = p.union(t); }
    } else {
        let t = pen(); t.move_to(-0.14, -0.5); t.quad_to(-0.05, -0.4, -0.05, 0.1); t.line_to(0.05, 0.1); t.quad_to(0.05, -0.4, 0.14, -0.5); t.close(); p = t;
        for i in 0..a.tiers { let u = 2.0 * PI() * i / a.tiers; let c = pen(); c.circle(a.width * 0.55 * cos(u), 0.35 + 0.28 * sin(u), 0.24 + 0.05 * noise(i * 3.7, 1.5)); p = p.union(c); }
        let c = pen(); c.circle(0.0, 0.35, 0.3); p = p.union(c);
    }
    p
}
