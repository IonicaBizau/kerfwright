//! Renders every library item to PNG sheets: cargo run --release --example contact_sheet -- OUT_DIR
use kerf_core::{geom, kurbo::Point, plugin::*};
use rayon::prelude::*;
fn main() {
    let out = std::path::PathBuf::from(std::env::args().nth(1).expect("output folder"));
    let l = Library::load(None);
    println!("{} items, errors {:?}", l.items.len(), l.errors);
    const S: usize = 110;
    let t = std::time::Instant::now();
    let tiles: Vec<(ItemKind, Vec<u8>)> = l.items.par_iter().filter(|i| i.kind != ItemKind::Gadget).map(|it| {
        let mut px = vec![255u8; S * S];
        let r: anyhow::Result<()> = (|| {
            if it.kind == ItemKind::Heightmap {
                let r = it.heightmap(S - 4)?;
                for y in 0..r.h { for x in 0..r.w {
                    let q = |a: usize, b: usize| r.px[b.min(r.h - 1) * r.w + a.min(r.w - 1)] as f64 / 65535.0;
                    px[(S - 3 - y) * S + x + 2] = (110.0 + 90.0 * q(x, y) + 500.0 * (q(x + 1, y) - q(x, y)) - 500.0 * (q(x, y + 1) - q(x, y))).clamp(0.0, 255.0) as u8;
                } }
            } else {
                let mp = geom::region(&geom::flatten(&it.vector()?, 0.002));
                for y in 0..S { for x in 0..S { if geom::inside(&mp, Point::new((x as f64 + 0.5) / S as f64 * 1.08 - 0.54, 0.54 - (y as f64 + 0.5) / S as f64 * 1.08)) { px[y * S + x] = 40 } } }
            }
            Ok(())
        })();
        if let Err(e) = r { println!("FAIL {} / {}: {e:#}", it.category, it.name) }
        (it.kind, px)
    }).collect();
    println!("rendered in {:?}", t.elapsed());
    for (k, name) in [(ItemKind::Vector, "vectors"), (ItemKind::Heightmap, "heightmaps")] {
        let v: Vec<_> = tiles.iter().filter(|t| t.0 == k).collect();
        let (cols, per) = (16, 160);
        for (n, page) in v.chunks(per).enumerate() {
            let rows = page.len().div_ceil(cols);
            let mut im = image::GrayImage::from_pixel((cols * S) as u32, (rows * S) as u32, image::Luma([255]));
            for (i, t) in page.iter().enumerate() { for y in 0..S { for x in 0..S { im.put_pixel(((i % cols) * S + x) as u32, ((i / cols) * S + y) as u32, image::Luma([t.1[y * S + x]])) } } }
            im.save(out.join(format!("{name}{n}.png"))).unwrap();
        }
    }
}
