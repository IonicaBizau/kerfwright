fn height(x, y, a) {
    let r = sqrt(x * x + y * y); let t = atan2(y, x);
    if a.style == 0 { // scallop shell
        let v = y + 0.85; let rr = sqrt(x * x + v * v) / 1.75; let u = atan2(x, v); if abs(u) > 1.05 || rr > 1.0 - 0.05 * abs(sin(u * a.n)) { return 0.0; }
        return sqrt(max(0.0, 1.0 - rr ** 3.0)) * (0.55 + 0.45 * abs(cos(u * a.n))) * (1.0 - 0.5 * (u / 1.05) ** 4.0) * smoothstep(0.0, 0.25, rr) + 0.1; }
    if a.style == 1 { // leaf
        let q = (x + 0.95) / 1.9; if q <= 0.0 || q >= 1.0 { return 0.0; } let c = a.bend * sin(PI() * q); let w = 0.55 * sin(PI() * q ** 0.75); let d = abs(y - c) / max(w, 0.001); if d >= 1.0 { return 0.0; }
        return sqrt(1.0 - d * d) * 0.55 + 0.25 * abs(sin(PI() * (q * a.n - d * w * 3.0))) * (1.0 - d) + if d * w < 0.03 { 0.25 } else { 0.0 }; }
    if a.style == 2 { // rose
        if r > 0.97 { return 0.0; } let s = fmod(log(r + 0.12) * a.n * 0.5 + t * a.bend / (2.0 * PI()) * 5.0, 1.0); let w = 0.5 + 0.5 * sin(t * 5.0 + r * 9.0);
        return (0.35 + 0.65 * (1.0 - r)) * (0.4 + 0.6 * s) * (0.85 + 0.15 * w) * smoothstep(0.97, 0.88, r); }
    if a.style == 3 { // nautilus spiral
        let g = log(max(r, 0.02)) / 0.18 - t; let f = fmod(g / (2.0 * PI()), 1.0); if r > 0.98 { return 0.0; } let c = sqrt(max(0.0, 1.0 - (2.0 * f - 1.0) ** 2.0)); return c * (0.3 + 0.7 * r) * (0.85 + 0.15 * abs(sin(t * a.n / 2.0))); }
    if a.style == 4 { let h = 0.0; for i in 0..4 { let k = 1.8 ** i; h += abs(noise(x * a.n * k * 0.4 + 11.0 * i + 20.0, y * a.n * k * 0.4 + 20.0) * 2.0 - 1.0) / k; } return smoothstep(1.0, 0.5, max(abs(x), abs(y))) * (1.6 - h) + 0.05; }
    let w = 0.72 * sqrt(max(0.0, 1.0 - (r / 0.98) ** 2.0)); // carved gourd
    w * (1.0 - a.bend * 0.6 * (1.0 - abs(cos(t * a.n / 2.0))) ) + if r < 0.12 { 0.3 * (1.0 - r / 0.12) } else { 0.0 }
}
