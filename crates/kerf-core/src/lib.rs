//! Kerfwright core: drawing, reliefs, toolpaths, simulation and G-code. No UI code lives here.
//! Lengths are millimetres. X/Y start at the lower-left of the stock; Z is 0 on its top face.
pub mod cam;
pub mod doc;
pub mod gcode;
pub mod geom;
pub mod inlay;
pub mod io;
pub mod nest;
pub mod plugin;
pub mod post;
pub mod sheet;
pub mod template;
pub mod relief;
pub mod sim;
pub mod text;
pub mod tools;
pub mod vcarve;
pub use kurbo;
#[cfg(test)] mod tests;
