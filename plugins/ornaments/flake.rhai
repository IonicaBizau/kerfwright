fn draw(a) {
    let arm = pen(); let w = a.width; arm.rect(0.0, -w / 2.0, 1.0, w);
    for i in 1..=a.twigs {
        let x = i.to_float() / (a.twigs + 1); let l = a.length * (1.0 - x * a.taper);
        let twig = pen(); twig.rect(0.0, -w * 0.4, l, w * 0.8);
        arm = arm.union(twig.rotated(a.angle).moved(x, 0.0)).union(twig.rotated(-a.angle).moved(x, 0.0));
    }
    let p = pen(); p.circle(0.0, 0.0, w * 1.5);
    for i in 0..a.arms { p = p.union(arm.rotated(360.0 * i / a.arms)); }
    p
}
