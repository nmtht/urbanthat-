//! Source attribution is evidence, not an assertion that the current geometry equals it.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ObjectSource {
    pub provider: String,
    pub reference: String,
    pub attributes: std::collections::BTreeMap<String, String>,
    pub height_basis: String,
}
impl ObjectSource {
    pub fn valid(&self)->bool { self.provider.len()<=1024 && self.reference.len()<=4096 && self.height_basis.len()<=1024 && self.attributes.len()<=2048 && self.attributes.iter().all(|(k,v)|k.len()<=1024 && v.len()<=65536) }
    pub fn identified(&self)->bool { self.valid()&&!self.provider.trim().is_empty()&&!self.reference.trim().is_empty() }
    pub fn show(&self,ui:&mut bevy_egui::egui::Ui) {
        ui.collapsing("Источник исходного объекта",|ui| {
            ui.label(&self.provider);ui.label(&self.reference);
            if !self.height_basis.is_empty(){ui.small(format!("Исходная высота: {}",self.height_basis));}
            ui.small("Источник описывает исходные данные, а не подтверждает последующие правки.");
            for (k,v) in &self.attributes{ui.label(format!("{k}: {v}"));}
        });
    }
}

/// Explicit OSM semantics. Platform and non-track railway geometry are never
/// given a drivable or operational rail cross-section.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum TransportWay{Road,Path(bool),Track(u8),Object}
pub(crate) fn transport_way(highway:Option<&str>,railway:Option<&str>,public_transport:Option<&str>)->TransportWay {
    if matches!(highway,Some("platform"))||matches!(railway,Some("platform"))||matches!(public_transport,Some("platform")){return TransportWay::Object}
    match railway {
        Some("tram"|"light_rail"|"subway")=>return TransportWay::Track(1),
        Some("rail"|"narrow_gauge"|"funicular"|"monorail")=>return TransportWay::Track(2),
        Some(_) if highway.is_none()=>return TransportWay::Object,
        _=>{}
    }
    match highway{Some("cycleway")=>TransportWay::Path(true),Some("footway"|"path"|"steps"|"pedestrian"|"bridleway")=>TransportWay::Path(false),Some(_)=>TransportWay::Road,None=>TransportWay::Object}
}
pub(crate) fn nonmotor_profile(cycle:bool,width:f32)->crate::Profile{
    let width=if width.is_finite(){width.clamp(0.5,20.)}else{2.};
    crate::Profile{section:Some(crate::CrossSection{center:vec![crate::Band::new(if cycle{crate::BandKind::Cycle}else{crate::BandKind::Sidewalk},width)],..Default::default()}),lanes:0,sidewalk:0.,bike:0.,lamps:false,road_class:crate::RoadClass::Access,..Default::default()}
}
#[test]
fn platform_is_not_a_road_or_track_and_paths_have_no_motor_lanes(){
    use TransportWay::*;
    assert_eq!(transport_way(None,Some("platform"),None),Object);
    assert_eq!(transport_way(Some("pedestrian"),None,Some("platform")),Object);
    assert_eq!(transport_way(None,Some("disused"),None),Object);
    assert_eq!(transport_way(None,Some("rail"),None),Track(2));
    assert_eq!(transport_way(Some("footway"),None,None),Path(false));
    assert_eq!(transport_way(Some("cycleway"),None,None),Path(true));
    for cycle in [false,true]{let p=nonmotor_profile(cycle,2.);assert_eq!(p.lanes,0);assert_eq!(p.band_count(crate::BandKind::Travel),0);assert_eq!(p.band_count(if cycle{crate::BandKind::Cycle}else{crate::BandKind::Sidewalk}),1);assert!(p.valid());}
}
