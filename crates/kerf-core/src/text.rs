use kurbo::{Affine, BezPath, Point};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Text stays editable: outlines are rebuilt from this and `placement`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextSpec { pub text: String, pub family: String, pub size: f64, pub bold: bool, pub spacing: f64, pub placement: [f64; 6] }

static FONTS: LazyLock<fontdb::Database> = LazyLock::new(|| { let mut d = fontdb::Database::new(); d.load_system_fonts(); d });

pub fn families() -> Vec<String> {
    let mut v: Vec<String> = FONTS.faces().filter_map(|f| f.families.first().map(|x| x.0.clone())).filter(|n| !n.starts_with('.')).collect();
    v.sort(); v.dedup();
    v
}

struct Pen(BezPath, Affine);
impl ttf_parser::OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) { let p = self.p(x, y); self.0.move_to(p) }
    fn line_to(&mut self, x: f32, y: f32) { let p = self.p(x, y); self.0.line_to(p) }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) { let (p, q) = (self.p(a, b), self.p(x, y)); self.0.quad_to(p, q) }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) { let (p, q, r) = (self.p(a, b), self.p(c, d), self.p(x, y)); self.0.curve_to(p, q, r) }
    fn close(&mut self) { self.0.close_path() }
}
impl Pen { fn p(&self, x: f32, y: f32) -> Point { self.1 * Point::new(x as f64, y as f64) } }

pub fn outline(s: &TextSpec) -> anyhow::Result<BezPath> {
    use fontdb::{Family, Query, Weight};
    let q = Query { families: &[Family::Name(&s.family), Family::SansSerif], weight: if s.bold { Weight::BOLD } else { Weight::NORMAL }, ..Default::default() };
    let id = FONTS.query(&q).or_else(|| FONTS.faces().next().map(|f| f.id)).ok_or_else(|| anyhow::anyhow!("No usable fonts are installed."))?;
    FONTS.with_face_data(id, |data, idx| -> anyhow::Result<BezPath> {
        let face = ttf_parser::Face::parse(data, idx)?;
        let k = s.size / face.units_per_em() as f64;
        let line = (face.height() as f64 + face.line_gap() as f64) * k;
        let mut pen = Pen(BezPath::new(), Affine::IDENTITY);
        for (row, l) in s.text.lines().enumerate() {
            let mut x = 0.0;
            for ch in l.chars() {
                let g = face.glyph_index(ch).unwrap_or(ttf_parser::GlyphId(0));
                pen.1 = Affine::translate((x, -line * row as f64)) * Affine::scale(k);
                face.outline_glyph(g, &mut pen);
                x += face.glyph_hor_advance(g).unwrap_or(0) as f64 * k + s.spacing;
            }
        }
        Ok(Affine::new(s.placement) * pen.0)
    }).ok_or_else(|| anyhow::anyhow!("The font could not be read."))?
}
