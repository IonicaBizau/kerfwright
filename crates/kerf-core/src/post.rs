use crate::{cam::{Kind, Toolpath}, doc::{Document, ZZero}};
use anyhow::{Result, ensure};
use std::fmt::Write;

pub struct Post { pub name: &'static str, pub ext: &'static str, pub inch: bool, /// Can change tools within a file.
    pub changer: bool, pub header: &'static [&'static str], pub footer: &'static [&'static str], pub percent: bool }
const START: &[&str] = &["G17 G90 G94", "G40 G49 G80"];
pub const POSTS: &[Post] = &[
    Post { name: "GRBL (mm)", ext: "gcode", inch: false, changer: false, header: &["G17 G90 G94"], footer: &["M5", "M2"], percent: false },
    Post { name: "GRBL (inch)", ext: "gcode", inch: true, changer: false, header: &["G17 G90 G94"], footer: &["M5", "M2"], percent: false },
    Post { name: "LinuxCNC (mm)", ext: "ngc", inch: false, changer: true, header: START, footer: &["M5", "M2"], percent: false },
    Post { name: "Mach3 / Mach4 (mm)", ext: "tap", inch: false, changer: true, header: START, footer: &["M5", "M30"], percent: false },
    Post { name: "Mach3 / Mach4 (inch)", ext: "tap", inch: true, changer: true, header: START, footer: &["M5", "M30"], percent: false },
    Post { name: "Fanuc style (mm)", ext: "nc", inch: false, changer: true, header: START, footer: &["M5", "M30"], percent: true },
];

fn clean(s: &str) -> String { s.chars().map(|c| if c.is_ascii_alphanumeric() || " .-_/".contains(c) { c } else { ' ' }).collect() }

pub fn gcode(doc: &Document, paths: &[&Toolpath], post: &Post) -> Result<String> {
    ensure!(!paths.is_empty(), "Choose at least one toolpath to export.");
    for p in paths { ensure!(!p.stale && !p.moves.is_empty(), "\"{}\" is out of date. Recalculate it before exporting.", p.name) }
    ensure!(post.changer || paths.iter().all(|p| p.tool == paths[0].tool), "{} cannot change tools within a file. Export one tool at a time.", post.name);
    let (k, dp) = if post.inch { (1.0 / 25.4, 4) } else { (1.0, 3) };
    let o = doc.job.origin_xy();
    let dz = if doc.job.z_zero == ZZero::MachineBed { doc.job.thickness } else { 0.0 };
    let num = |v: f64| { let s = format!("{:.*}", dp, v * k); if s.trim_start_matches('-').chars().all(|c| "0.".contains(c)) { s.trim_start_matches('-').into() } else { s } };
    let mut s = String::new();
    if post.percent { s.push_str("%\nO1000\n") }
    writeln!(s, "(Made with Kerfwright)\n({})", if post.inch { "Units: inch" } else { "Units: mm" })?;
    for h in post.header { writeln!(s, "{h}")? }
    writeln!(s, "{}", if post.inch { "G20" } else { "G21" })?;
    let mut tool = None;
    let safe = num(doc.job.safe_z + dz);
    for p in paths {
        let t = &doc.tools[p.tool];
        writeln!(s, "({} - {})", clean(&p.name), clean(&t.name))?;
        writeln!(s, "G0 Z{safe}")?;
        if tool != Some(p.tool) {
            if post.changer { writeln!(s, "M5\nT{} M6", t.number)?; if post.name.starts_with("Linux") || post.percent { writeln!(s, "G43 H{}", t.number)? } }
            writeln!(s, "S{:.0} M3", t.rpm)?;
            tool = Some(p.tool);
        }
        let (mut x, mut y, mut z, mut f, mut g) = (String::new(), String::new(), safe.clone(), 0.0, 9);
        for m in p.moves.iter() {
            let (nx, ny, nz) = (num(m.x - o.x), num(m.y - o.y), num(m.z + dz));
            if nx == x && ny == y && nz == z { continue }
            let (ng, nf) = match m.kind { Kind::Rapid => (0, 0.0), Kind::Plunge => (1, t.plunge), Kind::Cut => (1, t.feed) };
            let mut l = String::new();
            if ng != g { write!(l, "G{ng} ")?; g = ng }
            if nx != x { write!(l, "X{nx} ")?; x = nx }
            if ny != y { write!(l, "Y{ny} ")?; y = ny }
            if nz != z { write!(l, "Z{nz} ")?; z = nz }
            if ng == 1 && nf != f { write!(l, "F{:.1} ", nf * k)?; f = nf }
            writeln!(s, "{}", l.trim_end())?;
        }
    }
    writeln!(s, "G0 Z{safe}")?;
    for h in post.footer { writeln!(s, "{h}")? }
    if post.percent { s.push_str("%\n") }
    Ok(s)
}
