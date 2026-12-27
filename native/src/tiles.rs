use super::*;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, mpsc};

type Tile = (i32,i32);
type Paint = ([u8;3],u8,bool);
#[derive(Component)]
pub struct Resident;
#[derive(Clone,PartialEq)]
pub(super) struct Solid {
    polygon: Polygon<f64>,
    height: f32,
    mid: Vec2,
    wall: Paint,
    roof: Paint,
}
pub(super) type Input=BTreeMap<Tile,Vec<Solid>>;

pub(super) fn collect(input:&mut Input,b:&BuildingRecord,mid:Vec2,color:[f32;3],district:bool,roof:[f32;3]) {
    let tile=((mid.x/240.).floor() as i32,(mid.y/240.).floor() as i32);
    input.entry(tile).or_default().push(Solid{
        polygon:b.footprint.clone(),height:b.height,mid,
        wall:if district{([222,217,204],255,true)}else{(BuildingRenderCache::key(color,0.88).0,224,false)},
        roof:(BuildingRenderCache::key(roof,0.91).0,232,false),
    });
}

fn foundation(polygon:&Polygon<f64>)->BoxBatch {
    let mut plinth=BoxBatch::default();
    for ring in std::iter::once(polygon.exterior()).chain(polygon.interiors()){
        for edge in ring.0.windows(2){
            let a=Vec2::new(edge[0].x as f32,edge[0].y as f32);
            let d=Vec2::new(edge[1].x as f32,edge[1].y as f32)-a;
            if d.length_squared()<0.0001{continue}
            let steps=(d.length()/3.).ceil().min(1024.) as usize;
            let n=Vec3::new(d.y,0.,-d.x).normalize();
            let at=|i:usize,y:f32|{let p=a+d*(i as f32/steps as f32);Vec3::new(p.x,y,p.y)};
            for i in 0..steps{
                add_quad(&mut plinth,[at(i,-0.05),at(i+1,-0.05),at(i+1,0.),at(i,0.)],n);
            }
        }
    }

    plinth
}

#[derive(Default)]
struct Output {
    surface:BTreeMap<Paint,BoxBatch>,
    base:BoxBatch,
}

fn build(items:&[Solid],terrain:bool)->Output {
    let mut out=Output::default();
    for item in items {
        let (mut wall,mut roof)=(BoxBatch::default(),BoxBatch::default());
        extrude_building(&item.polygon,0.,item.height,&mut wall,&mut roof);
        out.surface.entry(item.wall).or_default().append(wall,item.mid);
        out.surface.entry(item.roof).or_default().append(roof,item.mid);
        if terrain {out.base.append(foundation(&item.polygon),item.mid);}
    }
    out
}

fn upload(batch:BoxBatch,c:&mut Commands,m:&mut Assets<Mesh>,mat:Handle<StandardMaterial>,base:bool)->Entity {
    let mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION,batch.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL,batch.normals)
        .with_inserted_indices(Indices::U32(batch.indices));
    let mut e=c.spawn((Resident,PlanMesh,BuildingVisual,batch.anchors,Mesh3d(m.add(mesh)),MeshMaterial3d(mat)));
    if base { e.insert(projection::Plinth); }
    e.id()
}

struct Entry {
    input:Arc<Vec<Solid>>,
    entities:Vec<Entity>,
    pending:Option<Mutex<mpsc::Receiver<Output>>>,
}

#[derive(Default)]
pub struct Tiles {
    entries:BTreeMap<Tile,Entry>,
    materials:BTreeMap<Paint,Handle<StandardMaterial>>,
    plinth:Option<Handle<StandardMaterial>>,
    unit:Option<Handle<Mesh>>,
    pending:usize,
    pub scale:Option<Scale>,
    pub terrain:bool,
}

impl Tiles {
    pub(super) fn set_terrain(&mut self,active:bool,c:&mut Commands){
        self.terrain=active;
        self.sync(Input::new(),c);
    }

