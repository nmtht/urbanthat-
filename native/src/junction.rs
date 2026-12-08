use bevy::prelude::Vec2;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ApproachKey {
    pub street: u64,
    pub reversed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CornerEdit {
    pub from: ApproachKey,
    pub to: ApproachKey,
    pub radius: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JunctionEdit {
    pub id: u64,
    pub anchor: Vec2,
    pub approaches: Vec<ApproachKey>,
    pub no_crosswalk: BTreeSet<ApproachKey>,
    pub corners: Vec<CornerEdit>,
}

impl JunctionEdit {
    pub fn valid(&self) -> bool {
        let keys: BTreeSet<_> = self.approaches.iter().copied().collect();
        let mut corners = BTreeSet::new();
        self.id != 0
            && self.id != u64::MAX
            && self.anchor.is_finite()
            && keys.len() >= 3
            && keys.len() == self.approaches.len()
            && self.no_crosswalk.is_subset(&keys)
            && self.corners.iter().all(|corner| {
                corner.from != corner.to
                    && keys.contains(&corner.from)
                    && keys.contains(&corner.to)
                    && (1.0..=30.0).contains(&corner.radius)
                    && corners.insert((corner.from, corner.to))
            })
    }

    pub fn radius(&self, from: ApproachKey, to: ApproachKey) -> Option<f32> {
        self.corners
            .iter()
            .find(|corner| corner.from == from && corner.to == to)
            .map(|corner| corner.radius)
    }

    pub fn set_radius(&mut self, from: ApproachKey, to: ApproachKey, radius: Option<f32>) {
        self.corners
            .retain(|corner| corner.from != from || corner.to != to);
        if let Some(radius) = radius {
            self.corners.push(CornerEdit { from, to, radius });
        }
    }

    pub fn has_overrides(&self) -> bool {
        !self.corners.is_empty() || !self.no_crosswalk.is_empty()
    }
}
