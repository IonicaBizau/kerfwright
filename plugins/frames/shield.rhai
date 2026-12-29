fn draw(a) {
    let p = pen(); p.move_to(0.0, -a.height);
    p.curve_to(0.5 * a.belly, -a.height * 0.75, 0.5, -a.height * 0.45, 0.5, 0.0);
    p.line_to(0.5, a.shoulder); p.quad_to(0.25, a.shoulder - a.dip, 0.0, a.shoulder + a.peak);
    p.quad_to(-0.25, a.shoulder - a.dip, -0.5, a.shoulder); p.line_to(-0.5, 0.0);
    p.curve_to(-0.5, -a.height * 0.45, -0.5 * a.belly, -a.height * 0.75, 0.0, -a.height); p.close();
    if a.line > 0.0 { p.add(p.offset(-a.line)); }
    p
}