    pub(super) fn unit(&mut self, meshes:&mut Assets<Mesh>)->Handle<Mesh>{
        self.unit.get_or_insert_with(||meshes.add(Cuboid::new(1.,1.,1.))).clone()
    }

    pub(super) fn sync(&mut self,desired:Input,c:&mut Commands){
        self.entries.retain(|tile,entry|{
            if desired.contains_key(tile){return true}
            for id in entry.entities.drain(..){c.entity(id).despawn_recursive();}
            false
        });
        for (tile,items) in desired {
            if self.entries.get(&tile).is_some_and(|e|e.input.as_ref()==&items){continue}
            // Replacing the receiver disconnects the previous generation. A late
            // result can never overwrite this tile, even after undo or open.
            if let Some(old)=self.entries.remove(&tile){
                for id in old.entities{c.entity(id).despawn_recursive();}
            }
            self.entries.insert(tile,Entry{input:Arc::new(items),entities:vec![],pending:None});
        }
        self.pending=self.entries.values().filter(|e|e.entities.is_empty()).count();
        crate::performance::queue(self.pending);
        if self.materials.len()>256 {self.materials.clear();}
    }

    pub(super) fn poll(&mut self,c:&mut Commands,m:&mut Assets<Mesh>,a:&mut Assets<StandardMaterial>){
        if self.pending==0{return}
        // Bound in-flight mesh memory. A small update can complete in one frame.
        let sync=cfg!(test)||self.entries.len()<=16;
        let terrain=self.terrain;
        let mut slots=96usize.saturating_sub(self.entries.values().filter(|e|e.pending.is_some()).count());
        let start=std::time::Instant::now();
        for entry in self.entries.values_mut(){
            if !entry.entities.is_empty(){continue}
            if entry.pending.is_none(){
                if !sync && slots==0 {continue}
                let (send,recv)=mpsc::sync_channel(1);
                let work=entry.input.clone();
                let run=move ||{
                    if Arc::strong_count(&work)>1 {
                        let _=send.send(build(&work,terrain));
                    }
                };
                entry.pending=Some(Mutex::new(recv));
                if sync {run()} else {
                    slots-=1;
                    bevy::tasks::AsyncComputeTaskPool::get().spawn(async move {run()}).detach();
                }
            }
            let Some(rx)=&entry.pending else {continue};
            let result=rx.lock().unwrap().try_recv();
            let output=match result{
                Ok(value)=>value,
                Err(mpsc::TryRecvError::Empty)=>continue,
                Err(mpsc::TryRecvError::Disconnected)=>build(&entry.input,terrain),
            };
            entry.pending=None;
            self.pending-=1;
            for id in entry.entities.drain(..){c.entity(id).despawn_recursive();}
            for ((rgb,r,mass),batch) in output.surface{
                let mat=self.materials.entry((rgb,r,mass)).or_insert_with(||material(a,rgb.map(|v|v as f32/255.),r as f32/255.)).clone();
                let entity=upload(batch,c,m,mat,false);
                if mass {c.entity(entity).insert(Massing);}
                entry.entities.push(entity);
            }
            if terrain {
            let mat=self.plinth.get_or_insert_with(||a.add(StandardMaterial{base_color:Color::srgb(0.44,0.44,0.42),cull_mode:None,..default()})).clone();
            entry.entities.push(upload(output.base,c,m,mat,true));
            }
            if !sync && start.elapsed().as_millis()>=8 {break}
        }
        crate::performance::queue(self.pending);
    }
}

#[test]
fn flat_sites_skip_geometry_below_ground() {
    let block=Solid{
        polygon:rect(Vec2::ZERO,Vec2::splat(18.)),height:12.,mid:Vec2::splat(9.),
        wall:([222,217,204],255,true),roof:([96,96,96],232,false),
    };
    let flat=build(std::slice::from_ref(&block),false);
    let terrain=build(&[block],true);
    assert!(flat.base.positions.is_empty());
    assert!(!terrain.base.positions.is_empty());
    assert_eq!(flat.surface.len(),terrain.surface.len());
}
