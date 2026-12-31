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
