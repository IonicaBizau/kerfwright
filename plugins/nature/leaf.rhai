fn draw(a) {
    let up = []; let dn = []; let n = 80;
    for i in 0..=n {
        let t = i.to_float() / n; let e = sin(PI() * t ** a.shape) * a.width;
        let s = 1.0 - a.serrate * (0.5 + 0.5 * cos(t * a.teeth * 2.0 * PI())) * sin(PI() * t); let c = a.curve * sin(PI() * t);
        up.push([t, c + e * s]); dn.push([t, c - e * s]);
    }
    dn.reverse(); up.append(dn); let p = pen(); for q in up { p.line_to(q[0], q[1]); } p.close();
    let stem = pen(); stem.move_to(-0.22, -0.012); stem.line_to(0.03, a.curve * 0.1 - 0.012); stem.line_to(0.03, a.curve * 0.1 + 0.02); stem.line_to(-0.22, 0.02); stem.close(); p = p.union(stem);
    if a.veins > 0 {
        let v = pen(); 
        for i in 1..=a.veins { let t = 0.1 + 0.7 * i / (a.veins + 1); let c = a.curve * sin(PI() * t); let e = sin(PI() * t ** a.shape) * a.width * 0.62;
            for s in [1.0, -1.0] { v.move_to(t, c + s * 0.015); v.line_to(t + e * 0.8, c + s * e); v.line_to(t + 0.035, c + s * 0.015); v.close(); } }
        p = p.subtract(v);
    }
    p
}
