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

impl Architecture {
    pub(super) fn bays(&self, len: f32, standard: f32) -> f32 {
        let pitch = if self.pitch > 0. { self.pitch } else { standard };
        (len / pitch).round().clamp(1., 4096.)
    }
}

// Local facade coordinates: along the wall, up, out.
pub(super) struct Wall {
    pub origin: Vec3,
    pub along: Vec3,
    pub out: Vec3,
}
impl Wall {
    pub fn solid(&self, mesh: &mut BoxBatch, x:[f32;2], y:[f32;2], z:[f32;2]) {
        let axes = [self.along, Vec3::Y, self.out];
        let bounds = [x,y,z];
        for i in 0..3 {
            for side in 0..2 {
                let p = |a:usize,b:usize| {
                    let j=(i+1)%3;
                    let k=(i+2)%3;
                    self.origin + axes[i]*bounds[i][side] + axes[j]*bounds[j][a] + axes[k]*bounds[k][b]
                };
                add_quad(mesh,[p(0,0),p(1,0),p(1,1),p(0,1)],axes[i]*if side==0 {-1.} else {1.});
            }
        }
    }
    pub fn sill(&self, trim:&mut BoxBatch, x:f32, w:f32, low:f32) {
        self.solid(trim,[x-w,x+w],[low-0.085,low],[0.,0.14]);
    }
}

#[derive(Default)]
pub(super) struct Parts {
    pub trim: BoxBatch,
    pub glass: BoxBatch,
}
impl Wall {
    pub fn extension(&self, parts:&mut Parts, cfg:&Architecture, x:f32, w:f32, y:f32, h:f32) {
        let d=cfg.depth;
        let left=x-w;
        let right=x+w;
        self.solid(&mut parts.trim,[left,right],[y,y+0.14],[0.,d]);
        let bay=cfg.projection==3;
        let height=if bay {h-0.18} else {1.1};
        self.solid(&mut parts.glass,[left,right],[y+0.14,y+height],[d-0.06,d]);
        self.solid(&mut parts.trim,[left,right],[y+height,y+height+0.06],[d-0.08,d+0.02]);
        for edge in [left,right] {
            let top=if cfg.projection==2 {h-0.12} else {height};
            let mesh=if bay {&mut parts.glass} else {&mut parts.trim};
            self.solid(mesh,[edge-0.04,edge+0.04],[y+0.14,y+top],[0.,d-0.06]);
        }
        if cfg.projection>=2 {
            self.solid(&mut parts.trim,[left,right],[y+h-0.12,y+h],[0.,d]);
        }
        if bay {
            self.solid(&mut parts.trim,[x-0.04,x+0.04],[y+0.14,y+height],[d,d+0.04]);
        }
    }
}

impl Wall {
    pub fn shop(&self, parts:&mut Parts, len:f32, height:f32, entry:bool, retail:bool) {
        if len<2.4 || height<2.35 {return}
        let h=(height-0.24).min(3.6);
        if retail {
            let count=(len/2.5).ceil().min(100.) as usize;
            self.solid(&mut parts.glass,[0.14,len-0.14],[0.2,h],[0.025,0.07]);
            for i in 0..=count {
                let x=0.14+(len-0.28)*i as f32/count as f32;
                self.solid(&mut parts.trim,[x-0.05,x+0.05],[0.16,h],[0.07,0.13]);
            }
            self.solid(&mut parts.trim,[0.,len],[h,h+0.19],[0.,0.17]);
        }
        if entry {
            let x=len*0.5;
            let head=h.min(2.45);
            self.solid(&mut parts.glass,[x-0.9,x+0.9],[0.,head],[0.14,0.16]);
            for q in [x-0.9,x,x+0.9] {
                self.solid(&mut parts.trim,[q-0.04,q+0.04],[0.,head],[0.16,0.24]);
            }
            self.solid(&mut parts.trim,[x-1.18,x+1.18],[head,head+0.14],[0.,1.4]);
        }
    }
}

pub const TYPES: [&str; 5] = ["Brick balconies", "Garden loggias", "Bay apartments", "Retail offices", "Townhouse"];
pub fn preset(b:&mut BuildingSpec, i:usize) {
    let (style,pitch,projection,depth,frontage,technical,finish,glazing)=match i {
        0 => (1,3.2,1,1.15,2,false,1,0.42),
        1 => (2,3.6,2,1.55,1,true,2,0.54),
        2 => (0,3.4,3,0.95,1,false,3,0.48),
        3 => (3,2.4,0,0.8,2,true,2,0.78),
        _ => (1,2.7,0,0.6,1,false,3,0.36),
    };
    b.style=style;
    b.system=Some(style*3);
    b.balconies=projection!=0;
    b.glazing=glazing;
    b.architecture=Architecture {pitch,projection,depth,frontage,technical,finish,detail:2};
}

