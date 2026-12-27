use super::*;
use std::collections::HashMap;

type AreaSet = MultiPolygon<f64>;
type Ring = (Vec<Polygon<f64>>,AreaSet,AreaSet);

#[derive(Default)]
pub struct Blocks {
    net: HashMap<u64,(AreaSet,Vec<Polygon<f64>>,AreaSet)>,
    perimeter: HashMap<Vec<u8>,Ring>,
    candidates: HashMap<Vec<u8>,(Vec<Polygon<f64>>,u32)>,
    pub hits: usize,
}

impl Blocks {
    pub fn net(&mut self,id:u64,region:AreaSet,obstacles:Vec<Polygon<f64>>)->AreaSet {
        if let Some((old,neighbors,result))=self.net.get(&id) {
            if old==&region && neighbors==&obstacles {
                self.hits+=1;
                return result.clone();
            }
        }
        let result=subtract(region.clone(),&obstacles);
        if self.net.len()<4096 && obstacles.len()<512 {
            self.net.insert(id,(region,obstacles,result.clone()));
        }
        result
    }

    pub fn perimeter(&mut self,id:u64,p:&Polygon<f64>,spec:&ZoneSpec,cap:f64)->Ring {
        let key=serde_json::to_vec(&(id,p,spec,cap)).unwrap();
        if let Some(r)=self.perimeter.get(&key) { self.hits+=1; return r.clone() }
        let r=perimeter_layout(p,spec,cap);
        if self.perimeter.len()<4096 { self.perimeter.insert(key,r.clone()); }
        r
    }

    pub fn lots(&mut self,id:u64,p:&Polygon<f64>,spec:&ZoneSpec,axis:Vec2,cap:f64,seed:&mut u32)->Vec<Polygon<f64>> {
        let key=serde_json::to_vec(&(id,p,spec,axis,cap,*seed)).unwrap();
        if let Some((r,next))=self.candidates.get(&key) {
            self.hits+=1;
            *seed=*next;
            return r.clone()
        }
        let r=candidates(p,spec,axis,cap,seed);
        if self.candidates.len()<4096 { self.candidates.insert(key,(r.clone(),*seed)); }
        r
    }
}

#[test]
fn edit_one_zone_and_replay_random_sequence() {
    let mut cache=Blocks::default();
    let p=rect(Vec2::ZERO,Vec2::splat(100.));
    let area=MultiPolygon(vec![p.clone()]);
    for id in [1,2] {cache.net(id,area.clone(),vec![]);}
    let changed=cache.net(1,area.clone(),vec![p.clone()]);
    assert!(changed.0.is_empty());
    assert_eq!(cache.net(2,area.clone(),vec![]),area);
    assert_eq!(cache.hits,1);
    let spec=ZoneSpec{morphology:Morphology::Random,..default()};
    let (mut a,mut b)=(42,42);
    assert_eq!(cache.lots(2,&p,&spec,Vec2::X,3000.,&mut a),cache.lots(2,&p,&spec,Vec2::X,3000.,&mut b));
    assert_eq!(a,b);
    assert_eq!(cache.hits,2);
}
