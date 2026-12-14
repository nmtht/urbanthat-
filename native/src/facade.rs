use super::*;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use std::collections::HashMap;

pub const STYLES: [&str; 5] = [
    "European masonry",
    "Brick urban block",
    "Modernist",
    "Glass contemporary",
    "Industrial / concrete",
];
pub const VARIANTS: [&str; 3] = ["Window bays", "Tall glazing", "Service / solid"];
pub const SYSTEMS: [(&str, [u8; 3], f32); 10] = [
    ("Curtain wall · full glass", [121, 162, 183], 1.55),
    ("Opal · matte polycarbonate", [213, 228, 224], 1.05),
    ("Timber · slatted frame", [182, 145, 111], 2.65),
    ("Limestone · folded piers", [211, 193, 160], 3.2),
    ("Metal · vertical fins", [77, 86, 96], 1.85),
    ("Loggia · ribbon slabs", [238, 231, 219], 4.6),
    ("Palazzo · Renaissance", [210, 174, 132], 3.65),
    ("Paris · Haussmann", [232, 215, 186], 2.95),
    ("Mill · industrial brick", [158, 84, 63], 3.85),
    ("Art Deco · fluted piers", [214, 205, 182], 3.05),
];
pub const COUNT: usize = 15 + SYSTEMS.len();
pub fn swatch(id: u8) -> [u8; 3] {
    if id < 15 {
        [255; 3]
    } else {
        SYSTEMS[id as usize - 15].1
    }
}

pub fn name(id: u8) -> String {
    if id >= 15 {
        return SYSTEMS[id as usize - 15].0.into();
    }
    format!(
        "{} · {}",
        STYLES[id as usize / 3],
        VARIANTS[id as usize % 3]
    )
}

pub fn automatic(style: u8, usage: u8) -> u8 {
    style * 3
        + match usage {
            5 => 2,
            1..=4 => 1,
            _ => 0,
        }
}

#[derive(Default)]
pub struct FacadeTextures {
    sets: HashMap<(u8, u8), Handle<Image>>,
}

impl FacadeTextures {
    pub fn material(
        &mut self,
        images: &mut Assets<Image>,
        id: u8,
        glazing: u8,
        tint: [u8; 3],
    ) -> StandardMaterial {
        let color = self
            .sets
            .entry((id, glazing))
            .or_insert_with(|| bake(images, id, glazing))
            .clone();
        StandardMaterial {
            base_color: Color::srgb_u8(tint[0], tint[1], tint[2]),
            base_color_texture: Some(color),
            perceptual_roughness: match id {
                15 => 0.17,
                16 => 0.89,
                18 => 0.38,
                _ => 1.,
            },
            reflectance: if id == 15 { 0.65 } else { 0.15 },
            ..default()
        }
    }
}

pub fn opening(id: u8, glazing: u8) -> (u32, u32, i32) {
    match id % 3 {
        1 => (7, 57, 18 + glazing.min(7) as i32),
        2 => (31, 44, 7 + glazing.min(7) as i32),
        _ => (15, 48, 10 + glazing.min(7) as i32 * 2),
    }
}

// One small repeatable elevation per bay type. No per-pixel lighting maps.
fn bake(images: &mut Assets<Image>, id: u8, glazing: u8) -> Handle<Image> {
    let paper = [
        [243, 237, 221],
        [226, 165, 136],
        [234, 236, 230],
        [169, 206, 209],
        [209, 206, 199],
    ][id.min(14) as usize / 3];
    let (top, bottom, half) = opening(id, glazing);
    let pixels = image::RgbaImage::from_fn(64, 64, |x, y| {
        // Shared neutral carriers for glass, opal, mineral and metal geometry.
        if id >= 15 {
            let v = match id {
                15 => match y {
                    0..=2 => 157,
                    3..=9 => 191,
                    _ => 255 - ((y - 10) * 5 / 4) as u8,
                },
                16 => {
                    if x < 2 {
                        196
                    } else if x % 4 == 0 {
                        231
                    } else {
                        250
                    }
                }
                18 => 238,
                _ => 255,
            };
            return image::Rgba([v, v, v, 255]);
        }
        let dx = (x as i32 - 32).abs();
        let [r, g, b] = if y >= top && y < bottom && dx < half {
            if y < top + 2 || dx == half - 1 {
                [59, 72, 87]
            } else if id % 3 == 1 && dx <= 1 {
                paper
            } else if id / 3 == 3 {
                [86, 138, 158]
            } else {
                [105, 132, 147]
            }
        } else if y == 63 {
            paper.map(|v: u8| v.saturating_sub(30))
        } else {
            paper
        };
        image::Rgba([r, g, b, 255])
    });
    let mut image = Image::from_dynamic(
        image::DynamicImage::ImageRgba8(pixels),
        true,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        ..ImageSamplerDescriptor::linear()
    });
    images.add(image)
}

#[test]
fn fifteen_distinct_elevations_share_small_tiles() {
    let mut images = Assets::default();
    let mut cache = FacadeTextures::default();
    let mut patterns = std::collections::HashSet::new();
    for id in 0..15 {
        for tint in [[255; 3], [128; 3]] {
            let mat = cache.material(&mut images, id, 3, tint);
            let image = images.get(&mat.base_color_texture.unwrap()).unwrap();
            assert_eq!(image.data.len(), 64 * 64 * 4);
            patterns.insert(image.data.clone());
        }
    }
    assert_eq!(patterns.len(), 15);
    assert_eq!(images.len(), 15);
}
