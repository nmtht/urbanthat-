use super::*;
use bevy::{image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor}, render::render_resource::TextureFormat};
use std::collections::HashMap;

pub const STYLES: [&str; 5] = ["European masonry", "Brick urban block", "Modernist", "Glass contemporary", "Industrial / concrete"];
pub const VARIANTS: [&str; 3] = ["Window bays", "Tall glazing", "Service / solid"];
pub const COUNT: usize = STYLES.len() * VARIANTS.len();

pub fn name(id: u8) -> String {
    format!("{} · {}", STYLES[id as usize / 3], VARIANTS[id as usize % 3])
}

pub fn automatic(style: u8, usage: u8) -> u8 {
    style * 3 + match usage { 5 => 2, 1..=4 => 1, _ => 0 }
}

#[derive(Default)]
pub struct FacadeTextures {
    sets: HashMap<(u8, u8), [Handle<Image>; 3]>,
}

impl FacadeTextures {
    pub fn material(&mut self, images: &mut Assets<Image>, id: u8, glazing: u8, tint: [u8; 3]) -> StandardMaterial {
        let [color, normal, arm] = self.sets.entry((id,glazing)).or_insert_with(|| bake(images,id,glazing)).clone();
        StandardMaterial {
            base_color: Color::srgb(tint[0] as f32 / 255., tint[1] as f32 / 255., tint[2] as f32 / 255.),
            base_color_texture: Some(color),
            normal_map_texture: Some(normal),
            metallic_roughness_texture: Some(arm.clone()),
            occlusion_texture: Some(arm),
            metallic: 1.0,
            perceptual_roughness: 1.0,
            ..default()
        }
    }
}

const SOURCE: [(&[u8], &[u8]); 3] = [
    (include_bytes!("../assets/starter/plaster/diff.jpg"), include_bytes!("../assets/starter/plaster/nor_gl.jpg")),
    (include_bytes!("../assets/starter/brick/diff.jpg"), include_bytes!("../assets/starter/brick/nor_gl.jpg")),
    (include_bytes!("../assets/starter/concrete/diff.jpg"), include_bytes!("../assets/starter/concrete/nor_gl.jpg")),
];

fn bake(images: &mut Assets<Image>, id: u8, glazing: u8) -> [Handle<Image>; 3] {
    const SIZE: u32 = 384;
    let (style, variant) = (id / 3, id % 3);
    let (base, normals) = SOURCE[match style { 1 => 1, 3 | 4 => 2, _ => 0 }];
    let load = |bytes| image::load_from_memory(bytes).expect("bundled facade source JPEG")
        .resize_exact(SIZE,SIZE,image::imageops::FilterType::Triangle).to_rgb8();
    let base = load(base);
    let normals = load(normals);
    let mut color = image::RgbaImage::new(SIZE,SIZE);
    let mut normal = color.clone();
    let mut arm = color.clone();
    let wall_tint = [[1.05,0.96,0.84],[1.04,0.93,0.86],[0.92,0.98,1.02],[0.60,0.71,0.78],[0.84,0.86,0.87]][style as usize];
    let frame = [[92,73,55],[61,54,49],[89,95,96],[43,54,62],[67,74,78]][style as usize];
    let width = match variant {
        1 => (0.50 + f32::from(glazing)*0.064).min(0.94),
        2 => 0.22 + f32::from(glazing)*0.022,
        _ => (0.30 + f32::from(glazing)*0.085).min(0.90),
    };
    let (top,bottom) = match variant { 1 => (0.11,0.87), 2 => (0.53,0.72), _ => (0.23,0.73) };
    for y in 0..SIZE {
        for x in 0..SIZE {
            let u = (x as f32 + 0.5) / SIZE as f32;
            let v = (y as f32 + 0.5) / SIZE as f32;
            let mut rgb = std::array::from_fn(|i| (f32::from(base[(x,y)][i])*wall_tint[i]).clamp(0.,255.) as u8);
            let mut orientation = normals[(x,y)].0;
            let mut mr = [255,208,0];
            let across = (u-0.5).abs();
            let jamb = width*0.5-across;
            if jamb >= 0. && (top..=bottom).contains(&v) {
                let edge = jamb.min(v-top).min(bottom-v);
                let mullion = across < 0.011 && variant != 2;
                let transom = variant==1 && (v-0.31).abs()<0.014;
                orientation = [128,128,255];
                if edge<0.022 || mullion || transom {
                    rgb = frame;
                    mr = [228,125,18];
                    if jamb < 0.012 { orientation = [if u < 0.5 {91} else {165},128,249]; }
                } else {
                    let reflection = ((u*10.+v*6.).sin()*0.13+0.87) * (1.-v*0.68);
                    let shadow = if edge < 0.038 { 0.67 } else { 1.0 };
                    rgb = [96.,134.,158.].map(|v| (v*reflection*shadow) as u8);
                    mr = [230,53,36];
                }
            } else if across < width*0.5+0.035 && (bottom..bottom+0.027).contains(&v) && style!=3 {
                rgb = rgb.map(|c| c.saturating_add(32));
                orientation = [128,172,244];
            } else if v>0.962 {
                rgb = rgb.map(|c| c.saturating_sub(23));
                orientation = [128,102,252];
            }
            color.put_pixel(x,y,image::Rgba([rgb[0],rgb[1],rgb[2],255]));
            normal.put_pixel(x,y,image::Rgba([orientation[0],orientation[1],orientation[2],255]));
            arm.put_pixel(x,y,image::Rgba([mr[0],mr[1],mr[2],255]));
        }
    }
    let mut add = |pixels, srgb| {
        let mut image = Image::from_dynamic(image::DynamicImage::ImageRgba8(pixels),srgb,RenderAssetUsages::default());
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u:ImageAddressMode::Repeat,
            address_mode_v:ImageAddressMode::ClampToEdge,
            ..ImageSamplerDescriptor::linear()
        });
        debug_assert_eq!(image.texture_descriptor.format, if srgb {TextureFormat::Rgba8UnormSrgb} else {TextureFormat::Rgba8Unorm});
        images.add(image)
    };
    [add(color,true),add(normal,false),add(arm,false)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::HashSet, hash::{Hash, Hasher}};

    #[test]
    fn fifteen_distinct_facades_have_color_normal_and_roughness_maps() {
        let mut images = Assets::<Image>::default();
        let mut colors = HashSet::new();
        for id in 0..COUNT as u8 {
            let maps = bake(&mut images, id, 3);
            let mut checksum = std::collections::hash_map::DefaultHasher::new();
            for map in &maps {
                let image = images.get(map).unwrap();
                assert_eq!(image.texture_descriptor.size.width, 384);
                image.data.hash(&mut checksum);
            }
            assert!(colors.insert(checksum.finish()));
        }
        assert_eq!(colors.len(), 15);
    }
}
