use super::*;

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Mode {
    #[default]
    Off,
    Raise,
    Lower,
    Smooth,
    Level,
}

#[derive(Clone, Copy)]
pub(super) struct Brush {
    pub mode: Mode,
    pub radius: f32,
    amount: f32,
    target: f32,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            mode: Mode::Off,
            radius: 36.,
            amount: 2.,
            target: 0.,
        }
    }
}

impl Brush {
    pub fn ui(&mut self, ui: &mut egui::Ui, datum: f32) {
        ui.heading("Shape terrain");
        ui.horizontal_wrapped(|ui| {
            for (mode, label) in [
                (Mode::Off, "Off"),
                (Mode::Raise, "Raise"),
                (Mode::Lower, "Lower"),
                (Mode::Smooth, "Smooth"),
                (Mode::Level, "Level"),
            ] {
                ui.selectable_value(&mut self.mode, mode, label);
            }
        });
        if self.mode == Mode::Off {
            return;
        }
        ui.add(
            egui::Slider::new(&mut self.radius, 1.0..=1000.)
                .logarithmic(true)
                .suffix(" m")
                .text("Radius"),
        );
        match self.mode {
            Mode::Raise | Mode::Lower => {
                ui.add(
                    egui::Slider::new(&mut self.amount, 0.1..=25.)
                        .suffix(" m")
                        .text("Step"),
                );
            }
            Mode::Level => {
                ui.horizontal(|ui| {
                    ui.label("Target elevation");
                    let mut absolute = self.target + datum;
                    if ui
                        .add(egui::DragValue::new(&mut absolute).speed(0.1).suffix(" m"))
                        .changed()
                    {
                        self.target = absolute - datum;
                    }
                });
            }
            _ => {}
        }
        ui.small("Click to apply once  ·  Esc to stop  ·  Undo to revert");
    }

    pub fn apply(self, grid: &mut HeightGrid, origin: Option<[f64; 2]>, center: Vec2) -> usize {
        let [w, h] = grid.size;
        let old = &grid.samples;
        let mut next = old.clone();
        let mut changed = 0;
        for (index, out) in next.iter_mut().enumerate() {
            let Some(z) = *out else { continue };
            let (x, y) = (index % w, index / w);
            let d = grid.world(x, y, origin).distance(center) / self.radius;
            if d >= 1. {
                continue;
            }
            let target = match self.mode {
                Mode::Off => return 0,
                Mode::Raise => z + self.amount,
                Mode::Lower => z - self.amount,
                Mode::Level => self.target,
                Mode::Smooth => {
                    let mut sum = 0.;
                    let mut n = 0.;
                    for row in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                        for col in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                            if let Some(value) = old[row * w + col] {
                                sum += value;
                                n += 1.;
                            }
                        }
                    }
                    sum / n
                }
            };
            let weight = 1. - d * d * (3. - 2. * d);
            let value = z + (target - z) * weight;
            if value.is_finite() && value != z {
                *out = Some(value);
                changed += 1;
            }
        }
        grid.samples = next;
        changed
    }
}

#[test]
fn edits_are_local_and_preserve_missing_data() {
    let mut grid = HeightGrid::demo();
    grid.samples.fill(Some(0.));
    let i = 64 * 130;
    grid.samples[i + 1] = None;
    let mut brush = Brush {
        mode: Mode::Raise,
        radius: 12.,
        ..Default::default()
    };
    brush.apply(&mut grid, None, Vec2::ZERO);
    assert_eq!(grid.samples[i], Some(2.));
    assert_eq!(grid.samples[i + 2], Some(0.));
    assert_eq!(grid.samples[i + 1], None);
    brush.mode = Mode::Smooth;
    brush.apply(&mut grid, None, Vec2::ZERO);
    assert!(grid.samples[i].unwrap() < 2.);
    brush.mode = Mode::Level;
    brush.apply(&mut grid, None, Vec2::ZERO);
    assert_eq!(grid.samples[i], Some(0.));
    brush.mode = Mode::Lower;
    brush.apply(&mut grid, None, Vec2::ZERO);
    assert_eq!(grid.samples[i], Some(-2.));
}

// Blend the design into a shoulder the width of half the right-of-way.
// At bends the closest segment wins, so overlapping shoulders apply only once.
pub(super) fn corridor(
    grid: &mut HeightGrid,
    origin: Option<[f64; 2]>,
    street: &Street,
    grade: &[GradePoint],
) -> usize {
    let half = (street.profile.total() * 0.5).max(1.);
    let mut length = 0.;
    let mut segments = Vec::new();
    for pair in street.points.windows(2) {
        let delta = pair[1] - pair[0];
        let len = delta.length();
        if len < 0.001 {
            continue;
        }
        segments.push((pair[0], delta / len, len, length));
        length += len;
    }
    let mut changed = 0;
    for i in 0..grid.samples.len() {
        let Some(old) = grid.samples[i] else { continue };
        let p = grid.world(i % grid.size[0], i / grid.size[0], origin);
        let mut nearest = half * 2.;
        let mut along = 0.;
        for &(start, dir, len, offset) in &segments {
            let t = (p - start).dot(dir).clamp(0., len);
            let d = p.distance(start + dir * t);
            if d < nearest {
                nearest = d;
                along = offset + t;
            }
        }
        if nearest >= half * 2. {
            continue;
        }
        let weight = (2. - nearest / half).min(1.);
        let z = old + (design(grade, along / length) - old) * weight;
        if z.is_finite() && z != old {
            grid.samples[i] = Some(z);
            changed += 1;
        }
    }
    changed
}

#[test]
fn corridor_follows_station_and_preserves_surroundings() {
    let mut grid = HeightGrid::demo();
    grid.samples.fill(Some(0.));
    let street = Street {
        id: 1,
        name: String::new(),
        profile: Profile::default(),
        points: vec![Vec2::new(-100., 0.), Vec2::new(100., 0.)],
        layer: 0,
    };
    corridor(
        &mut grid,
        None,
        &street,
        &[
            GradePoint {
                fraction: 0.,
                height: 2.,
            },
            GradePoint {
                fraction: 1.,
                height: 8.,
            },
        ],
    );
    assert_eq!(grid.sample(Vec2::ZERO, None), Some(5.));
    assert_eq!(grid.sample(Vec2::new(0., 320.), None), Some(0.));
}
