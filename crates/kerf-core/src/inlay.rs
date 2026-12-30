//! Matching inlay pockets and plugs.
//!
//! V inlay: the pocket is V-carved to `depth`. The plug is the mirror image, carved from its background
//! with the V meeting the outline `depth - glue` below the surface. Turned over, both walls have the
//! same slope at the same place, so they meet along their whole height and leave `glue` at the bottom.
use crate::{cam::{Fill, MAX_RIDGE, Operation, Side, Toolpath}, doc::{Document, Layer}, geom::{self, Contour}, tools::Cutter};
use anyhow::{Result, ensure};
use kurbo::{Affine, BezPath, Rect, Shape as _};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// Straight walls cut with one end mill. `gap` is the clearance on each side.
    Straight { depth: f64, gap: f64, tool: usize },
    /// `saw` is the space left between the two boards. `clear` is an optional end mill for the flat areas.
    V { depth: f64, glue: f64, saw: f64, tool: usize, clear: Option<usize> },
}
pub struct Report { /// Share of the design too fine for the cutter, 0..1.
    pub lost: f64, pub new: Vec<u64> }

fn path(name: &str, op: Operation, tool: usize, sources: Vec<u64>) -> Toolpath { Toolpath { name: name.into(), op, tool, sources, visible: true, moves: Default::default(), stale: true } }

