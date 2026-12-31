//! Agent tools use the same validated draft path as interactive modelling.
use super::*;
use serde_json::{json,Value};
use std::hash::{Hash,Hasher};
type Reply=Result<Value,&'static str>;
pub(super) fn stamp(p:&Planning)->u64{
    let mut h=std::collections::hash_map::DefaultHasher::new();
    audit::current_stamp(p).hash(&mut h);p.locked.hash(&mut h);h.finish()
}
fn relative(points:&[Vec2],anchor:Vec2,start:usize)->Vec<[f32;2]>{
    points.iter().skip(start).take(256).map(|v|(*v-anchor).to_array()).collect()
}
pub(crate) fn call(params:&Value,p:&Planning,s:&StreetEditor,orbit:&Orbit,territory:bool,origin:Option<[f64;2]>,report:&mut audit::Panel,composer:&mut modeling::Composer,busy:bool)->Reply{
    let name=params["name"].as_str().ok_or("Нужно имя инструмента")?;
    let empty=json!({});
    let args=params.get("arguments").unwrap_or(&empty);
    let allowed:&[&str]=match name{
        "project_snapshot"=>&[],
        "project_geometry"=>&["revision","layer","offset","limit","vertex_offset","query","bbox"],
        "project_selection"=>&["revision","vertex_offset"],
        "project_analysis"=>&["revision","start"],
        "propose_geometry"=>&["revision","ops"],
        "proposal_status"|"withdraw_proposal"=>&["proposal_id"],
        _=>return Err("Инструмент не разрешён")
    };
    if args.as_object().is_none_or(|o|o.keys().any(|k|!allowed.contains(&k.as_str()))){return Err("Недопустимые аргументы")}
    if name=="proposal_status"||name=="withdraw_proposal"{
        let id=args["proposal_id"].as_str().ok_or("Нужен ID предложения")?;
        return if name=="proposal_status"{composer.mcp_status(id)}else{composer.mcp_withdraw(id)};
    }
    if !audit::ready(p,s){return Err("Дождитесь пересчёта модели.")}
    let number=|k:&str,d:u64|->Result<usize,&'static str>{match args.get(k){None=>Ok(d as usize),Some(v)=>v.as_u64().filter(|v|*v<=10_000_000).map(|v|v as usize).ok_or("Недопустимый индекс")}};
    let anchor=orbit.target.xz();
    let mut hasher=std::collections::hash_map::DefaultHasher::new();
    stamp(p).hash(&mut hasher);
    s.revision.hash(&mut hasher);territory.hash(&mut hasher);p.multi.hash(&mut hasher);
    p.strategy.vision.hash(&mut hasher);p.strategy.initiatives.hash(&mut hasher);
    for st in &s.streets{st.name.hash(&mut hasher);}
    for z in &p.zones{z.spec.caption.hash(&mut hasher);z.spec.height.to_bits().hash(&mut hasher);}
    anchor.to_array().map(f32::to_bits).hash(&mut hasher);
    origin.map(|q|q.map(f64::to_bits)).hash(&mut hasher);
    let selected=modeling::selected(p,s,territory);
    if let Some((label,_,tag))=&selected{label.hash(&mut hasher);tag.hash(&mut hasher);}
    let rev=format!("{:016x}",hasher.finish());
    if name=="project_snapshot"{
        return Ok(json!({"revision":rev,"coordinates":"metres relative to viewport center, x east y south","anchor":anchor.to_array(),"origin":origin,"workspace":if territory{"territory"}else{"planning"},"counts":{"buildings":p.buildings.len(),"streets":s.streets.len(),"zones":p.zones.len(),"territory":p.districts.len(),"parking":p.parking.len(),"stops":p.stops.len(),"boundary":usize::from(!p.boundary.is_empty())},"selected":modeling::selection_details(p,s,territory,anchor,0),"multi_selection":p.multi.iter().map(ToString::to_string).collect::<Vec<_>>(),"draft_pending":composer.preview(),"manual_draft":!p.draft.is_empty(),"strategy":{"vision":p.strategy.vision.chars().take(4000).collect::<String>(),"initiatives":p.strategy.initiatives.chars().take(4000).collect::<String>()}}))
    }
    if args["revision"].as_str()!=Some(rev.as_str()){return Err("Изменились проект, вид или выделение. Получите project_snapshot заново.")}
    match name{
        "project_geometry"=>{
            let layer=args["layer"].as_str().ok_or("Укажите слой")?;
            let start=number("offset",0)?;let take=number("limit",10)?;let vertex=number("vertex_offset",0)?;
            if !(1..=20).contains(&take){return Err("За запрос доступно от 1 до 20 объектов.")}
            let query=match args.get("query"){None=>String::new(),Some(v)=>v.as_str().filter(|q|q.chars().count()<=120).ok_or("Недопустимая строка поиска")?.to_lowercase()};
            let bbox=match args.get("bbox"){
                None=>None,
                Some(v)=>{let b:Vec<f32>=serde_json::from_value(v.clone()).map_err(|_|"Неверный bbox")?;if b.len()!=4||b.iter().any(|x|!x.is_finite())||b[0]>b[2]||b[1]>b[3]{return Err("Неверный bbox")}Some(b)}
            };
            let total=match layer{"boundary"=>usize::from(!p.boundary.is_empty()),"buildings"=>p.buildings.len(),"streets"=>s.streets.len(),"zones"=>p.zones.len(),"territory"=>p.districts.len(),"parking"=>p.parking.len(),"stops"=>p.stops.len(),_=>return Err("Неизвестный слой.")};
            let mut rows=Vec::new();
            let mut next=start.min(total);
            for i in start..total.min(start+512){
                next=i+1;
                let add=|q:&[Vec2],kind:&str|{
                    let bounds=if q.is_empty(){Value::Null}else{let mut low=Vec2::splat(f32::INFINITY);let mut high=Vec2::splat(f32::NEG_INFINITY);for v in q{low=low.min(*v-anchor);high=high.max(*v-anchor);}json!([low.x,low.y,high.x,high.y])};
                    json!({"index":i,"type":kind,"vertex_count":q.len(),"points":relative(q,anchor,vertex),"next_vertex_offset":(vertex+256<q.len()).then_some(vertex+256),"bounds":bounds})
                };
                let row=match layer{
                    "boundary"=>if i==0&&!p.boundary.is_empty(){{let mut r=add(&p.boundary,"boundary");r["id"]=json!(p.boundary_id.to_string());r}}else{break},
                    "buildings"=>{let Some(b)=p.buildings.get(i) else{break};let mut row=add(&ring_points(b.footprint.exterior()),"building");row["height"]=json!(b.height);row["imported"]=json!(b.imported);row["id"]=json!(p.building_ids.get(&b.key).map(ToString::to_string));row},
                    "streets"=>{let Some(st)=s.streets.get(i) else{break};let mut row=add(&st.points,"road");row["width"]=json!(st.profile.total());row["lanes"]=json!(st.profile.lanes);row["level"]=json!(st.layer);row["name"]=json!(st.name.chars().take(120).collect::<String>());row["id"]=json!(st.id.to_string());row},
                    "zones"=>{let Some(z)=p.zones.get(i) else{break};let mut row=add(&z.poly,z.spec.use_type.name());row["height"]=json!(z.spec.height);row["name"]=json!(z.spec.caption.chars().take(120).collect::<String>());row["id"]=json!(z.id.to_string());row},
                    "territory"=>{let Some(d)=p.districts.get(i) else{break};let mut row=add(&d.points,d.kind.label());row["name"]=json!(d.name.chars().take(80).collect::<String>());row},
                    "parking"=>{let Some(lot)=p.parking.get(i) else{break};{let mut r=add(lot,"parking");r["id"]=json!(p.parking_ids.get(i).map(ToString::to_string));r}},
                    "stops"=>{let Some(stop)=p.stops.get(i) else{break};{let mut r=add(&[stop.p],"stop");r["id"]=json!(stop.id.to_string());r}},
                    _=>return Err("Неизвестный слой.")
                };
                if !query.is_empty()&&!format!("{} {}",row["name"],row["type"]).to_lowercase().contains(&query){continue}
                if let Some(b)=bbox.as_ref(){
                    let r=&row["bounds"];
                    if r.is_null()||r[0].as_f64().unwrap_or(f64::INFINITY)>b[2] as f64||r[1].as_f64().unwrap_or(f64::INFINITY)>b[3] as f64||r[2].as_f64().unwrap_or(f64::NEG_INFINITY)<b[0] as f64||r[3].as_f64().unwrap_or(f64::NEG_INFINITY)<b[1] as f64{continue}
                }
                rows.push(row);
                if rows.len()==take{break}
            }
            Ok(json!({"revision":rev,"objects":rows,"offset":start,"vertex_offset":vertex,"total_layer_objects":total,"next_offset":(next<total).then_some(next)}))
        }
        "project_selection"=>Ok(json!({"revision":rev,"selected":modeling::selection_details(p,s,territory,anchor,number("vertex_offset",0)?)})),
        "project_analysis"=>{
            let start=match args.get("start"){None=>false,Some(v)=>v.as_bool().ok_or("start должен быть boolean")?};
            let mut data=report.mcp_report(p,s,territory,start);
            data["revision"]=json!(rev);Ok(data)
        },
        "propose_geometry"=>{
            if busy||args.as_object().is_none_or(|o|o.len()!=2){return Err("Завершите текущий запрос и передайте только revision и ops.")}
            composer.stage_mcp(&json!({"ops":args["ops"]}).to_string(),p,s,anchor,territory,origin)
        }
        _=>Err("Инструмент не разрешён")
    }
}
#[cfg(test)]mod tests{
    use super::*;
    fn ready(p:&mut Planning,s:&mut StreetEditor){p.dirty=false;s.dirty=false;p.last_revision=s.revision;}
    fn invoke(p:&Planning,s:&StreetEditor,c:&mut modeling::Composer,q:Value)->Reply{
        call(&q,p,s,&Orbit{yaw:0.,pitch:0.,distance:300.,target:Vec3::ZERO,top:true},true,None,&mut audit::Panel::default(),c,false)
    }
    #[test]fn no_write_without_review(){
        let mut p=Planning::default();let mut s=StreetEditor::default();ready(&mut p,&mut s);
        let mut model=modeling::Composer::default();
        let snap=invoke(&p,&s,&mut model,json!({"name":"project_snapshot"})).unwrap();
        let rev=&snap["revision"];
        assert!(invoke(&p,&s,&mut model,json!({"name":"project_geometry","arguments":{"revision":rev,"layer":"zones","limit":21}})).is_err());
        let mut req=json!({"name":"propose_geometry","arguments":{"revision":"stale","ops":[{"kind":"park","name":"Fixture park","size":[34,70]},{"kind":"water","size":[10,12],"offset":[100,0]}]}});
        assert!(invoke(&p,&s,&mut model,req.clone()).is_err());
        req["arguments"]["revision"]=rev.clone();
        let proposal=invoke(&p,&s,&mut model,req.clone()).unwrap();
        let id=&proposal["proposal_id"];
        assert_eq!(proposal["applied"],false);
        assert!(invoke(&p,&s,&mut model,req).is_err());assert!(model.preview());assert!(p.districts.is_empty());
        assert_eq!(invoke(&p,&s,&mut model,json!({"name":"proposal_status","arguments":{"proposal_id":id}})).unwrap()["status"],"preview_only");
        assert!(invoke(&p,&s,&mut model,json!({"name":"withdraw_proposal","arguments":{"proposal_id":"incorrect"}})).is_err());
        assert!(model.preview());
        model.apply_preview(&mut p,&mut s,None,true).unwrap();
        assert_eq!(p.districts.len(),2);
        // Receipts are available during regeneration, and cannot apply/cancel again.
        assert_eq!(invoke(&p,&s,&mut model,json!({"name":"proposal_status","arguments":{"proposal_id":id}})).unwrap()["status"],"applied");
        assert!(invoke(&p,&s,&mut model,json!({"name":"withdraw_proposal","arguments":{"proposal_id":id}})).is_err());
        ready(&mut p,&mut s);
        let new=invoke(&p,&s,&mut model,json!({"name":"project_snapshot"})).unwrap();
        assert_ne!(new["revision"],*rev);
        let data=invoke(&p,&s,&mut model,json!({"name":"project_geometry","arguments":{"revision":new["revision"],"layer":"territory","query":"Fixture","bbox":[-50,-50,50,50]}})).unwrap();
        assert_eq!(data["objects"].as_array().unwrap().len(),1);
        assert_eq!(data["objects"][0]["name"],"Fixture park");
        let p2=invoke(&p,&s,&mut model,json!({"name":"propose_geometry","arguments":{"revision":new["revision"],"ops":[{"kind":"park","size":[15,20],"offset":[200,0]}]}})).unwrap();
        let withdrawn=invoke(&p,&s,&mut model,json!({"name":"withdraw_proposal","arguments":{"proposal_id":p2["proposal_id"]}})).unwrap();
        assert_eq!(withdrawn["status"],"discarded");assert_eq!(p.districts.len(),2);
    }
    #[test]fn invalid_batch_is_atomic(){
        let mut p=Planning::default();let mut s=StreetEditor::default();ready(&mut p,&mut s);
        let mut model=modeling::Composer::default();
        let rev=invoke(&p,&s,&mut model,json!({"name":"project_snapshot"})).unwrap()["revision"].clone();
        for ops in [json!([{"kind":"park","size":[30,30]},{"kind":"delete","id":1}]),json!([{"kind":"park","size":[30,30],"unexpected":"exec"}]),json!([{"kind":"park","size":[0,0]}])]{
            assert!(invoke(&p,&s,&mut model,json!({"name":"propose_geometry","arguments":{"revision":rev,"ops":ops}})).is_err());
            assert!(!model.preview());assert!(p.districts.is_empty());
        }
    }
}
