//! Derived maps use the same height samples as the Site mesh.
use super::*;
use egui::Color32 as Ink;
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Off,
    Height,
    Slope,
    Aspect,
    Shade,
}

#[derive(Default)]
pub struct Relief {
    key: Option<(u64, Option<[f64; 2]>, Mode)>,
    image: Option<(egui::TextureHandle, Vec2, Vec2)>,
}
impl TerrainProject {
    pub fn package_dem(&mut self, path: &str) -> Result<(), String> {
        let mut grid = read_geotiff(path, None)?;
        let datum = *self.reference.get_or_insert(grid.datum);
        for h in grid.samples.iter_mut().flatten() {
            *h += grid.datum - datum;
        }
        grid.datum = datum;
        self.grid = Some(grid);
        Ok(())
    }
    pub fn elevation_range(&self) -> Option<(f32, f32)> {
        let g = self.grid.as_ref()?;
        Some(
            g.samples
                .iter()
                .flatten()
                .map(|z| z + g.datum)
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(a, b), z| {
                    (a.min(z), b.max(z))
                }),
        )
    }
}
fn gradient(g: &HeightGrid, x: usize, y: usize, origin: Option<[f64; 2]>) -> Option<Vec2> {
    let [w, h] = g.size;
    let (l, r, t, b) = (
        x.saturating_sub(1),
        (x + 1).min(w - 1),
        y.saturating_sub(1),
        (y + 1).min(h - 1),
    );
    let d = g.world(r, b, origin) - g.world(l, t, origin);
    if d.min_element() <= 0. {
        return None;
    }
    Some(Vec2::new(
        (g.samples[y * w + r]? - g.samples[y * w + l]?) / d.x,
        (g.samples[b * w + x]? - g.samples[t * w + x]?) / d.y,
    ))
}
fn compass(v: Vec2) -> f32 {
    (-v.x).atan2(v.y).to_degrees().rem_euclid(360.)
}
fn ramp(colors: &[[u8; 3]], value: f32) -> Ink {
    let t = value.clamp(0., 1.) * (colors.len() - 1) as f32;
    let i = (t as usize).min(colors.len() - 2);
    let [r, g, b] = std::array::from_fn(|j| {
        (colors[i][j] as f32 * (1. - (t - i as f32)) + colors[i + 1][j] as f32 * (t - i as f32))
            as u8
    });
    Ink::from_rgb(r, g, b)
}
fn color(mode: Mode, level: f32, d: Vec2) -> Ink {
    match mode {
        Mode::Height => ramp(
            &[
                [150, 190, 183],
                [193, 214, 174],
                [239, 229, 182],
                [208, 162, 117],
                [147, 100, 89],
            ],
            level,
        ),
        Mode::Slope => ramp(
            &[
                [221, 237, 221],
                [152, 192, 159],
                [254, 213, 122],
                [231, 119, 85],
                [149, 58, 87],
            ],
            d.length().atan().to_degrees() / 30.,
        ),
        Mode::Aspect if d.length() > 0.0001 => ramp(
            &[
                [87, 129, 207],
                [246, 199, 112],
                [221, 100, 92],
                [110, 179, 161],
                [87, 129, 207],
            ],
            compass(d) / 360.,
        ),
        Mode::Shade => {
            let normal = Vec3::new(-d.x, 1., -d.y).normalize();
            let light = Vec3::new(-1., 1.4, -1.).normalize();
            Ink::from_gray((55. + 200. * light.dot(normal).max(0.)) as u8)
        }
        _ => Ink::from_gray(225),
    }
}
impl Relief {
    pub fn draw(
        &mut self,
        p: &egui::Painter,
        state: &ImportState,
        mode: Mode,
        opacity: u8,
        project: impl Fn(Vec2) -> egui::Pos2,
    ) {
        let key = (state.terrain_revision, state.origin, mode);
        if self.key != Some(key) {
            self.image = None;
            self.key = Some(key);
            if mode == Mode::Off {
                return;
            }
            let Some(g) = state.terrain.grid.as_ref() else {
                return;
            };
            let (lo, hi) = state.terrain.elevation_range().unwrap();
            let [w, h] = g.size;
            let mut image = egui::ColorImage::new(g.size, Ink::TRANSPARENT);
            for y in 0..h {
                for x in 0..w {
                    let Some(z) = g.samples[y * w + x] else {
                        continue;
                    };
                    let d = if mode == Mode::Height {
                        Vec2::ZERO
                    } else if let Some(v) = gradient(g, x, y, state.origin) {
                        v
                    } else {
                        continue;
                    };
                    image[(x, y)] = color(mode, (z + g.datum - lo) / (hi - lo).max(0.01), d);
                }
            }
            self.image = Some((
                p.ctx()
                    .load_texture("relief", image, egui::TextureOptions::LINEAR),
                g.world(0, 0, state.origin),
                g.world(w - 1, h - 1, state.origin),
            ));
        }
        if let Some((image, a, b)) = &self.image {
            let half = egui::vec2(0.5 / image.size()[0] as f32, 0.5 / image.size()[1] as f32);
            p.image(
                image.id(),
                egui::Rect::from_two_pos(project(*a), project(*b)),
                egui::Rect::from_min_max(half.to_pos2(), egui::pos2(1., 1.) - half),
                Ink::from_white_alpha(opacity),
            );
        }
    }
}
#[test]
fn downhill_compass() {
    for (v, a) in [
        (Vec2::Y, 0.),
        (-Vec2::X, 90.),
        (-Vec2::Y, 180.),
        (Vec2::X, 270.),
    ] {
        assert!((compass(v) - a).abs() < 0.01)
    }
}
