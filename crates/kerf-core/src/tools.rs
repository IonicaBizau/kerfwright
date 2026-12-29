use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Cutter { EndMill, BallNose, VBit { angle: f64 }, Drill }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    pub name: String, pub number: u32, pub cutter: Cutter, pub diameter: f64,
    pub pass_depth: f64, /// Fraction of the diameter.
    pub stepover: f64,
    pub feed: f64, pub plunge: f64, pub rpm: f64,
}

impl Tool {
    pub fn radius(&self) -> f64 { self.diameter / 2.0 }
    /// Height of the cutting surface above the tip at distance `r` from the axis.
    pub fn height(&self, r: f64) -> f64 {
        match self.cutter {
            Cutter::EndMill => 0.0,
            Cutter::BallNose => { let k = self.radius(); k - (k * k - r * r).max(0.0).sqrt() }
            Cutter::VBit { angle } => r / (angle.to_radians() / 2.0).tan(),
            Cutter::Drill => r / (59f64.to_radians()).tan(),
        }
    }
}

pub fn library() -> Vec<Tool> {
    let t = |name: &str, number, cutter, diameter, pass_depth, stepover, feed, plunge, rpm| Tool { name: name.into(), number, cutter, diameter, pass_depth, stepover, feed, plunge, rpm };
    vec![
        t("End mill 6 mm", 1, Cutter::EndMill, 6.0, 3.0, 0.4, 1800.0, 600.0, 18000.0),
        t("End mill 3 mm", 2, Cutter::EndMill, 3.0, 1.5, 0.4, 1200.0, 400.0, 18000.0),
        t("End mill 1/4 in", 3, Cutter::EndMill, 6.35, 3.0, 0.4, 1800.0, 600.0, 18000.0),
        t("Ball nose 6 mm", 4, Cutter::BallNose, 6.0, 3.0, 0.1, 2000.0, 700.0, 18000.0),
        t("Ball nose 3 mm", 5, Cutter::BallNose, 3.0, 1.5, 0.1, 1800.0, 600.0, 18000.0),
        t("V-bit 60\u{b0} 12 mm", 6, Cutter::VBit { angle: 60.0 }, 12.0, 4.0, 0.05, 1500.0, 500.0, 18000.0),
        t("V-bit 90\u{b0} 20 mm", 7, Cutter::VBit { angle: 90.0 }, 20.0, 4.0, 0.05, 1500.0, 500.0, 16000.0),
        t("Drill 5 mm", 8, Cutter::Drill, 5.0, 4.0, 0.5, 400.0, 250.0, 6000.0),
    ]
}