/// Adds the pocket to `doc`. The plug goes beside it, or into the returned project when `separate`.
pub fn create(doc: &mut Document, ids: &[u64], kind: &Kind, separate: bool) -> Result<(Report, Option<Document>)> {
    let cs: Vec<Contour> = doc.contours(ids).into_iter().filter(|c| c.closed).collect();
    ensure!(!cs.is_empty(), "Select one or more closed vectors for the inlay.");
    let shape = geom::region(&cs);
    let full = geom::area(&shape);
    ensure!(full > 0.0, "The selected vectors enclose no area.");
    let thick = doc.job.thickness;
    let layer = doc.shape(ids[0]).map_or(0, |s| s.layer);
    let mut d = doc.clone();
    let mut new = vec![];
    let mut lost = 0.0;

    // Work out the plug outlines first, still in the pocket's position.
    let (mut plug, reach, mirror): (Vec<(&str, BezPath)>, f64, bool) = match *kind {
        Kind::Straight { depth, gap, tool } => {
            let t = d.tools.get(tool).ok_or_else(|| anyhow::anyhow!("Choose a tool."))?.clone();
            ensure!(t.cutter == Cutter::EndMill, "A straight inlay needs an end mill.");
            ensure!(depth > 0.0 && depth < thick, "The pocket must be shallower than the stock.");
            ensure!(gap >= 0.0 && gap < t.radius(), "The fit gap must be smaller than the cutter's radius.");
            // Round every corner to the cutter so pocket and plug share one outline.
            let r = t.radius() * 1.01;
            let open = geom::offset(&geom::offset(&shape, -r), 2.0 * r);
            let fit = geom::offset(&open, -r);
            ensure!(geom::area(&fit) > 0.0, "{} is too large for this design.", t.name);
            lost = (1.0 - geom::area(&geom::boolean(&[geom::rings(&fit), geom::rings(&shape)], geom::Bool::Intersect)) / full).max(0.0);
            let id = d.add("Inlay pocket", geom::to_path(&geom::rings(&fit)), layer);
            new.push(id);
            d.toolpaths.push(path("Inlay pocket", Operation::Pocket { start: 0.0, depth, fill: Fill::Offset, angle: 0.0, climb: true, allowance: 0.0, skip_tight: false }, tool, vec![id]));
            let p = geom::rings(&geom::offset(&fit, -gap));
            ensure!(!p.is_empty(), "The design is too fine for this fit gap.");
            (vec![("Inlay plug", geom::to_path(&p))], t.diameter + 2.0, false)
        }
        Kind::V { depth, glue, saw, tool, clear } => {
            let t = d.tools.get(tool).ok_or_else(|| anyhow::anyhow!("Choose a tool."))?.clone();
            let Cutter::VBit { angle } = t.cutter else { anyhow::bail!("A V inlay needs a V-bit.") };
            let tan = (angle.to_radians() / 2.0).tan();
            ensure!(depth > glue, "The pocket must be deeper than the glue space.");
            // The plug must clear the small ridges the V-bit leaves on the pocket floor.
            ensure!(glue >= MAX_RIDGE + 0.05 - 1e-9, "The glue space must be at least {:.1} mm so the plug can seat fully.", MAX_RIDGE + 0.05);
            ensure!(saw > 0.0, "The gap between the boards must be above zero.");
            let start = depth - glue;
            ensure!(depth < thick && start + saw < thick, "The inlay is deeper than the stock.");
            ensure!(depth.max(start + saw) * tan <= t.radius() + 1e-9, "{} is too small for this depth. It can cut {:.2} mm deep at most.", t.name, t.radius() / tan);
            let mill = clear.map(|c| d.tools.get(c).filter(|t| t.cutter == Cutter::EndMill).cloned().ok_or_else(|| anyhow::anyhow!("Clearing needs an end mill."))).transpose()?;
            let cleared_by = mill.as_ref().map(|m| m.diameter);
            let room = mill.as_ref().map_or(t.diameter, |m| m.diameter) + 2.0 * saw * tan + 2.0;
            let area = |allowance, depth| Operation::Pocket { start: 0.0, depth, fill: Fill::Offset, angle: 0.0, climb: true, allowance, skip_tight: true };
            if let (Some(c), Some(m)) = (clear, &mill) {
                // Small designs may have no flat wide enough for the end mill; the V-bit then does it all.
                if !geom::rings(&geom::offset(&shape, -(depth * tan + m.radius()))).is_empty() { d.toolpaths.push(path("Inlay pocket clearing", area(depth * tan, depth), c, ids.to_vec())) }
            }
            d.toolpaths.push(path("Inlay pocket", Operation::VCarve { start: 0.0, flat_depth: Some(depth), from_surface: false, cleared_by }, tool, ids.to_vec()));
            let p = geom::to_path(&geom::rings(&shape));
            let border = p.bounding_box().inflate(room, room);
            (vec![("Inlay plug", p), ("Inlay plug border", border.to_path(0.01))], start * tan + 1.0, true)
        }
    };

    let own = plug.iter().map(|p| p.1.bounding_box()).reduce(|a, b| a.union(b)).unwrap();
    if mirror { let c = own.center().x; plug.iter_mut().for_each(|p| p.1.apply_affine(Affine::new([-1.0, 0.0, 0.0, 1.0, 2.0 * c, 0.0]))) }
    let stock = Rect::new(0.0, 0.0, d.job.width, d.job.height);
    let need = own.inflate(reach, reach);
    let shift = if separate { stock.center() - own.center() } else {
        let used: Vec<Rect> = d.shapes.iter().map(|s| s.bounds()).collect();
        let near = d.bounds(ids).unwrap();
        let (cx, cy) = (near.center().x - need.center().x, near.center().y - need.center().y);
        [(near.x1 - need.x0 + reach, cy), (near.x0 - need.x1 - reach, cy), (cx, near.y0 - need.y1 - reach), (cx, near.y1 - need.y0 + reach)].into_iter().map(kurbo::Vec2::from)
            .find(|v| { let r = need + *v; stock.union(r) == stock && !used.iter().any(|u| u.x0 < r.x1 && u.x1 > r.x0 && u.y0 < r.y1 && u.y1 > r.y0) })
            .ok_or_else(|| anyhow::anyhow!("There is no room for the plug beside the design. Use larger stock or save the plug as its own project."))?
    };
    let fits = need + shift;
    ensure!(stock.union(fits) == stock, "The plug needs stock of at least {:.0} x {:.0} mm.", need.width(), need.height());

    let mut other = separate.then(|| Document { job: d.job.clone(), tools: d.tools.clone(), ..Default::default() });
    let target = other.as_mut().unwrap_or(&mut d);
    let layer = if separate { 0 } else {
        target.layers.iter().position(|l| l.name == "Inlay plug").unwrap_or_else(|| { target.layers.push(Layer { name: "Inlay plug".into(), color: [235, 140, 180], visible: true, locked: false }); target.layers.len() - 1 })
    };
    let made: Vec<u64> = plug.into_iter().map(|(n, p)| target.add(n, Affine::translate(shift) * p, layer)).collect();
    match *kind {
        Kind::Straight { tool, .. } => target.toolpaths.push(path("Inlay plug cut-out", Operation::Profile { side: Side::Outside, start: 0.0, depth: thick, climb: true, allowance: 0.0, ramp: 20.0, tabs: 3, tab_len: 5.0, tab_height: 2f64.min(thick / 3.0), finish: Default::default() }, tool, made.clone())),
        Kind::V { depth, glue, saw, tool, clear } => {
            let Cutter::VBit { angle } = target.tools[tool].cutter else { unreachable!() };
            let start = depth - glue;
            if let Some(c) = clear { target.toolpaths.push(path("Inlay plug clearing", Operation::Pocket { start: 0.0, depth: start + saw, fill: Fill::Offset, angle: 0.0, climb: true, allowance: saw * (angle.to_radians() / 2.0).tan(), skip_tight: true }, c, made.clone())) }
            let cleared_by = clear.map(|c| target.tools[c].diameter);
            target.toolpaths.push(path("Inlay plug", Operation::VCarve { start, flat_depth: Some(saw), from_surface: true, cleared_by }, tool, made.clone()));
        }
    }
    if !separate { new.extend(made) }
    *doc = d;
    Ok((Report { lost, new }, other))
}
