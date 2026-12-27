//! Per-building architectural overrides. Zero pitch preserves atlas spacing.
use super::*;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(default)]
pub struct Architecture {
    pub pitch: f32,
    pub projection: u8,
    pub depth: f32,
    pub frontage: u8,
    pub technical: bool,
    pub finish: u8,
    pub detail: u8,
}
impl Default for Architecture {
    fn default() -> Self {
        Self { pitch: 0., projection: 0, depth: 1.1, frontage: 0,
            technical: false, finish: 0, detail: 2 }
    }
}
impl Architecture {
    pub fn valid(&self) -> bool {
        (self.pitch == 0. || (1.8..=6.).contains(&self.pitch))
            && (0.4..=1.8).contains(&self.depth) && self.projection <= 3
            && self.frontage <= 2 && self.finish <= 3 && self.detail <= 2
    }
}
