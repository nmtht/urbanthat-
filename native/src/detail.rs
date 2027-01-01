use super::*;
use bevy_egui::egui;
#[derive(Component)]
pub struct DetailLod{center:Vec3,range:f32,min_quality:u8}
impl DetailLod{
    pub fn near(center:Vec3,range:f32)->Self{Self{center,range,min_quality:2}}
    pub fn medium(center:Vec3,range:f32)->Self{Self{center,range,min_quality:1}}
    pub fn visible_at(&self,position:Vec3,quality:u8,current:Visibility)->bool{let limit=self.range*if quality==2{1.}else{0.65};let threshold=if current==Visibility::Hidden{limit*0.9}else{limit*1.1};quality>=self.min_quality&&position.distance(self.center)<threshold}
}
pub fn update_lod(camera:Query<&Transform,With<Camera3d>>,orbit:Res<Orbit>,streets:Res<StreetEditor>,mut objects:Query<(&DetailLod,&mut Visibility),(Without<StreetMesh>,Without<PlanMesh>)>){
    let Ok(cam)=camera.get_single()else{return};let position=orbit.lod_eye(cam);
    for (lod,mut visible) in &mut objects{let distance=position.distance(lod.center);let limit=lod.range*if streets.quality==2{1.}else{0.65};
        let threshold=if *visible==Visibility::Hidden{limit*0.9}else{limit*1.1};
        let next=if streets.quality>=lod.min_quality&&distance<threshold{Visibility::Inherited}else{Visibility::Hidden};
        if *visible!=next{*visible=next;}
    }
}
#[derive(Clone,Debug,serde::Serialize,serde::Deserialize)]
pub struct BuildingSpec{
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub typology:Option<crate::planning::lowrise::Typology>,
    #[serde(default,skip_serializing_if="crate::planning::lowrise::RoofSpec::is_default")]
    pub roof:crate::planning::lowrise::RoofSpec,
    #[serde(default)]
    pub architecture:crate::planning::architecture::Architecture,
    #[serde(default)]
    pub composition:crate::planning::massing::Composition,
    #[serde(default)]
    pub operations:Vec<crate::planning::massing::Composition>,
    #[serde(default)]
    pub proposal:Option<bool>,
    #[serde(default)]
    pub system:Option<u8>,
    #[serde(default)]
    pub finishes:std::collections::BTreeMap<u8,[u8;3]>,
    #[serde(default)]
    pub facade_floors: std::collections::BTreeMap<usize,u8>,
    #[serde(default="default_recess")]
    pub recess:f32,
    #[serde(default="default_parapet")]
    pub parapet:f32,
    #[serde(default="default_plant")]
    pub rooftop_plant:bool,
    pub style:u8,pub green_roof:bool,pub floors:Vec<u8>,pub glazing:f32,pub balconies:bool,pub color:[f32;3],pub custom_color:bool
}
fn default_recess()->f32{0.24}
fn default_parapet()->f32{0.55}
fn default_plant()->bool{true}
impl BuildingSpec{
    pub fn new(count:usize,kind:u8)->Self{let mut floors=vec![kind;count.max(1)];if kind==3{floors.fill(0);floors[0]=1;}Self{typology:None,roof:Default::default(),architecture:Default::default(),proposal:None,operations:Vec::new(),composition:Default::default(),system:None,finishes:Default::default(),recess:default_recess(),parapet:default_parapet(),rooftop_plant:true,facade_floors:Default::default(),style:0,green_roof:false,floors,glazing:0.45,balconies:true,color:[0.78,0.72,0.62],custom_color:false}}
    pub fn palette(&self)->[f32;3]{if self.custom_color{return self.color}match self.style{1=>[0.69,0.35,0.25],2=>[0.76,0.77,0.74],3=>[0.30,0.43,0.49],4=>[0.48,0.48,0.45],_=>[0.83,0.76,0.64]}}
}
pub fn building_ui(ui:&mut egui::Ui,b:&mut BuildingSpec)->bool{
    let mut changed=false;let names=crate::facade::STYLES;let prev=b.style;
    egui::ComboBox::from_id_salt("building_style").selected_text(names[b.style as usize]).show_ui(ui,|ui|{for (i,n) in names.into_iter().enumerate(){ui.selectable_value(&mut b.style,i as u8,n);}});changed|=prev!=b.style;
    ui.horizontal_wrapped(|ui|{
        ui.label("Роль на схеме");
        for (role,label) in [(None,"Авто"),(Some(false),"Окружение"),(Some(true),"Проект")]{
            changed |= ui.selectable_value(&mut b.proposal,role,label).changed();
        }
    });
    changed |= crate::planning::architecture::controls(ui,b);
    changed |= facade_controls(ui,b);
    if !b.roof.is_pitched(){changed|=ui.checkbox(&mut b.green_roof,"Зелёная кровля").changed();}changed|=ui.checkbox(&mut b.balconies,"Балконы").changed();changed|=ui.add(egui::Slider::new(&mut b.glazing,0.2..=0.85).text("Доля остекления")).changed();
    ui.collapsing("Проёмы и кровля · высокое качество", |ui| {
        changed |= ui.add(egui::Slider::new(&mut b.recess,0.0..=0.6).text("Глубина откоса, м")).changed();
        changed |= ui.add(egui::Slider::new(&mut b.parapet,0.0..=1.5).text("Парапет, м")).changed();
        changed |= ui.checkbox(&mut b.rooftop_plant,"Оборудование на крыше").changed();
    });
    changed|=ui.checkbox(&mut b.custom_color,"Свой цвет фасада").changed();if b.custom_color{changed|=ui.color_edit_button_rgb(&mut b.color).changed();}
    ui.collapsing("Назначение этажей снизу вверх", |ui| {let uses=["Жильё","Торговля и услуги","Офисы","Смешанное","Общественные функции","Паркинг и техпомещения"];
    for (i,f) in b.floors.iter_mut().enumerate(){let before=*f;egui::ComboBox::from_id_salt(("floor_use",i)).selected_text(format!("{} · {}",i+1,uses[*f as usize])).show_ui(ui,|ui|{for (j,label) in uses.into_iter().enumerate(){ui.selectable_value(f,j as u8,label);}});changed|=before!=*f;}
    });
    ui.collapsing("Фасады по этажам · высокое качество", |ui| {
        for (i, &usage) in b.floors.iter().enumerate() {
            let saved = b.facade_floors.get(&i).copied();
            let automatic = b.system.unwrap_or_else(||crate::facade::automatic(b.style,usage));
            let mut selected = saved;
            let label = saved.map(crate::facade::name).unwrap_or_else(|| format!("Авто · {}",crate::facade::name(automatic)));
            ui.label(format!("Этаж {}",i+1));
            egui::ComboBox::from_id_salt(("floor_facade",i)).selected_text(label).show_ui(ui,|ui|{
                ui.selectable_value(&mut selected,None,"Как у здания");
                for id in 0..crate::facade::COUNT as u8 {
                    ui.selectable_value(&mut selected,Some(id),crate::facade::name(id));
                }
            });
            if selected != saved {
                if let Some(id) = selected { b.facade_floors.insert(i,id); }
                else { b.facade_floors.remove(&i); }
                changed = true;
            }
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facade_override_is_optional_in_older_projects_and_round_trips() {
        let mut old = serde_json::to_value(BuildingSpec::new(4,0)).unwrap();
        for key in ["facade_floors","finishes","system"] {old.as_object_mut().unwrap().remove(key);}
        let mut spec: BuildingSpec = serde_json::from_value(old).unwrap();
        assert!(spec.facade_floors.is_empty());
        spec.system=Some(16);
        spec.finishes.insert(24,[120,80,40]);
        spec.facade_floors.insert(2,24);
        let decoded: BuildingSpec = serde_json::from_value(serde_json::to_value(spec).unwrap()).unwrap();
        assert_eq!(decoded.facade_floors.get(&2), Some(&24));
        assert_eq!(decoded.system,Some(16));
        assert_eq!(decoded.finishes.get(&24),Some(&[120,80,40]));
    }
}

fn facade_controls(ui:&mut egui::Ui,b:&mut BuildingSpec)->bool{
    use crate::facade::{name,swatch,COUNT};
    let mut changed=false;
    ui.label("Система фасада · высокое качество");
    let before=b.system;
    egui::ComboBox::from_id_salt("envelope").selected_text(before.map(name).unwrap_or_else(||"По функции и стилю".into())).show_ui(ui,|ui|{
        ui.selectable_value(&mut b.system,None,"По функции и стилю");
        for range in [15..21,21..COUNT as u8,0..15]{
            ui.separator();
            for id in range{ui.selectable_value(&mut b.system,Some(id),name(id));}
        }
    });
    crate::design::gallery(ui,b);
    changed |= before!=b.system;
    if !b.facade_floors.is_empty() && ui.button("Сбросить настройки этажей").clicked(){
        b.facade_floors.clear();changed=true;
    }
    ui.collapsing("Цвет по системе",|ui|{
        let mut ids=std::collections::BTreeSet::new();
        ids.extend(b.system);
        for (i,&usage) in b.floors.iter().enumerate(){
            ids.insert(b.facade_floors.get(&i).copied().or(b.system).unwrap_or_else(||crate::facade::automatic(b.style,usage)));
        }
        for id in ids{
            ui.label(name(id));
            ui.horizontal(|ui|{
                let mut rgb=b.finishes.get(&id).copied().unwrap_or_else(||if b.custom_color{b.color.map(|x|(255.*x) as u8)}else{swatch(id)});
                if ui.color_edit_button_srgb(&mut rgb).changed(){b.finishes.insert(id,rgb);changed=true;}
                ui.monospace(format!("#{:02X}{:02X}{:02X}",rgb[0],rgb[1],rgb[2]));
                if ui.small_button("Сбросить").clicked(){changed|=b.finishes.remove(&id).is_some();}
            });
        }
    });
    changed
}
