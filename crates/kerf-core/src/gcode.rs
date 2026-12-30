//! Reads G-code back into moves, so tests can check what a machine would really do, and so files from other programs can be previewed.
use crate::cam::{Kind, Move};
use anyhow::{Result, bail, ensure};

pub struct Parsed { pub moves: Vec<Move>, pub warnings: Vec<String>, /// Feed rate written with each move, in mm/min, 0 for rapids.
    pub feeds: Vec<f64> }

/// Reads G0/G1/G2/G3 in absolute coordinates (G90), with G20/G21 units and G91.1 incremental or G90.1 absolute arc centres.
/// Arcs are cut into lines no further than `tol` mm from the true arc. Positions come back in millimetres, as written.
pub fn read(text: &str, tol: f64) -> Result<Parsed> {
    let (mut moves, mut warnings, mut feeds) = (vec![], vec![], vec![]);
    let (mut k, mut abs, mut ij_abs, mut motion, mut feed) = (1.0, true, false, None::<u8>, 0.0);
    let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
    let (mut has_pos, mut has_xy) = (false, false);
    for (n, raw) in text.lines().enumerate() {
        // Comments in brackets or after a semicolon, and program markers, carry no moves.
        let mut line = String::new();
        let mut depth = 0;
        for c in raw.chars() { match c { '(' => depth += 1, ')' => depth -= 1, ';' if depth == 0 => break, c if depth == 0 => line.push(c), _ => {} } }
        let line = line.trim().to_ascii_uppercase();
        if line.is_empty() || line == "%" || line.starts_with('O') || line.starts_with('N') && line[1..].chars().all(|c| c.is_ascii_digit()) { continue }
        let mut words: Vec<(char, f64)> = vec![];
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if c.is_whitespace() { continue }
            ensure!(c.is_ascii_alphabetic(), "Line {}: cannot read \"{raw}\".", n + 1);
            let mut num = String::new();
            while let Some(d) = chars.peek() { if d.is_ascii_digit() || *d == '.' || *d == '-' || *d == '+' { num.push(*d); chars.next(); } else { break } }
            let v: f64 = num.parse().map_err(|_| anyhow::anyhow!("Line {}: \"{c}\" has no number in \"{raw}\".", n + 1))?;
            words.push((c, v));
        }
        let (mut nx, mut ny, mut nz, mut i, mut j, mut r) = (None, None, None, None, None, None);
        let mut go = false;
        for (c, v) in words {
            match c {
                'G' => match (v * 10.0).round() as i64 {
                    0..=30 if v.fract() == 0.0 => { motion = Some(v as u8); go = true }
                    200 => k = 25.4, 210 => k = 1.0, 900 => abs = true, 910 => abs = false, 901 => ij_abs = true, 911 => ij_abs = false,
                    170 | 400 | 490 | 800 | 940 | 430 | 530..=590 | 640 => {}
                    180 | 190 => bail!("Line {}: only arcs in the XY plane (G17) are supported.", n + 1),
                    _ => warnings.push(format!("Line {}: G{v} was ignored.", n + 1)),
                },
                'X' => { nx = Some(v * k); go = true } 'Y' => { ny = Some(v * k); go = true } 'Z' => { nz = Some(v * k); go = true }
                'I' => i = Some(v * k), 'J' => j = Some(v * k), 'R' => r = Some(v * k), 'F' => feed = v * k,
                'M' | 'S' | 'T' | 'H' | 'D' | 'P' | 'K' => {}
                _ => warnings.push(format!("Line {}: {c}{v} was ignored.", n + 1)),
            }
        }
        if !go { continue }
        let Some(m) = motion else { bail!("Line {}: a move before any G0, G1, G2 or G3.", n + 1) };
        if !abs { bail!("Line {}: incremental positions (G91) are not supported.", n + 1) }
        let (x1, y1, z1) = (nx.unwrap_or(x), ny.unwrap_or(y), nz.unwrap_or(z));
        // A Z move before any X or Y happens wherever the machine was: not a place this reader can know.
        if nx.is_some() || ny.is_some() { has_xy = true }
        if !has_xy { z = z1; has_pos = true; continue }
        let mut push = |x: f64, y: f64, z: f64, kind: Kind| { moves.push(Move { x, y, z, kind }); feeds.push(if kind == Kind::Rapid { 0.0 } else { feed }) };
        match m {
            0 => push(x1, y1, z1, Kind::Rapid),
            1 => push(x1, y1, z1, Kind::Cut),
            2 | 3 => {
                ensure!(has_pos, "Line {}: an arc needs a known start position.", n + 1);
                let (cx, cy) = if i.is_some() || j.is_some() {
                    let (i, j) = (i.unwrap_or(0.0), j.unwrap_or(0.0));
                    if ij_abs { (i, j) } else { (x + i, y + j) }
                } else if let Some(rad) = r {
                    // Radius form: the centre sits off the chord, on the side the direction and sign choose.
                    let (dx, dy) = (x1 - x, y1 - y);
                    let d = (dx * dx + dy * dy).sqrt();
                    ensure!(d > 1e-9 && d <= 2.0 * rad.abs() + 1e-6, "Line {}: the arc radius is too small for its ends.", n + 1);
                    let h = (rad * rad - d * d / 4.0).max(0.0).sqrt();
                    let s = if (m == 2) == (rad > 0.0) { 1.0 } else { -1.0 };
                    // Clockwise arcs keep their centre on the right of the chord.
                    ((x + x1) / 2.0 + s * h * dy / d, (y + y1) / 2.0 - s * h * dx / d)
                } else { bail!("Line {}: an arc needs I and J or R.", n + 1) };
                let (r0, r1) = ((x - cx).hypot(y - cy), (x1 - cx).hypot(y1 - cy));
                ensure!((r0 - r1).abs() <= 0.005f64.max(0.001 * r0) && r0 > 1e-6, "Line {}: the arc's start and end are {:.4} mm apart in radius.", n + 1, (r0 - r1).abs());
                let a0 = (y - cy).atan2(x - cx);
                let a1 = (y1 - cy).atan2(x1 - cx);
                let tau = std::f64::consts::TAU;
                let mut sweep = if m == 3 { (a1 - a0).rem_euclid(tau) } else { -((a0 - a1).rem_euclid(tau)) };
                if sweep.abs() < 1e-9 { sweep = if m == 3 { tau } else { -tau } }
                let steps = ((sweep.abs() / (2.0 * (1.0 - tol / r0).clamp(-1.0, 1.0).acos())).ceil() as usize).max(1);
                for s in 1..=steps {
                    let t = s as f64 / steps as f64;
                    let a = a0 + sweep * t;
                    let (px, py) = if s == steps { (x1, y1) } else { (cx + r0 * a.cos(), cy + r0 * a.sin()) };
                    push(px, py, z + (z1 - z) * t, Kind::Cut);
                }
            }
            _ => bail!("Line {}: G{m} is not a move this reader knows.", n + 1),
        }
        x = x1; y = y1; z = z1; has_pos = true;
    }
    Ok(Parsed { moves, warnings, feeds })
}
