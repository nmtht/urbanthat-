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
    pub fn new(count:usize,kind:u8)->Self{let mut floors=vec![kind;count.max(1)];if kind==3{floors.fill(0);floors[0]=1;}Self{recess:default_recess(),parapet:default_parapet(),rooftop_plant:true,facade_floors:Default::default(),style:0,green_roof:false,floors,glazing:0.45,balconies:true,color:[0.78,0.72,0.62],custom_color:false}}
    pub fn palette(&self)->[f32;3]{if self.custom_color{return self.color}match self.style{1=>[0.69,0.35,0.25],2=>[0.76,0.77,0.74],3=>[0.30,0.43,0.49],4=>[0.48,0.48,0.45],_=>[0.83,0.76,0.64]}}
}
pub fn building_ui(ui:&mut egui::Ui,b:&mut BuildingSpec)->bool{
    let mut changed=false;let names=crate::facade::STYLES;let prev=b.style;
    egui::ComboBox::from_id_salt("building_style").selected_text(names[b.style as usize]).show_ui(ui,|ui|{for (i,n) in names.into_iter().enumerate(){ui.selectable_value(&mut b.style,i as u8,n);}});changed|=prev!=b.style;
    changed|=ui.checkbox(&mut b.green_roof,"Green roof").changed();changed|=ui.checkbox(&mut b.balconies,"Balconies").changed();changed|=ui.add(egui::Slider::new(&mut b.glazing,0.2..=0.85).text("Glazing ratio")).changed();
    ui.collapsing("Openings & roof · High", |ui| {
        changed |= ui.add(egui::Slider::new(&mut b.recess,0.0..=0.6).text("Reveal depth · m")).changed();
        changed |= ui.add(egui::Slider::new(&mut b.parapet,0.0..=1.5).text("Parapet · m")).changed();
        changed |= ui.checkbox(&mut b.rooftop_plant,"Rooftop equipment").changed();
    });
    changed|=ui.checkbox(&mut b.custom_color,"Custom facade colour").changed();if b.custom_color{changed|=ui.color_edit_button_rgb(&mut b.color).changed();}
    ui.separator();ui.strong("Floor uses (ground to roof)");let uses=["Residential","Retail / commercial","Office","Mixed","Public / services","Parking / technical"];
    for (i,f) in b.floors.iter_mut().enumerate(){let before=*f;egui::ComboBox::from_id_salt(("floor_use",i)).selected_text(format!("{} · {}",i+1,uses[*f as usize])).show_ui(ui,|ui|{for (j,label) in uses.into_iter().enumerate(){ui.selectable_value(f,j as u8,label);}});changed|=before!=*f;}
    ui.collapsing("Facade pattern by floor · High", |ui| {
        for (i, &usage) in b.floors.iter().enumerate() {
            let saved = b.facade_floors.get(&i).copied();
            let automatic = crate::facade::automatic(b.style,usage);
            let mut selected = saved;
            let label = saved.map(crate::facade::name).unwrap_or_else(|| format!("Auto · {}",crate::facade::name(automatic)));
            ui.label(format!("Floor {}",i+1));
            egui::ComboBox::from_id_salt(("floor_facade",i)).selected_text(label).show_ui(ui,|ui|{
                ui.selectable_value(&mut selected,None,"Automatic by floor use");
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
        old.as_object_mut().unwrap().remove("facade_floors");
        let mut spec: BuildingSpec = serde_json::from_value(old).unwrap();
        assert!(spec.facade_floors.is_empty());
        spec.facade_floors.insert(2,14);
        let decoded: BuildingSpec = serde_json::from_value(serde_json::to_value(spec).unwrap()).unwrap();
        assert_eq!(decoded.facade_floors.get(&2), Some(&14));
    }
}