impl Architecture {
    pub fn material(&self, glass:bool) -> StandardMaterial {
        let (rgb,rough,metal)=match (self.finish,glass) {
            (1,false)=>([0.21,0.22,0.23],0.35,0.82),
            (2,false)=>([0.76,0.79,0.81],0.28,0.68),
            (3,false)=>([0.68,0.42,0.21],0.46,0.75),
            (_,false)=>([0.7,0.68,0.62],0.78,0.),
            (3,true)=>([0.31,0.36,0.35],0.17,0.22),
            (2,true)=>([0.32,0.48,0.55],0.12,0.18),
            (_,true)=>([0.16,0.27,0.32],0.19,0.16),
        };
        StandardMaterial {base_color:Color::srgb(rgb[0],rgb[1],rgb[2]),
            perceptual_roughness:rough, metallic:metal, ..default()}
    }
}

pub fn controls(ui:&mut egui::Ui,b:&mut BuildingSpec)->bool {
    let mut changed=false;
    ui.collapsing("Architecture · Building system",|ui|{
        ui.label("Apply type · keeps floor-specific facade overrides");
        ui.horizontal_wrapped(|ui|{
            for (i,label) in TYPES.iter().enumerate() {
                if ui.button(*label).clicked(){preset(b,i);changed=true;}
            }
        });
        let cfg=&mut b.architecture;
        ui.label("Street view · High quality · atlas systems 01–15");
        let mut custom=cfg.pitch>0.;
        if ui.checkbox(&mut custom,"Custom window rhythm").changed(){
            cfg.pitch=if custom {3.2} else {0.};changed=true;
        }
        if custom {changed|=ui.add(egui::Slider::new(&mut cfg.pitch,1.8..=6.).text("Bay m")).changed();}
        let mut choose=|ui:&mut egui::Ui,value:&mut u8,labels:&[&str]|{
            ui.horizontal_wrapped(|ui|{
                for (i,label) in labels.iter().enumerate(){
                    changed|=ui.selectable_value(value,i as u8,*label).changed();
                }
            });
        };
        choose(ui,&mut cfg.detail,&["Massing","Architecture","Presentation"]);
        choose(ui,&mut cfg.projection,&["Auto","Balcony","Loggia","Bay window"]);
        choose(ui,&mut cfg.frontage,&["Original","Entrance","Storefront"]);
        choose(ui,&mut cfg.finish,&["Stone","Graphite","Aluminium","Bronze"]);
        if cfg.projection!=0 {
            changed|=ui.checkbox(&mut b.balconies,"Enable residential projections").changed();
            changed|=ui.add(egui::Slider::new(&mut cfg.depth,0.4..=1.8).text("Depth m")).changed();
        }
        changed|=ui.checkbox(&mut cfg.technical,"Mechanical penthouse").changed();
        if ui.button("Reset architectural overrides").clicked(){*cfg=Architecture::default();changed=true;}
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_defaults_and_types_round_trip() {
        let mut data=serde_json::to_value(BuildingSpec::new(5,0)).unwrap();
        data.as_object_mut().unwrap().remove("architecture");
        let mut b:BuildingSpec=serde_json::from_value(data).unwrap();
        assert_eq!(b.architecture,Architecture::default());
        for i in 0..TYPES.len(){
            preset(&mut b,i);
            assert!(b.architecture.valid());
            let saved=serde_json::to_vec(&b).unwrap();
            let copy:BuildingSpec=serde_json::from_slice(&saved).unwrap();
            assert_eq!(copy.architecture,b.architecture);
        }
        b.architecture.depth=f32::NAN;
        assert!(!b.architecture.valid());
    }
    #[test]
    fn projections_and_portals_have_outward_faces() {
        for out in [Vec3::Z,Vec3::NEG_Z] {
            let wall=Wall{origin:Vec3::ZERO,along:Vec3::X,out};
            for projection in 1..=3 {
                let mut p=Parts::default();
                wall.extension(&mut p,&Architecture{projection,..default()},3.,1.,3.,3.);
                wall.shop(&mut p,12.,3.,true,true);
                for mesh in [p.trim,p.glass] {
                    assert!(!mesh.indices.is_empty());
                    for tri in mesh.indices.chunks_exact(3){
                        let point=|i:usize|Vec3::from_array(mesh.positions[tri[i] as usize]);
                        let normal=Vec3::from_array(mesh.normals[tri[0] as usize]);
                        assert!((point(1)-point(0)).cross(point(2)-point(0)).dot(normal)>0.);
                    }
                }
            }
        }
    }
    #[test]
    fn repeated_custom_bays_stay_finite() {
        let wall=Wall{origin:Vec3::ZERO,along:Vec3::X,out:Vec3::Z};
        let cfg=Architecture{projection:3,pitch:3.,..default()};
        assert_eq!(cfg.bays(30.,4.),10.);
        let mut vertices=0;
        for _ in 0..600 {
            let mut p=Parts::default();
            for i in 0..10 {wall.extension(&mut p,&cfg,1.5+3.*i as f32,1.,3.,3.);}
            for mesh in [p.trim,p.glass] {
                vertices+=mesh.positions.len();
                assert!(mesh.positions.iter().flatten().all(|v|v.is_finite()));
            }
        }
        assert_eq!(vertices,6000*7*24);
    }
}
