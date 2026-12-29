fn draw(a) {
    let p = pen(); let t = 360.0 / a.n; let w = a.width * PI() / a.n;
    for i in 0..a.n {
        let q = pen(); q.move_to(a.hub, 0.0);
        q.curve_to(mix(a.hub, 1.0, 0.35), w, mix(a.hub, 1.0, 1.0 - a.point * 0.35), w, 1.0, 0.0);
        q.curve_to(mix(a.hub, 1.0, 1.0 - a.point * 0.35), -w, mix(a.hub, 1.0, 0.35), -w, a.hub, 0.0); q.close();
        if a.inner > 0.0 { q.add(q.scaled(a.inner, a.inner * 0.7).moved((1.0 - a.inner) * 0.55, 0.0)); }
        p.add(q.rotated(t * i));
    }
    if a.hub > 0.05 { p.circle(0.0, 0.0, a.hub * 0.75); }
    if a.ring > 0.0 { p.circle(0.0, 0.0, 1.06); p.circle(0.0, 0.0, 1.06 + a.ring); }
    p
}
