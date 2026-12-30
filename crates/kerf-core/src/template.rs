//! Toolpath settings saved for use in other projects, with their tools but without the drawing.
use crate::{cam::{Operation, Toolpath}, doc::Document, tools::Tool};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Template { version: u32, toolpaths: Vec<Item> }
#[derive(Serialize, Deserialize)]
struct Item { name: String, op: Operation, tool: Tool, #[serde(default)] layers: Vec<String> }

pub fn save(doc: &Document) -> Result<Vec<u8>> {
    let toolpaths: Vec<Item> = doc.toolpaths.iter().filter(|t| t.visible).map(|t| {
        let mut layers: Vec<String> = t.sources.iter().filter_map(|i| doc.shape(*i)).map(|s| doc.layers[s.layer].name.clone()).collect();
        layers.sort(); layers.dedup();
        Item { name: t.name.clone(), op: t.op.clone(), tool: doc.tools[t.tool].clone(), layers }
    }).collect();
    ensure!(!toolpaths.is_empty(), "Tick at least one toolpath to put in the template.");
    Ok(serde_json::to_vec_pretty(&Template { version: 1, toolpaths })?)
}

/// Adds the template's toolpaths, cutting the selection, or else the layers they were made from. Returns how many.
pub fn load(doc: &mut Document, bytes: &[u8], sel: &[u64]) -> Result<usize> {
    let t: Template = serde_json::from_slice(bytes).context("This is not a toolpath template")?;
    ensure!(t.version == 1, "This template needs a newer version of Kerfwright.");
    ensure!(!t.toolpaths.is_empty(), "This template has no toolpaths.");
    let mut new = vec![];
    for i in &t.toolpaths {
        let sources: Vec<u64> = if !i.op.needs_vectors() { vec![] } else if !sel.is_empty() { sel.to_vec() }
            else { doc.shapes.iter().filter(|s| i.layers.contains(&doc.layers[s.layer].name)).map(|s| s.id).collect() };
        ensure!(!i.op.needs_vectors() || !sources.is_empty(), "Select the vectors to cut first. \"{}\" found none on its own layers.", i.name);
        new.push(sources);
    }
    let n = t.toolpaths.len();
    for (i, sources) in t.toolpaths.into_iter().zip(new) {
        let tool = doc.tools.iter().position(|t| *t == i.tool).unwrap_or_else(|| { doc.tools.push(i.tool); doc.tools.len() - 1 });
        doc.toolpaths.push(Toolpath { name: i.name, op: i.op, tool, sources, visible: true, moves: Default::default(), stale: true });
    }
    Ok(n)
}
