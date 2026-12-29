fn height(x, y, a) {
    let h = if a.ratio < 1.0 { a.ratio } else { 1.0 }; 
    let qx = abs(x) - (1.0 - a.round); let qy = abs(y) - (h - a.round); let ox = max(qx, 0.0); let oy = max(qy, 0.0);
    let d = a.round - sqrt(ox * ox + oy * oy) - min(max(qx, qy), 0.0); if d <= 0.0 { return 0.0; }
    let t = clamp(d / a.edge, 0.0, 1.0);
    if a.style == 0 { return sqrt(1.0 - (1.0 - t) * (1.0 - t)); }
    if a.style == 1 { return if d < a.edge * 0.35 { 0.35 } else { 0.35 + 0.65 * smoothstep(0.35, 1.0, t); }; }
    if a.style == 2 { return 1.0 - smoothstep(0.25, 1.0, t); }
    if a.style == 3 { return if t < 1.0 { 0.5 + 0.5 * sin(PI() * t * 3.0 - PI() / 2.0) } else { 0.6 }; }
    smoothstep(0.0, 1.0, t) * 0.6 + 0.4 * smoothstep(1.2, 2.2, d / a.edge)
}
