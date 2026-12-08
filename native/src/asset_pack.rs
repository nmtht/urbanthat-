use super::*;
use serde_json::Value;
use std::{io::Read,path::{Path,PathBuf,Component},sync::{Mutex,OnceLock,mpsc},time::Duration};

pub const HDR_FILES:[&str;2]=["pisa_diffuse_rgb9e5_zstd.ktx2","pisa_specular_rgb9e5_zstd.ktx2"];
const TREES:[(&str,&str);2]=[("tree_small_02","tree"),("fir_tree_01","fir")];
const MAX_FILE:u64=128*1024*1024;
static ROOT:OnceLock<PathBuf>=OnceLock::new();
pub fn asset_root()->&'static Path{
    ROOT.get_or_init(||{
        let root=std::env::var_os("URBANTHAT_ASSETS").map(PathBuf::from).unwrap_or_else(||{
            let source=PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            if source.join("Cargo.toml").is_file(){source.join("assets")}
            else{std::env::var_os("HOME").or_else(||std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(||PathBuf::from(".")).join(".urbanthat").join("assets")}
        });
        if root.is_absolute(){root}else{std::env::current_dir().unwrap_or_else(|_|PathBuf::from(".")).join(root)}
    }).as_path()
}
pub fn map_path(slug:&str,res:&str,kind:&str)->Option<String>{
    ["jpg","png"].into_iter().map(|ext|format!("materials/{slug}/{res}/{kind}.{ext}")).find(|p|asset_root().join(p).is_file())
}
pub fn complete_set(slug:&str,res:&str)->bool{map_path(slug,res,"diff").is_some()}
pub fn tree_path(name:&str)->Option<String>{
    [format!("trees/{name}.glb"),format!("trees/{name}/model.gltf")].into_iter().find(|p|asset_root().join(p).is_file())
}
fn fetch(agent:&ureq::Agent,url:&str,limit:u64)->Result<Vec<u8>,String>{
    let mut last=String::new();
    for attempt in 0..2{
        match agent.get(url).set("User-Agent","UrbanThatNative/0.4 (https://github.com/nmtht/urbanthat-)").call(){
            Ok(response)=>{let mut data=vec![];match response.into_reader().take(limit+1).read_to_end(&mut data){Ok(_) if data.len() as u64<=limit&&!data.is_empty()=>return Ok(data),Ok(_)=>return Err(format!("Invalid or oversized asset: {url}")),Err(e)=>last=e.to_string()}},
            Err(e)=>last=e.to_string(),
        }
        if attempt==0{std::thread::sleep(Duration::from_millis(650));}
    }Err(format!("{url}: {last}"))
}
fn api(agent:&ureq::Agent,slug:&str)->Result<Value,String>{let bytes=fetch(agent,&format!("https://api.polyhaven.com/files/{slug}"),8*1024*1024)?;serde_json::from_slice(&bytes).map_err(|e|format!("{slug}: {e}"))}
pub(crate) fn atomic(path:&Path,bytes:&[u8])->Result<(),String>{
    if let Some(parent)=path.parent(){std::fs::create_dir_all(parent).map_err(|e|e.to_string())?;}
    let tmp=path.with_extension(format!("part-{}",new_id()));let result=std::fs::write(&tmp,bytes).and_then(|_|std::fs::rename(&tmp,path));if result.is_err(){let _=std::fs::remove_file(tmp);}result.map_err(|e|e.to_string())
}
fn verified(bytes:&[u8],meta:&Value)->bool{
    if bytes.is_empty(){return false}
    if let Some(size)=meta["size"].as_u64(){if size!=bytes.len() as u64{return false}}
    if let Some(hash)=meta["md5"].as_str().or_else(||meta["hash"].as_str()){if hash.len()==32&&format!("{:x}",md5::compute(bytes))!=hash.to_ascii_lowercase(){return false}}
    true
}
fn download(agent:&ureq::Agent,meta:&Value,path:&Path,check:impl Fn(&[u8])->bool)->Result<(),String>{
    if let Ok(bytes)=std::fs::read(path){if verified(&bytes,meta)&&check(&bytes){return Ok(())}}
    let url=meta["url"].as_str().ok_or("Asset metadata has no download URL")?;
    if !url.starts_with("https://"){return Err("Only HTTPS asset downloads are allowed".into())}
    let bytes=fetch(agent,url,MAX_FILE)?;
    if !verified(&bytes,meta)||!check(&bytes){return Err(format!("Invalid downloaded file: {}",path.display()))}
    atomic(path,&bytes)
}
fn image_ok(bytes:&[u8])->bool{image::load_from_memory(bytes).is_ok_and(|i|i.width()>0&&i.height()>0)}
fn provider_map(agent:&ureq::Agent,slug:&str,data:&Value,res:&str,kind:&str,aliases:&[&str])->Result<bool,String>{
    for alias in aliases{let Some((_,map))=data.as_object().and_then(|o|o.iter().find(|(k,_)|k.eq_ignore_ascii_case(alias)))else{continue};for ext in ["jpg","jpeg","png"]{let Some((_,meta))=map[res].as_object().and_then(|o|o.iter().find(|(k,_)|k.eq_ignore_ascii_case(ext)))else{continue};if meta["url"].is_string(){let ext=if ext=="jpeg"{"jpg"}else{ext};download(agent,meta,&asset_root().join(format!("materials/{slug}/{res}/{kind}.{ext}")),image_ok)?;return Ok(true)}}}Ok(false)
}
fn material_set(agent:&ureq::Agent,slug:&str,data:&Value,res:&str)->Result<(),String>{
    if !provider_map(agent,slug,data,res,"diff",&["diff","diffuse","albedo","basecolor","color"])?{return Err(format!("{slug}/{res}: no compatible color map; provider keys: {}",data.as_object().map(|o|o.keys().cloned().collect::<Vec<_>>().join(", ")).unwrap_or_default()))}
    let _=provider_map(agent,slug,data,res,"nor_gl",&["nor_gl","normal_gl","normal"])?;
    if !provider_map(agent,slug,data,res,"arm",&["arm","orm"])?{
        let _=provider_map(agent,slug,data,res,"rough",&["rough","roughness"])?;
        let _=provider_map(agent,slug,data,res,"ao",&["ao","ambient_occlusion"])?;
        let _=provider_map(agent,slug,data,res,"metal",&["metal","metallic","metalness"])?;
        let read=|kind|map_path(slug,res,kind).and_then(|p|image::open(asset_root().join(p)).ok()).map(|im|im.to_luma8());
        let rough=read("rough");let ao=read("ao");let metal=read("metal");
        if let Some(size)=rough.as_ref().or(ao.as_ref()).or(metal.as_ref()).map(|i|i.dimensions()){
            let resize=|im:Option<image::GrayImage>,fallback:u8|im.map(|i|image::imageops::resize(&i,size.0,size.1,image::imageops::FilterType::Triangle)).unwrap_or_else(||image::GrayImage::from_pixel(size.0,size.1,image::Luma([fallback])));
            let r=resize(rough,220);let a=resize(ao,255);let m=resize(metal,0);
            let arm=image::RgbImage::from_fn(size.0,size.1,|x,y|image::Rgb([a.get_pixel(x,y)[0],r.get_pixel(x,y)[0],m.get_pixel(x,y)[0]]));
            let mut out=std::io::Cursor::new(Vec::new());image::DynamicImage::ImageRgb8(arm).write_to(&mut out,image::ImageFormat::Png).map_err(|e|e.to_string())?;
            atomic(&asset_root().join(format!("materials/{slug}/{res}/arm.png")),out.get_ref())?;
        }
    }Ok(())
}
fn hdr_ok(b:&[u8])->bool{b.starts_with(b"\xabKTX 20\xbb\r\n\x1a\n")}
fn environment_maps(agent:&ureq::Agent)->Result<(),String>{
    for name in HDR_FILES{
        let path=asset_root().join("environment").join(name);
        if std::fs::read(&path).is_ok_and(|b|hdr_ok(&b)){continue}
        let mut errors=vec![];let mut success=false;
        for base in ["https://raw.githubusercontent.com/bevyengine/bevy/v0.15.3/assets/environment_maps/","https://media.githubusercontent.com/media/bevyengine/bevy/v0.15.3/assets/environment_maps/"]{
            match download(agent,&serde_json::json!({"url":format!("{base}{name}")}),&path,hdr_ok){Ok(())=>{success=true;break},Err(e)=>errors.push(e)}
        }
        if !success{return Err(errors.join("; "))}
    }Ok(())
}
fn collect_urls<'a>(v:&'a Value,out:&mut Vec<&'a Value>){match v{Value::Object(o)=>{if v["url"].is_string(){out.push(v)}for value in o.values(){collect_urls(value,out);}},Value::Array(a)=>for value in a{collect_urls(value,out)},_=>{}}}
fn safe_uri(uri:&str)->Option<PathBuf>{
    // Poly Haven glTF files use relative paths. Do not write outside the model folder.
    if uri.contains(':')||uri.contains('\\')||uri.contains('?')||uri.contains('#')||uri.contains('%'){return None}
    let p=PathBuf::from(uri);if p.as_os_str().is_empty()||p.components().any(|c|!matches!(c,Component::Normal(_))){None}else{Some(p)}
}
fn vec3(v:&Value,fallback:Vec3)->Vec3{
    let Some(a)=v.as_array().filter(|a|a.len()==3)else{return fallback};Vec3::new(a[0].as_f64().unwrap_or(fallback.x as f64) as f32,a[1].as_f64().unwrap_or(fallback.y as f64) as f32,a[2].as_f64().unwrap_or(fallback.z as f64) as f32)
}
fn node_matrix(node:&Value)->Mat4{
    if let Some(a)=node["matrix"].as_array().filter(|a|a.len()==16){let vals=std::array::from_fn(|i|a[i].as_f64().unwrap_or(0.) as f32);return Mat4::from_cols_array(&vals)}
    let r=node["rotation"].as_array().filter(|a|a.len()==4).map(|a|Quat::from_xyzw(a[0].as_f64().unwrap_or(0.) as f32,a[1].as_f64().unwrap_or(0.) as f32,a[2].as_f64().unwrap_or(0.) as f32,a[3].as_f64().unwrap_or(1.) as f32)).unwrap_or(Quat::IDENTITY);
    Mat4::from_scale_rotation_translation(vec3(&node["scale"],Vec3::ONE),r,vec3(&node["translation"],Vec3::ZERO))
}
fn bounds_node(doc:&Value,index:usize,parent:Mat4,depth:u32,lo:&mut Vec3,hi:&mut Vec3,count:&mut u64){
    if depth>64{return}let node=&doc["nodes"][index];let world=parent*node_matrix(node);
    if let Some(mesh)=node["mesh"].as_u64(){if let Some(prims)=doc["meshes"][mesh as usize]["primitives"].as_array(){for p in prims{
        if let Some(i)=p["attributes"]["POSITION"].as_u64(){let a=&doc["accessors"][i as usize];let min=vec3(&a["min"],Vec3::ZERO);let max=vec3(&a["max"],Vec3::ZERO);for x in [min.x,max.x]{for y in [min.y,max.y]{for z in [min.z,max.z]{let v=world.transform_point3(Vec3::new(x,y,z));*lo=lo.min(v);*hi=hi.max(v);}}}
            let indices=p["indices"].as_u64().map(|j|doc["accessors"][j as usize]["count"].as_u64().unwrap_or(0)).unwrap_or(a["count"].as_u64().unwrap_or(0));*count=count.saturating_add(indices/3);
        }
    }}}
    if let Some(children)=node["children"].as_array(){for c in children{if let Some(i)=c.as_u64(){bounds_node(doc,i as usize,world,depth+1,lo,hi,count);}}}
}
fn normalize_tree(doc:&mut Value)->Result<u64,String>{
    let scene=doc["scene"].as_u64().unwrap_or(0) as usize;
    let roots=doc["scenes"][scene]["nodes"].as_array().ok_or("glTF has no scene roots")?.clone();
    let mut lo=Vec3::splat(f32::INFINITY);let mut hi=Vec3::splat(f32::NEG_INFINITY);let mut count=0;
    for root in &roots{if let Some(i)=root.as_u64(){bounds_node(doc,i as usize,Mat4::IDENTITY,0,&mut lo,&mut hi,&mut count);}}
    if !lo.is_finite()||!hi.is_finite()||hi.y-lo.y<0.01||count==0||count>3_000_000{return Err(format!("Unsupported vegetation bounds or triangle count: {count}"))}
    let center=Vec3::new((lo.x+hi.x)/2.,lo.y,(lo.z+hi.z)/2.);let scale=6./(hi.y-lo.y);
    let nodes=doc["nodes"].as_array_mut().ok_or("glTF has no nodes")?;let index=nodes.len();
    nodes.push(serde_json::json!({"name":"UrbanThat normalized vegetation","children":roots,"scale":[scale,scale,scale],"translation":[-center.x*scale,-center.y*scale,-center.z*scale]}));
    doc["scenes"][scene]["nodes"]=serde_json::json!([index]);
    // The Bevy loader selects Scene0 consistently.
    if scene!=0{let selected=doc["scenes"][scene].clone();doc["scenes"]=serde_json::json!([selected]);doc["scene"]=serde_json::json!(0);}
    Ok(count)
}
fn install_tree(agent:&ureq::Agent,slug:&str,name:&str)->Result<(),String>{
    if tree_path(name).is_some(){return Ok(())}
    let data=api(agent,slug)?;let mut urls=vec![];collect_urls(&data["gltf"]["1k"],&mut urls);
    let primary=urls.iter().copied().find(|v|v["url"].as_str().is_some_and(|s|s.ends_with(".gltf"))).ok_or("Provider has no 1K glTF file")?;
    let bytes=fetch(agent,primary["url"].as_str().unwrap(),8*1024*1024)?;
    if !verified(&bytes,primary){return Err("glTF checksum mismatch".into())}
    let mut doc:Value=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
    let count=normalize_tree(&mut doc)?;
    let folder=asset_root().join("trees").join(name);
    let mut total=0_u64;
    for key in ["buffers","images"]{if let Some(items)=doc[key].as_array(){for item in items{
        let Some(uri)=item["uri"].as_str()else{continue};if uri.starts_with("data:"){continue}
        let rel=safe_uri(uri).ok_or_else(||format!("Unsafe glTF dependency: {uri}"))?;
        let filename=rel.file_name().and_then(|p|p.to_str()).ok_or("Invalid glTF file name")?;
        let meta=urls.iter().copied().find(|v|v["url"].as_str().is_some_and(|s|s.rsplit('/').next()==Some(filename))).ok_or_else(||format!("Missing provider dependency: {uri}"))?;
        total=total.saturating_add(meta["size"].as_u64().unwrap_or(0));if total>300*1024*1024{return Err("Vegetation asset exceeds download budget".into())}
        download(agent,meta,&folder.join(rel),|b|!b.is_empty())?;
    }}}
    // Publish the normalized scene last so partial downloads are never loaded.
    atomic(&folder.join("model.gltf"),&serde_json::to_vec(&doc).map_err(|e|e.to_string())?)?;
    atomic(&folder.join("triangles.txt"),count.to_string().as_bytes())?;
    Ok(())
}
#[derive(Clone)]
pub enum PackEvent{Progress(String,usize,usize),Ready,Error(String),Done}
pub fn install_pack(high:bool,emit:impl Fn(PackEvent)){
    let agent=ureq::AgentBuilder::new().timeout(Duration::from_secs(60)).build();
    let total=MATERIALS.len()*(if high{2}else{1})+1;let mut done=0;
    // Load default roles first, then the rest of the library.
    let order=[0,1,2,4,3,5,6,7,8,9,10,11];
    for res in if high{vec!["1k","2k"]}else{vec!["1k"]}{
        for idx in order{let (name,slug)=MATERIALS[idx];emit(PackEvent::Progress(format!("{name} · {res}"),done,total));
            match api(&agent,slug).and_then(|data|material_set(&agent,slug,&data,res)){Ok(())=>emit(PackEvent::Ready),Err(e)=>emit(PackEvent::Error(format!("{name} {res}: {e}")))}done+=1;
        }
    }
    emit(PackEvent::Progress("HDR environment".into(),done,total));match environment_maps(&agent){Ok(())=>emit(PackEvent::Ready),Err(e)=>emit(PackEvent::Error(e))}done+=1;
    emit(PackEvent::Progress("Finished".into(),total,total));emit(PackEvent::Done);
}
#[derive(Resource,Default)]
pub struct AssetPack{pub running:bool,pub message:String,pub done:usize,pub total:usize,pub errors:Vec<String>,pub request:Option<bool>,pub auto_checked:bool,rx:Option<Mutex<mpsc::Receiver<PackEvent>>>}
impl AssetPack{
    fn start(&mut self,high:bool){if self.running{return}let (tx,rx)=mpsc::channel();self.rx=Some(Mutex::new(rx));self.running=true;self.errors.clear();self.done=0;self.total=0;self.message="Connecting to Poly Haven…".into();std::thread::spawn(move||install_pack(high,|e|{let _=tx.send(e);}));}
}
pub fn poll_asset_pack(mut pack:ResMut<AssetPack>,mut library:ResMut<VisualLibrary>){
    if !pack.auto_checked{pack.auto_checked=true;pack.message="Bundled starter assets ready. Optional online packs can be installed here.".into();}
    if let Some(high)=pack.request.take(){pack.start(high);}
    let mut events=vec![];if let Some(rx)=&pack.rx{if let Ok(rx)=rx.lock(){loop{match rx.try_recv(){Ok(e)=>events.push(e),Err(mpsc::TryRecvError::Disconnected)=>{if !events.iter().any(|e|matches!(e,PackEvent::Done)){events.push(PackEvent::Error("Asset downloader disconnected".into()));events.push(PackEvent::Done);}break},Err(mpsc::TryRecvError::Empty)=>break}}}}
    for e in events{match e{PackEvent::Progress(name,done,total)=>{pack.message=name;pack.done=done;pack.total=total;},PackEvent::Ready=>library.invalidate(),PackEvent::Error(e)=>pack.errors.push(e),PackEvent::Done=>{pack.running=false;pack.rx=None;pack.message=if pack.errors.is_empty(){"Visual pack installed".into()}else{"Finished with errors — retry available".into()};library.invalidate();}}}
}
pub fn pack_cli(high:bool)->bool{let failed=std::cell::Cell::new(false);install_pack(high,|e|match e{PackEvent::Progress(s,d,t)=>println!("[{d}/{t}] {s}"),PackEvent::Error(s)=>{failed.set(true);eprintln!("{s}")},_=>{}});!failed.get()}
#[cfg(test)]mod tests{use super::*;
#[test]fn safe_dependencies(){assert!(safe_uri("textures/tree.png").is_some());assert!(safe_uri("../escape").is_none());assert!(safe_uri("/tmp/escape").is_none());}
#[test]fn checksum_validation(){assert!(verified(b"hello",&serde_json::json!({"size":5,"md5":"5d41402abc4b2a76b9719d911017c592"})));assert!(!verified(b"wrong",&serde_json::json!({"size":5,"md5":"5d41402abc4b2a76b9719d911017c592"})));}
#[test]fn gltf_normalization(){let mut d=serde_json::json!({"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],"meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"accessors":[{"min":[-1,2,-1],"max":[1,12,1],"count":3}]});assert_eq!(normalize_tree(&mut d).unwrap(),1);assert_eq!(d["scenes"][0]["nodes"][0],1);}
}
