fn draw(a) {
    let p = pen(); let leaf = pen();
    leaf.move_to(0.0, 0.0); leaf.curve_to(a.leaf * 0.3, a.leaf * a.fat, a.leaf * 0.8, a.leaf * a.fat * 0.7, a.leaf, 0.0); leaf.curve_to(a.leaf * 0.8, -a.leaf * a.fat * 0.7, a.leaf * 0.3, -a.leaf * a.fat, 0.0, 0.0); leaf.close();
    let span = 180.0 - a.open;
    for i in 0..a.n {
        let t = span * (i + 0.5) / a.n; let u = (t - 90.0).to_radians();
        for s in [1.0, -1.0] { for o in [a.angle, -a.angle] {
            let l = leaf.rotated(t + o).moved(cos(u), sin(u)); p.add(if s > 0.0 { l } else { l.scaled(-1.0, 1.0) });
        } }
    }
    p
}
