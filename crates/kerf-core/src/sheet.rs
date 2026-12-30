//! A printable summary of the job for use at the machine: one web page with nothing external.
use crate::{cam::Operation, doc::{Document, ZZero}};
use anyhow::{Result, ensure};
use std::fmt::Write;

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
pub fn time(s: f64) -> String { let m = (s / 60.0).round() as i64; if s < 60.0 { format!("{s:.0} s") } else if m < 60 { format!("{m} min") } else { format!("{} h {:02} min", m / 60, m % 60) } }

pub fn html(doc: &Document, title: &str) -> Result<String> {
    let v: Vec<_> = doc.toolpaths.iter().filter(|t| t.visible).collect();
    ensure!(!v.is_empty(), "Tick at least one toolpath to put on the job sheet.");
    for t in &v { ensure!(!t.stale && !t.moves.is_empty(), "\"{}\" needs calculating first.", t.name) }
    let (j, k, u) = (&doc.job, doc.job.units.scale(), doc.job.units.label());
    let n = |v: f64| format!("{}", (v / k * 1e3).round() / 1e3);
    let len = |v: f64| format!("{} {u}", n(v));
    let mut s = String::new();
    write!(s, "<!DOCTYPE html><html lang=\"en\"><meta charset=\"utf-8\"><title>{0}</title><style>body{{font:14px/1.45 system-ui,sans-serif;color:#1c222a;max-width:960px;margin:24px auto;padding:0 16px}}h1{{font-size:22px;margin:0 0 12px}}h2{{font-size:16px;margin:24px 0 8px}}table{{border-collapse:collapse;width:100%}}th,td{{text-align:left;padding:5px 8px;border-bottom:1px solid #cad0d6;vertical-align:top}}svg{{width:100%;max-height:420px;border:1px solid #cad0d6}}tr{{break-inside:avoid}}</style><h1>{0}</h1>", esc(title))?;
    write!(s, "<table><tr><th>Material<td>{} x {} x {}<tr><th>XY datum<td>{}<tr><th>Z zero<td>{}<tr><th>Safe Z<td>{} above the material surface</table>", len(j.width), len(j.height), len(j.thickness), j.origin.label(), if j.z_zero == ZZero::StockTop { "Material surface" } else { "Machine bed" }, len(j.safe_z))?;
    // Y runs upwards on the machine and downwards on the page.
    let pad = j.width.max(j.height) * 0.03;
    write!(s, "<h2>Layout</h2><svg viewBox=\"{:.2} {:.2} {:.2} {:.2}\"><g fill=\"none\" stroke=\"#1c222a\" stroke-width=\"1.2\" transform=\"matrix(1 0 0 -1 0 {})\"><rect width=\"{}\" height=\"{}\" vector-effect=\"non-scaling-stroke\"/>", -pad, -pad, j.width + 2.0 * pad, j.height + 2.0 * pad, j.height, j.width, j.height)?;
    let mut ids: Vec<u64> = v.iter().flat_map(|t| t.sources.clone()).collect();
    ids.sort(); ids.dedup();
    for q in ids.iter().filter_map(|i| doc.shape(*i)) { write!(s, "<path d=\"{}\" vector-effect=\"non-scaling-stroke\"/>", q.path.to_svg())? }
    let o = j.origin_xy();
    write!(s, "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" stroke=\"#be2020\" vector-effect=\"non-scaling-stroke\"/></g></svg>", o.x, o.y, pad / 2.0)?;
    s.push_str("<h2>Toolpaths, in cutting order</h2><table><tr><th>#<th>Name<th>Type<th>Tool<th>Deepest cut<th>Feed / plunge<th>Spindle<th>Time");
    let mut total = 0.0;
    for (i, t) in v.iter().enumerate() {
        let (tool, st) = (&doc.tools[t.tool], t.stats(&doc.tools[t.tool]));
        total += st.seconds;
        let mut kind = t.op.label().to_string();
        if let Operation::Profile { tabs, finish, .. } = &t.op { if *tabs > 0 { write!(kind, ", {tabs} tabs")? } if finish.last > 0.0 { kind += ", last pass" } }
        write!(s, "<tr><td>{}<td>{}<td>{}<td>T{} {}<td>{}<td>{} / {} {u}/min<td>{:.0} rpm<td>{}", i + 1, esc(&t.name), kind, tool.number, esc(&tool.name), len(-st.deepest), n(tool.feed), n(tool.plunge), tool.rpm, time(st.seconds))?;
    }
    write!(s, "</table><p><strong>Estimated time: {}</strong>, without acceleration and tool changes.<p>Check the preview and run an air cut above the material before cutting.</html>", time(total))?;
    Ok(s)
}
