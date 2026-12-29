fn draw(a) {
    let d = pen(); d.circle(0.0, 0.0, 1.0); let g = pen(); g.line_to(-1.2, -1.2);
    let k = 60;
    for i in 0..=k {
        let x = -1.2 + 2.4 * i / k;
        let y = if a.style == 0 { let r = 0.0; for j in 0..a.n { let c = -0.8 + 1.6 * (j + 0.5) / a.n; r = max(r, a.height * (0.6 + 0.4 * noise(j * 5.3, 0.5)) * 2.0 - abs(x - c) * a.steep); } -0.45 + r } else { -0.3 + a.height * 0.25 * sin(x * a.n * PI()) };
        g.line_to(x, y);
    }
    g.line_to(1.2, -1.2); g.close(); let land = g.intersect(d.offset(-0.08));
    let p = d; p.add(d.offset(-0.05)); let s = pen(); s.circle(a.sun, 0.45, 0.2); s = s.subtract(land.offset(0.03)); p.add(s); p.add(land); 
    if a.style == 1 { for j in 1..3 { let w = g.moved(0.1 * j, -0.2 * j).intersect(d.offset(-0.08)); p.add(w); } }
    p
}
