fn draw(a) {
    let h = a.height; let b = a.bend; let p = pen();
    p.move_to(-0.7, 0.0); p.quad_to(0.0, b, 0.7, 0.0); p.line_to(0.7, h); p.quad_to(0.0, h + b, -0.7, h); p.close();
    for s in [1.0, -1.0] {
        let t = pen(); let d = -h * 0.35;
        t.move_to(0.74 * s, d); t.line_to((0.74 + a.tail) * s, d - b * 0.2); t.line_to((0.74 + a.tail - a.notch) * s, d + h / 2.0 - b * 0.1); t.line_to((0.74 + a.tail) * s, d + h - b * 0.2);
        t.line_to(0.74 * s, d + h); t.close(); p.add(t);
    }
    p
}
