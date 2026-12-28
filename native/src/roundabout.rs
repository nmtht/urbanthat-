use super::*;

// Trim outward from a node along the original polyline. Retain the original
// direction on both halves so one-way rules survive a split.
fn trim(street:&Street, center:Vec2, reversed:bool, radius:f32)->Result<Vec<Vec2>, &'static str>{
    let mut pts=street.points.clone();
    if reversed {pts.reverse();}
    let i=pts.windows(2).position(|w|closest(center,w[0],w[1]).distance(center)<3.01)
        .ok_or("Approach moved. Select the junction again.")?;
    let tail=&pts[i+1..];
    let j=tail.iter().position(|p|p.distance(center)>radius)
        .ok_or("Approach too short. Reduce the radius.")?;
    let mut inside=if j==0 {center}else{tail[j-1]};
    let mut outside=tail[j];
    for _ in 0..20 {
        let mid=(inside+outside)*0.5;
        if mid.distance(center)<radius {inside=mid;} else {outside=mid;}
    }
    let mut path=vec![outside];
    path.extend_from_slice(&tail[j..]);
    path.dedup_by(|a,b|a.distance(*b)<0.2);
    if path.len()<2 || path.last().unwrap().distance(center)<radius+4. ||
        path.windows(2).any(|w|closest(center,w[0],w[1]).distance(center)<radius-0.1){
        return Err("Insufficient space or a looping approach. Reduce radius.");
    }
    Ok(path)
}

pub(super) fn convert(editor:&StreetEditor,node:&Junction,r:f32,turbo:bool)->Result<Vec<Street>, &'static str>{
    let keys=node.approaches().ok_or("Select a ground-level street junction.")?;
    if turbo && keys.len()!=4 {return Err("Turbo layout requires four approaches.");}
    if editor.junction_edits.iter().any(|e|e.approaches.iter().any(|a|keys.iter().any(|k|k.street==a.street))){
        return Err("Reset saved junction rules on these roads before splitting them.");
    }
    if editor.approaches.iter().any(|(p,_,_)|p.distance(node.p)<r+3.) {
        return Err("A structure landing overlaps the proposed ring.");
    }
    let mut result=editor.streets.clone();
    let mut used=std::collections::HashSet::new();
    let mut entries=Vec::new();
    for key in keys {
        let i=editor.streets.iter().position(|s|s.id==key.street).ok_or("Missing approach")?;
        let mut road=editor.streets[i].clone();
        if road.profile.band_count(BandKind::Travel)==0 {return Err("Motor approaches required.");}
        let mut path=trim(&road,node.p,key.reversed,r)?;
        let p=path[0];
        entries.push(((p-node.p).to_angle(),p,road.profile.total()));
        if key.reversed {path.reverse();}
        road.points=path;
        if used.insert(i){result[i]=road;}else{road.id=new_id(); result.push(road);}
    }
    for (i,s) in editor.streets.iter().enumerate(){
        if !used.contains(&i) && s.layer==0 && s.points.windows(2).any(|w|
            closest(node.p,w[0],w[1]).distance(node.p)<r+3.+s.profile.total()/2.) {
            return Err("Another street overlaps the ring. Reduce radius.");
        }
    }
    entries.sort_by(|a,b|b.0.total_cmp(&a.0));
    let n=entries.len();
    let mut arc=|i:usize,skip:usize,spiral:bool|->Result<(),&'static str>{
        let (a,p,w)=entries[i];
        let (b,q,z)=entries[(i+skip)%n];
        let sweep=(a-b).rem_euclid(std::f32::consts::TAU);
        if p.distance(q)<(w+z)*0.5+5. || sweep<0.5 {return Err("Approaches too close. Increase radius.");}
        let count=(sweep*r/2.).ceil().max(8.) as usize;
        let mut points=vec![p];
        for k in 1..count {
            let t=k as f32/count as f32;
            // A channelized inner path enters rapidly, then spirals outward.
            let inset=if spiral {4.25*(1.-(1.-t).powi(8))*(1.-t.powi(5))}else{0.};
            points.push(node.p+Vec2::from_angle(a-sweep*t)*(r-inset));
        }
        points.push(q);
        let name=if spiral{"Turbo · spiral"}else if turbo{"Turbo · outer"}else{"Roundabout"};
        result.push(Street{id:new_id(),name:format!("{name} {}",i+1),layer:0,points,
            profile:Profile{lanes:1,lane_width:if turbo{3.5}else{4.5},direction:Direction::Forward,
                radius:2.,sidewalk:0.,speed_limit_kph:Some(25),lamps:false,..default()}});
        Ok(())
    };
    for i in 0..n {arc(i,1,false)?;}
    if turbo {arc(0,2,true)?;arc(2,2,true)?;}
    Ok(result)
}

#[test]
fn ring_keeps_center_empty_and_routable(){
    let mut e=StreetEditor::default();
    for v in [Vec2::X,Vec2::Y] {e.add(vec![-v*60.,v*60.]);}
    let segs:Vec<_>=e.streets.iter().enumerate().map(|(i,s)|Segment{street:i,
        a:s.points[0],b:s.points[1],offset:0.,len:120.}).collect();
    let node=intersections(&segs,&e.streets).remove(0);
    for turbo in [false,true] {
        let roads=convert(&e,&node,20.,turbo).unwrap();
        assert_eq!(roads.len(),if turbo{10}else{8});
        assert!(roads.iter().all(|s|s.points.iter().all(|p|p.length()>14.)));
        let g=build_network(&roads,&[],&[]);
        assert_eq!(g.stats.components,1);
        let mut updated=StreetEditor::default();
        updated.streets=e.streets.clone();
        updated.remember_ring(&roads,node.p,20.);
        updated.streets=roads;
        let find=|x:Vec2|g.nodes.iter().position(|(p,_)|p.distance(x)<0.4).unwrap();
        assert!(g.drive(&updated,find(-Vec2::X*60.),find(Vec2::Y*60.)).is_some());
        updated.rings=serde_json::from_str(&serde_json::to_string(&updated.rings).unwrap()).unwrap();
        updated.restore_ring(0);
        assert!(updated.streets==e.streets);
    }
    assert!(convert(&e,&node,70.,false).is_err());
    assert_eq!(e.streets.len(),2);
}
