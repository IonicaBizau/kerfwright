fn height(x, y, a) {
    let r = sqrt(x * x + y * y); if r > 0.98 { return 0.0; }
    let t = atan2(y, x) + a.twist * r; let k = abs(cos(t * a.n / 2.0));
    let edge = a.reach * (1.0 - a.cut * (1.0 - k)); 
    let petal = if r < edge { sqrt(max(0.0, 1.0 - (r / edge) ** 4.0)) * (0.35 + 0.65 * k ** a.sharp) * smoothstep(0.0, 0.3, r) } else { 0.0 };
    let hub = if r < a.hub { 0.75 * sqrt(1.0 - (r / a.hub) ** 2.0) + 0.3 } else { 0.0 };
    let rim = if a.rim > 0.0 { let d = abs(r - 0.92) / a.rim; if d < 1.0 { 0.8 * sqrt(1.0 - d * d) } else { 0.0 } } else { 0.0 };
    max(max(petal, hub), rim) + 0.05
}
