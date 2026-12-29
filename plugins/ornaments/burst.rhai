fn draw(a) {
    let pts = []; let k = a.n * 24;
    let p = pen();
    for i in 0..k {
        let t = 2.0 * PI() * i / k; let c = cos(t * a.n);
        let m = abs(c) ** a.sharp; let s = if c < 0.0 { 0.0 - m } else { m };
        let r = 1.0 - a.depth * (0.5 - 0.5 * s); let u = t + a.twist * r;
        p.line_to(r * cos(u), r * sin(u));
    }
    p.close();
    if a.hole > 0.0 { p.circle(0.0, 0.0, a.hole); }
    p
}
