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

pub(super) fn capacity(m:&ZoneMetrics,s:&ZoneSpec)->(f64,f64,f64,f64){
    let green=f64::from(s.green).clamp(0.,1.);
    let cover=f64::from(s.coverage).clamp(0.,1.-green);
    let floors=((s.height as f64/s.floor.max(0.1) as f64)+1e-6).floor().clamp(0.,512.);
    ((m.gross*f64::from(s.far)-m.floor).max(0.),
     (m.net*cover-m.footprint).max(0.),m.net*green,floors)
}

#[test]
fn pin_charged_once(){
    let m=ZoneMetrics{gross:10000.,net:10000.,footprint:2000.,floor:8000.,..default()};
    let s=ZoneSpec{far:2.,coverage:0.5,green:0.25,height:16.,floor:3.2,..default()};
    assert_eq!(capacity(&m,&s),(12000.,3000.,2500.,5.));
}
