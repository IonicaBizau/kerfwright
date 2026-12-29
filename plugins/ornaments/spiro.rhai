fn draw(a) {
    let p = pen(); let k = 720;
    for j in 0..a.copies {
        let r = 1.0 - j * a.gap;
        let pts = [];
        for i in 0..k {
            let t = 2.0 * PI() * i / k;
            let q = r * (1.0 - a.depth * (0.5 + 0.5 * cos(t * a.lobes + j * a.phase)));
            pts.push([q * cos(t), q * sin(t)]);
        }
        p.smooth(pts, true);
    }
    p
}
