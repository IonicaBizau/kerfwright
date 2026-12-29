fn fbm(x, y) { noise(x, y) * 0.55 + noise(x * 2.1 + 7.0, y * 2.1) * 0.3 + noise(x * 4.3, y * 4.3 + 3.0) * 0.15 }
fn height(x, y, a) {
    let n = a.scale; let s = a.style; let u = x * n; let v = y * n * a.stretch;
    if s == 0 { let d = u + a.warp * 2.0 * noise(x * 2.0 + 5.0, y * 0.7 + 5.0) * 3.0; let g = fmod(d + 0.15 * noise(u * 3.0, v * 0.3 + 9.0), 1.0); return g * 0.7 + 0.3 * noise(u * 8.0, v * 0.6 + 50.0); }
    if s == 1 { let i = u.floor(); let j = v.floor(); let f = u - i; let g = v - j; let o = fmod(i + j, 2.0) < 0.5; let along = if o { f } else { g }; let across = if o { g } else { f }; return sin(PI() * along) ** 0.6 * (0.45 + 0.55 * sqrt(max(0.0, 1.0 - (2.0 * across - 1.0) ** 2.0))); }
    if s == 2 { let j = v.floor(); let f = fmod(u / 2.0 + 0.5 * fmod(j, 2.0), 1.0); let g = v - j; let e = min(min(f, 1.0 - f) * 2.0, min(g, 1.0 - g)); return smoothstep(0.03, 0.12, e) * (0.7 + 0.3 * fbm(x * 9.0 + 20.0, y * 9.0 + 20.0)); }
    if s == 3 { let m = 9.0; let i = u.floor(); let j = v.floor(); for p in -1..=1 { for q in -1..=1 { let cx = i + p + 0.5 + a.warp * (noise((i + p) * 7.1 + 90.0, (j + q) * 3.3 + 90.0) - 0.5); let cy = j + q + 0.5 + a.warp * (noise((i + p) * 2.9 + 40.0, (j + q) * 8.7 + 40.0) - 0.5); m = min(m, (u - cx) ** 2.0 + (v - cy) ** 2.0); } } return min(1.0, sqrt(m) * 1.2); }
    if s == 4 { return 0.5 + 0.5 * sin(2.0 * PI() * (u * 0.5 + a.warp * noise(x * 2.5 + 10.0, y * 2.5 + 10.0) * 2.0)); }
    if s == 5 { return abs(sin(PI() * (u + v) / 2.0)) * abs(sin(PI() * (u - v) / 2.0)); }
    if s == 6 { let b = 0.0; for k in 0..3 { let j = v.floor() + k; let f = fmod(u + 0.5 * fmod(j, 2.0), 1.0) - 0.5; let d = v - j + 1.0; let r = sqrt(f * f + (d - 1.0) ** 2.0 * 0.45); if r < 0.62 && d < 2.0 && b == 0.0 { b = 0.35 + 0.65 * (1.0 - r / 0.62) + 0.12 * (2.0 - d); } } return b; }
    let q = fbm(u + 30.0 + a.warp * fbm(u + 60.0, v + 60.0) * 3.0, v + 30.0); if s == 8 { return 1.0 - abs(2.0 * q - 1.0); } q
}
