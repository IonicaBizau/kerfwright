fn shape(w, h, c, style) {
    let p = pen(); let x = w / 2.0; let y = h / 2.0; let k = 0.5523 * c;
    p.move_to(-x + c, -y); p.line_to(x - c, -y);
    for q in 0..4 {
        let sx = [1.0, 1.0, -1.0, -1.0][q]; let sy = [-1.0, 1.0, 1.0, -1.0][q]; let up = q % 2 == 0;
        let ax = if up { sx * (x - c) } else { sx * x }; let ay = if up { sy * y } else { sy * (y - c) };
        let bx = if up { sx * x } else { sx * (x - c) }; let by = if up { sy * (y - c) } else { sy * y };
        p.line_to(ax, ay);
        if style == 0 { if up { p.curve_to(ax + sx * k, ay, bx, by + sy * k, bx, by); } else { p.curve_to(ax, ay + sy * k, bx + sx * k, by, bx, by); } }
        else if style == 1 { if up { p.curve_to(ax, ay - sy * k, bx - sx * k, by, bx, by); } else { p.curve_to(ax - sx * k, ay, bx, by - sy * k, bx, by); } }
        else if style == 2 { p.line_to(bx, by); }
        else { p.line_to(sx * (x - c), sy * (y - c)); p.line_to(bx, by); }
    }
    p.close(); p
}
fn draw(a) {
    let p = shape(1.0, a.ratio, a.corner, a.style);
    if a.line > 0.0 { let i = p.offset(-a.line); p.add(i); if a.double > 0 { p.add(i.offset(-a.line * 0.4)); } }
    p
}
