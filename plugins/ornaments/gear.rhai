fn draw(a) {
    let p = pen(); let s = 2.0 * PI() / a.n; let r = 1.0 - a.tooth;
    for i in 0..a.n {
        let t = s * i;
        for q in [[-0.27, r], [-0.15, 1.0], [0.15, 1.0], [0.27, r]] { p.line_to(q[1] * cos(t + s * q[0]), q[1] * sin(t + s * q[0])); }
    }
    p.close(); p.circle(0.0, 0.0, a.bore);
    for i in 0..a.holes { let t = 2.0 * PI() * i / a.holes; p.circle(cos(t) * (r + a.bore) / 2.0, sin(t) * (r + a.bore) / 2.0, (r - a.bore) * 0.3); }
    p
}
