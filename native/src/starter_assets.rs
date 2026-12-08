use super::*;
use std::io::{Cursor,Read};
use serde_json::{json,Value};

const TEXTURES:&[(&str,&[u8])]=&[
("asphalt/diff.jpg",include_bytes!("../assets/starter/asphalt/diff.jpg")),
("asphalt/nor_gl.jpg",include_bytes!("../assets/starter/asphalt/nor_gl.jpg")),
("brick/diff.jpg",include_bytes!("../assets/starter/brick/diff.jpg")),
("brick/nor_gl.jpg",include_bytes!("../assets/starter/brick/nor_gl.jpg")),
("plaster/diff.jpg",include_bytes!("../assets/starter/plaster/diff.jpg")),
("plaster/nor_gl.jpg",include_bytes!("../assets/starter/plaster/nor_gl.jpg")),
("concrete/diff.jpg",include_bytes!("../assets/starter/concrete/diff.jpg")),
("concrete/nor_gl.jpg",include_bytes!("../assets/starter/concrete/nor_gl.jpg")),
("grass/diff.jpg",include_bytes!("../assets/starter/grass/diff.jpg")),
("grass/rough.jpg",include_bytes!("../assets/starter/grass/rough.jpg")),
("paving/diff.jpg",include_bytes!("../assets/starter/paving/diff.jpg")),
("paving/nor_gl.jpg",include_bytes!("../assets/starter/paving/nor_gl.jpg")),
("paving/rough.jpg",include_bytes!("../assets/starter/paving/rough.jpg")),
];
const TREE:&[u8]=include_bytes!("../assets/starter/tree/acacia.npz");
const LEAVES:&[&[u8]]=&[
include_bytes!("../assets/starter/tree/acacia_cards.part0"),include_bytes!("../assets/starter/tree/acacia_cards.part1"),
include_bytes!("../assets/starter/tree/acacia_cards.part2"),include_bytes!("../assets/starter/tree/acacia_cards.part3"),
include_bytes!("../assets/starter/tree/acacia_cards.part4"),include_bytes!("../assets/starter/tree/acacia_cards.part5"),
include_bytes!("../assets/starter/tree/acacia_cards.part6"),include_bytes!("../assets/starter/tree/acacia_cards.part7"),
];
const WOOD0:&[u8]=include_bytes!("../assets/starter/tree/acacia_0_base.jpg");
const WOOD1:&[u8]=include_bytes!("../assets/starter/tree/acacia_1_base.jpg");
fn put(path:&str,bytes:&[u8])->Result<(),String>{let p=asset_root().join(path);if std::fs::read(&p).is_ok_and(|b|b==bytes){return Ok(())}asset_pack::atomic(&p,bytes)}
pub fn install_starter()->Result<(),String>{
    for (name,bytes) in TEXTURES{put(&format!("starter/{name}"),bytes)?;}
    for name in ["grass","paving"]{let path=format!("starter/{name}/arm.png");if !asset_root().join(&path).is_file(){let rough=image::open(asset_root().join(format!("starter/{name}/rough.jpg"))).map_err(|e|e.to_string())?.to_luma8();
        let arm=image::RgbImage::from_fn(rough.width(),rough.height(),|x,y|image::Rgb([255,rough.get_pixel(x,y)[0],0]));
        let mut buf=Cursor::new(Vec::new());image::DynamicImage::ImageRgb8(arm).write_to(&mut buf,image::ImageFormat::Png).map_err(|e|e.to_string())?;put(&path,buf.get_ref())?;
    }}
    let (doc,buffer,triangles)=tree_data()?;
    // The complete model is published only after its geometry and textures exist.
    let folder="starter/tree/render_v1";
    if !asset_root().join(format!("{folder}/model.gltf")).is_file()||!asset_root().join(format!("{folder}/mesh.bin")).is_file()||!asset_root().join(format!("{folder}/leaves.png")).is_file()||!asset_root().join(format!("{folder}/wood0.jpg")).is_file()||!asset_root().join(format!("{folder}/wood1.jpg")).is_file(){
        let leaves=LEAVES.concat();image::load_from_memory(&leaves).map_err(|e|format!("Tree foliage atlas: {e}"))?;
        put(&format!("{folder}/leaves.png"),&leaves)?;put(&format!("{folder}/wood0.jpg"),WOOD0)?;put(&format!("{folder}/wood1.jpg"),WOOD1)?;
        put(&format!("{folder}/mesh.bin"),&buffer)?;put(&format!("{folder}/triangles.txt"),triangles.to_string().as_bytes())?;
        put(&format!("{folder}/model.gltf"),&serde_json::to_vec(&doc).map_err(|e|e.to_string())?)?;
    }
    Ok(())
}
fn npy(zip:&mut zip::ZipArchive<Cursor<&[u8]>>,name:&str,dtype:&str)->Result<Vec<u8>,String>{
    let mut entry=zip.by_name(name).map_err(|e|format!("{name}: {e}"))?;
    if entry.size()>8*1024*1024{return Err("Tree array too large".into())}
    let mut bytes=vec![];entry.read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len()<10||&bytes[..6]!=b"\x93NUMPY"{return Err("Invalid NPY header".into())}
    let (start,len)=match bytes[6]{1=>(10,u16::from_le_bytes([bytes[8],bytes[9]]) as usize),2|3 if bytes.len()>=12=>(12,u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize),_=>return Err("Unsupported NPY version".into())};
    let end=start+len;if end>bytes.len(){return Err("Truncated NPY".into())}
    let header=std::str::from_utf8(&bytes[start..end]).map_err(|e|e.to_string())?;
    if !header.contains(dtype)||!header.contains("False"){return Err(format!("Unexpected tree array dtype/layout in {name}: {header}"))}
    Ok(bytes[end..].to_vec())
}
fn tree_data()->Result<(Value,Vec<u8>,usize),String>{
    let mut zip=zip::ZipArchive::new(Cursor::new(TREE)).map_err(|e|e.to_string())?;
    let meta=npy(&mut zip,"meta.json.npy","u1")?;let meta:Value=serde_json::from_slice(&meta).map_err(|e|e.to_string())?;
    let mut blob=vec![];let mut views=vec![];let mut accessors=vec![];let mut primitives=vec![];let mut count=0usize;
    let mut min=Vec3::splat(f32::INFINITY);let mut max=Vec3::splat(f32::NEG_INFINITY);
    for (prefix,mat_key) in [("0.0.cards","cards"),("0.0.wood.tree_small_02_branches","tree_small_02_branches"),("0.0.wood.tree_small_02_trunk","tree_small_02_trunk")]{
        let p=npy(&mut zip,&format!("{prefix}.P.npy"),"f4")?;let n=npy(&mut zip,&format!("{prefix}.N.npy"),"f4")?;let uv=npy(&mut zip,&format!("{prefix}.UV.npy"),"f4")?;let idx=npy(&mut zip,&format!("{prefix}.I.npy"),"u4")?;
        if p.is_empty()||p.len()%12!=0||n.len()!=p.len()||uv.len()!=p.len()/3*2||idx.len()%12!=0{return Err("Invalid optimized tree mesh arrays".into())}
        let vertices=p.len()/12;let mut lo=Vec3::splat(f32::INFINITY);let mut hi=Vec3::splat(f32::NEG_INFINITY);
        for v in p.chunks_exact(12){let x=Vec3::new(f32::from_le_bytes(v[..4].try_into().unwrap()),f32::from_le_bytes(v[4..8].try_into().unwrap()),f32::from_le_bytes(v[8..].try_into().unwrap()));if !x.is_finite(){return Err("Nonfinite tree vertex".into())}lo=lo.min(x);hi=hi.max(x);}
        if idx.chunks_exact(4).any(|x|u32::from_le_bytes(x.try_into().unwrap()) as usize>=vertices){return Err("Tree index out of bounds".into())}
        min=min.min(lo);max=max.max(hi);count+=idx.len()/12;
        let mut add=|bytes:Vec<u8>,typ:&str,component:u32,n:usize,target:u32,bounds:Option<(Vec3,Vec3)>|{
            let view=views.len();let acc=accessors.len();views.push(json!({"buffer":0,"byteOffset":blob.len(),"byteLength":bytes.len(),"target":target}));blob.extend(bytes);
            let mut a=json!({"bufferView":view,"componentType":component,"count":n,"type":typ});
            if let Some((lo,hi))=bounds{a["min"]=json!(lo.to_array());a["max"]=json!(hi.to_array());}accessors.push(a);acc
        };
        let p=add(p,"VEC3",5126,vertices,34962,Some((lo,hi)));let n=add(n,"VEC3",5126,vertices,34962,None);let uv=add(uv,"VEC2",5126,vertices,34962,None);let len=idx.len()/4;let i=add(idx,"SCALAR",5125,len,34963,None);
        let material=if mat_key=="cards"{0}else if meta["wood"][mat_key]["base"].as_str().is_some_and(|s|s.contains("_1_")){2}else{1};
        primitives.push(json!({"attributes":{"POSITION":p,"NORMAL":n,"TEXCOORD_0":uv},"indices":i,"material":material,"mode":4}));
    }
    if count==0||count>20_000||max.y-min.y<0.1{return Err(format!("Invalid optimized model: {count} triangles"))}
    let center=Vec3::new((min.x+max.x)/2.,min.y,(min.z+max.z)/2.);let scale=6./(max.y-min.y);
    let doc=json!({"asset":{"version":"2.0","generator":"UrbanThat starter asset converter"},"scene":0,"scenes":[{"nodes":[0]}],
        "nodes":[{"mesh":0,"scale":[scale,scale,scale],"translation":(-center*scale).to_array()}],"meshes":[{"primitives":primitives}],
        "buffers":[{"uri":"mesh.bin","byteLength":blob.len()}],"bufferViews":views,"accessors":accessors,
        "images":[{"uri":"leaves.png"},{"uri":"wood0.jpg"},{"uri":"wood1.jpg"}],"textures":[{"source":0},{"source":1},{"source":2}],
        "materials":[{"name":"Scanned leaves","doubleSided":true,"alphaMode":"MASK","alphaCutoff":0.4,"pbrMetallicRoughness":{"baseColorTexture":{"index":0},"metallicFactor":0,"roughnessFactor":0.9}},
          {"name":"Scanned wood 0","pbrMetallicRoughness":{"baseColorTexture":{"index":1},"metallicFactor":0,"roughnessFactor":0.95}},
          {"name":"Scanned wood 1","pbrMetallicRoughness":{"baseColorTexture":{"index":2},"metallicFactor":0,"roughnessFactor":0.95}}]});
    Ok((doc,blob,count))
}
#[cfg(test)]mod tests{use super::*;
#[test]fn real_starter_images_decode(){for (name,bytes) in TEXTURES{assert!(image::load_from_memory(bytes).is_ok(),"{name}");}let im=image::load_from_memory(&LEAVES.concat()).unwrap();assert_eq!((im.width(),im.height()),(2048,2048));}
#[test]fn real_optimized_tree_mesh(){let (doc,blob,count)=tree_data().unwrap();assert!(count>100&&count<20_000);assert_eq!(doc["meshes"][0]["primitives"].as_array().unwrap().len(),3);assert_eq!(doc["buffers"][0]["byteLength"],blob.len());}
}
