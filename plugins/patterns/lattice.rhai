fn cell(n, r, turn) { let p = pen(); for i in 0..n { let t = 2.0 * PI() * i / n + turn; p.line_to(r * cos(t), r * sin(t)); } p.close(); p }
fn draw(a) {
    let p = pen(); let six = a.sides == 6 || a.sides == 3; let s = 1.0 / a.n;
    let c = if a.sides == 0 { let q = pen(); q.circle(0.0, 0.0, s * 0.5 - a.wall * s); q } else if six { cell(a.sides, s / sqrt(3.0) - a.wall * s, PI() / 2.0) } else { cell(a.sides, s * 0.7071 - a.wall * s, PI() * a.turn) };
    let dy = if a.sides == 4 && a.turn > 0.1 { s } else { s * 0.866 };
    let rows = (1.0 / dy).floor().to_int();
    for j in 0..rows { for i in 0..a.n { let x = i * s + if j % 2 == 1 && dy != s { s / 2.0 } else { 0.0 }; p.add(c.moved(x, j * dy)); } }
    p
}
