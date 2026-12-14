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
pub const COUNT: usize = STYLES.len() * VARIANTS.len();

pub fn name(id: u8) -> String {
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
            perceptual_roughness: 1.,
            reflectance: 0.1,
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
    ][id as usize / 3];
    let (top, bottom, half) = opening(id, glazing);
    let pixels = image::RgbaImage::from_fn(64, 64, |x, y| {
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
    for id in 0..COUNT as u8 {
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
