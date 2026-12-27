//! Zone allocation, procedural layouts and feasibility checks.
use super::*;

#[derive(Clone,Debug,serde::Serialize,serde::Deserialize)]
#[serde(default)]
pub struct Rules {
    pub priority:i16,
}
impl Default for Rules {
    fn default()->Self {Self{priority:0}}
}

pub(super) fn order(zones:&[Zone])->Vec<usize>{
    let mut ids:Vec<_>=(0..zones.len()).collect();
    ids.sort_by_key(|&i|(std::cmp::Reverse(zones[i].spec.rules.priority),zones[i].id));
    ids
}

pub(super) fn controls(ui:&mut egui::Ui,s:&mut ZoneSpec)->bool{
    let mut changed=false;
    ui.group(|ui|{
        ui.strong("Urban Generator 2.0");
        changed|=ui.add(egui::DragValue::new(&mut s.rules.priority).range(-100..=100).prefix("Priority ")).changed();
        ui.small("Higher priority claims overlaps first. Ties use the lower zone ID.");
    });
    changed
}
