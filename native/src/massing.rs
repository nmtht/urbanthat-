//! Nested floor plates in a frame aligned with the longest exterior edge.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Form {
    #[default]
    Block,
    Terrace,
    Podium,
    Twin,
    Court,
    Crown,
    Triple,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Composition {
    pub form: Form,
    #[serde(default)]
    disabled: bool,
    base: u16,
    interval: u16,
    cut: u8,
    turn: u8,
}
impl Default for Composition {
    fn default() -> Self {
        Self {
            form: Form::Block,
            disabled: false,
            base: 1,
            interval: 1,
            cut: 42,
            turn: 0,
        }
    }
}
#[derive(Clone)]
pub(super) struct Tier {
    pub first: usize,
    pub end: usize,
    pub parts: Vec<Polygon<f64>>,
}
impl Tier {
    fn area(&self) -> f64 {
        self.parts.iter().map(Area::unsigned_area).sum()
    }
}
pub(super) fn tiers(b: &BuildingRecord, s: Composition) -> Vec<Tier> {
    let mut result = vec![Tier {
        first: 0,
        end: b.count,
        parts: vec![b.footprint.clone()],
    }];
    if s.form == Form::Block || b.count < 2 {
        return result;
    }
    let Some((lo, hi)) = bounds(&b.footprint) else {
        return result;
    };
    let center = (hi + lo) * 0.5;
    let mut axis = b
        .footprint
        .exterior()
        .0
        .windows(2)
        .map(|w| Vec2::new((w[1].x - w[0].x) as f32, (w[1].y - w[0].y) as f32))
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
        .and_then(Vec2::try_normalize)
        .unwrap_or(Vec2::X);
    if axis.x < 0. || (axis.x == 0. && axis.y < 0.) {
        axis = -axis;
    }
    for _ in 0..s.turn % 4 {
        axis = axis.perp();
    }
    let frame = Mat2::from_cols(axis, axis.perp());
    let local = map_poly(&b.footprint, |p| frame.transpose() * (p - center));
    let Some((a, z)) = bounds(&local) else {
        return result;
    };
    let span = z - a;
    let mid = (a + z) * 0.5;
    let fraction = s.cut.clamp(15, 65) as f32 / 100.;
    let base = (s.base as usize).clamp(1, b.count - 1);
    let stride = (s.interval as usize).max(1);
    let steps = if s.form == Form::Terrace {
        (b.count - base).div_ceil(stride).min(12)
    } else {
        1
    };
    let mut prev = MultiPolygon(vec![local]);
    for step in 1..=steps {
        let d = span * fraction * (step as f32 / steps as f32);
        let pad = Vec2::splat(1.);
        let mask = match s.form {
            Form::Block => unreachable!(),
            Form::Terrace => rect(a - pad, Vec2::new(z.x + 1., z.y - d.y)),
            Form::Podium => rect(a + d * Vec2::new(0.18, 0.2), z - d * Vec2::new(0.82, 0.8)),
            Form::Twin | Form::Court => {
                let gap = d.x * 0.42;
                let start = if s.form == Form::Twin {
                    a.y - 1.
                } else {
                    z.y - d.y
                };
                rect(
                    Vec2::new(mid.x - gap, start),
                    Vec2::new(mid.x + gap, z.y + 1.),
                )
            }
            Form::Triple => {
                let x=a.x+span.x/3.;
                let half=d.x*0.16;
                rect(Vec2::new(x-half,a.y-1.),Vec2::new(x+half,z.y+1.))
            }
            Form::Crown => {
                let r = d.min_element() * 0.65;
                poly(&[
                    a + Vec2::X * r,
                    Vec2::new(z.x - r, a.y),
                    Vec2::new(z.x, a.y + r),
                    z - Vec2::Y * r,
                    z - Vec2::X * r,
                    Vec2::new(a.x + r, z.y),
                    Vec2::new(a.x, z.y - r),
                    a + Vec2::Y * r,
                ])
            }
        };
        let mut mask = MultiPolygon(vec![mask]);
        if s.form==Form::Triple {
            let x=z.x-span.x/3.;
            let half=d.x*0.16;
            mask.0.push(rect(Vec2::new(x-half,a.y-1.),Vec2::new(x+half,z.y+1.)));
        }
        let next = if matches!(s.form, Form::Twin | Form::Court | Form::Triple) {
            prev.difference(&mask)
        } else {
            prev.intersection(&mask)
        };
        // Reject the whole cut if it would create slivers or erase a floor.
        if next.0.is_empty()
            || next.0.len() > 8
            || next.0.iter().any(|p| {
                p.unsigned_area() < 18.
                    || !bounds(p).is_some_and(|(l, h)| (h - l).min_element() >= 3.)
            })
            || (s.form == Form::Triple && next.0.len()!=3)
            || (s.form == Form::Twin && next.0.len() != 2)
            || prev.unsigned_area() - next.unsigned_area() < 0.1
        {
            break;
        }
        let first = base + (step - 1) * stride;
        result.last_mut().unwrap().end = first;
        result.push(Tier {
            first,
            end: b.count,
            parts: next
                .0
                .iter()
                .map(|p| map_poly(p, |q| frame * q + center))
                .collect(),
        });
        prev = next;
    }
    result
}

pub(super) fn areas(tiers: &[Tier], clip: impl Fn(&Polygon<f64>) -> f64) -> Vec<f64> {
    let mut out = Vec::new();
    for tier in tiers {
        let area = tier.parts.iter().map(&clip).sum::<f64>();
        out.resize(tier.end, area);
    }
    out
}

fn compare(ui: &mut egui::Ui, b: &BuildingRecord, s: &mut Composition) -> bool {
    let mut changed = false;
    let full = b.footprint.unsigned_area() * b.count as f64;
    ui.label("Сравнить суммарную площадь этажей");
    for (form, name) in [
        (Form::Block, "Исходный"),
        (Form::Terrace, "Ступенчатые террасы"),
        (Form::Podium, "Стилобат и башня"),
        (Form::Twin, "Парные объёмы"),
        (Form::Triple, "Стилобат и три башни"),
        (Form::Court, "Углублённый двор"),
        (Form::Crown, "Скошенное завершение"),
    ] {
        let stack = tiers(b, Composition { form, ..*s });
        let area: f64 = stack
            .iter()
            .map(|t| t.area() * (t.end - t.first) as f64)
            .sum();
        let available = form == Form::Block || stack.len() > 1;
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(38., 32.), egui::Sense::hover());
            let (min, max) = bounds(&b.footprint).unwrap();
            let scale = 24. / (max - min).max_element().max(0.1);
            for tier in &stack {
                for part in &tier.parts {
                    let points = part
                        .exterior()
                        .0
                        .iter()
                        .map(|q| {
                            let p = (Vec2::new(q.x as f32, q.y as f32) - (min + max) * 0.5) * scale;
                            r.center()
                                + egui::vec2(
                                    p.x - p.y * 0.3,
                                    p.y * 0.48 + 6. - tier.end as f32 * 12. / b.count as f32,
                                )
                        })
                        .collect();
                    ui.painter().add(egui::Shape::line(
                        points,
                        egui::Stroke::new(1_f32, ui.visuals().text_color()),
                    ));
                }
            }
            let label = if available {
                format!("{name}\n{area:.0} m²   {:+.1}%", 100. * (area / full - 1.))
            } else {
                format!("{name} · не помещается")
            };
            if ui
                .add_enabled(available, egui::SelectableLabel::new(s.form == form, label))
                .clicked()
            {
                s.form = form;
                changed = true;
            }
        });
    }
    changed
}
fn parameters(ui: &mut egui::Ui, b: &BuildingRecord, s: &mut Composition) -> bool {
    let mut changed = false;
    changed |= ui
        .add(
            egui::Slider::new(&mut s.base, 1..=(b.count - 1).min(65535) as u16).text("Этажи основания"),
        )
        .changed();
    changed |= ui
        .add(
            egui::Slider::new(&mut s.cut, 15..=65)
                .suffix("%")
                .text("Вырез"),
        )
        .changed();
    if s.form == Form::Terrace {
        changed |= ui
            .add(egui::Slider::new(&mut s.interval, 1..=8).text("Этажей в уступе"))
            .changed();
    }
    if ui.button("Повернуть вырез на 90°").clicked() {
        s.turn = (s.turn + 1) % 4;
        changed = true;
    }
    changed
}
pub(super) const LIMIT: usize = 6;
const CHOICES: [(Form, &str); 6] = [
    (Form::Terrace, "Ступенчатые террасы"),
    (Form::Podium, "Стилобат и башня"),
    (Form::Twin, "Парные объёмы"),
        (Form::Triple, "Стилобат и три башни"),
    (Form::Court, "Углублённый двор"),
    (Form::Crown, "Скошенное завершение"),
];

fn usable(p: &Polygon<f64>) -> bool {
    p.unsigned_area() >= 18. && bounds(p).is_some_and(|(l, h)| (h - l).min_element() >= 3.)
}

// Build a mask on each existing wing at the requested floor. Intersect all
// subsequent storeys with those masks so earlier setbacks cannot be filled in.
fn overlay(b: &BuildingRecord, current: &[Tier], op: Composition) -> Option<Vec<Tier>> {
    if b.count < 2 {
        return None;
    }
    let base = (op.base as usize).clamp(1, b.count - 1);
    let at = current.iter().find(|t| t.first <= base && base < t.end)?;
    let mut breaks = std::collections::BTreeSet::from([0, b.count]);
    breaks.extend(current.iter().map(|t| t.first));
    let mut wings = Vec::new();
    for p in &at.parts {
        let wing = BuildingRecord {
            footprint: p.clone(),
            ..b.clone()
        };
        let levels = tiers(&wing, op);
        if levels.len() < 2 {
            return None;
        }
        breaks.extend(levels.iter().map(|t| t.first));
        wings.push(levels);
    }
    let mut result: Vec<Tier> = Vec::new();
    let cuts = breaks.into_iter().collect::<Vec<_>>();
    for pair in cuts.windows(2) {
        let first = pair[0];
        let end = pair[1];
        let old = current.iter().find(|t| t.first <= first && first < t.end)?;
        let mut parts = old.parts.clone();
        if first >= base {
            let mut mask = Vec::new();
            for wing in &wings {
                let band = wing.iter().find(|t| t.first <= first && first < t.end)?;
                mask.extend_from_slice(&band.parts);
            }
            if mask.len() > 8 {
                return None;
            }
            parts = MultiPolygon(parts).intersection(&MultiPolygon(mask)).0;
            if parts.is_empty() || parts.len() > 8 || !parts.iter().all(usable) {
                return None;
            }
        }
        let tier = Tier { first, end, parts };
        if let Some(last) = result.last_mut() {
            if (last.area() - tier.area()).abs() < 0.001 {
                last.end = end;
                continue;
            }
        }
        result.push(tier);
    }
    Some(result)
}

fn evaluate(b: &BuildingRecord, spec: &BuildingSpec) -> (Vec<Tier>, Vec<Option<f64>>) {
    let mut stack = tiers(b, Composition::default());
    let mut changes = Vec::new();
    let mut area = b.footprint.unsigned_area() * b.count as f64;
    for op in std::iter::once(&spec.composition)
        .chain(&spec.operations)
        .take(LIMIT)
    {
        let mut delta = None;
        if !op.disabled && op.form != Form::Block {
            let candidate = if stack.len() == 1 {
                Some(tiers(b, *op))
            } else {
                overlay(b, &stack, *op)
            };
            if let Some(next) = candidate {
                let new_area = next
                    .iter()
                    .map(|t| t.area() * (t.end - t.first) as f64)
                    .sum::<f64>();
                if area - new_area > 0.01 {
                    delta = Some(new_area - area);
                    area = new_area;
                    stack = next;
                }
            }
        }
        changes.push(delta);
    }
    (stack, changes)
}
pub(super) fn generate(b: &BuildingRecord, spec: &BuildingSpec) -> Vec<Tier> {
    evaluate(b, spec).0
}

pub(super) fn example(spec: &mut BuildingSpec, i: usize) {
    use Form::*;
    let op = |form, base, cut| Composition {
        form,
        base,
        cut,
        ..default()
    };
    let mut ops = match i {
        0 => vec![op(Terrace, 1, 39), op(Crown, 3, 44)],
        1 => vec![op(Podium, 1, 18), op(Twin, 2, 27), op(Terrace, 3, 38)],
        _ => vec![op(Court, 1, 46), op(Crown, 2, 25)],
    };
    spec.composition = ops.remove(0);
    spec.operations = ops;
}

pub(super) fn controls(ui: &mut egui::Ui, b: &BuildingRecord, spec: &mut BuildingSpec) -> bool {
    let mut changed = false;
    ui.collapsing("Сравнение объёмов", |ui| {
        if b.count < 2 {
            ui.label("Нужно минимум два этажа");
            return;
        }
        if spec.operations.is_empty() {
            changed |= compare(ui, b, &mut spec.composition);
        }
        let mut ops: Vec<_> = std::iter::once(spec.composition)
            .chain(spec.operations.iter().copied())
            .collect();
        let (preview, status) = evaluate(b, spec);
        let mut swap = None;
        let mut remove = None;
        let len = ops.len();
        for (i, s) in ops.iter_mut().enumerate() {
            if len == 1 && s.form == Form::Block {
                continue;
            }
            ui.push_id(i, |ui| {
                ui.separator();
                ui.horizontal(|ui| {
                    let mut enabled = !s.disabled;
                    if ui.checkbox(&mut enabled, format!("{}", i + 1)).changed() {
                        s.disabled = !enabled;
                        changed = true;
                    }
                    if ui.add_enabled(i > 0, egui::Button::new("Вверх")).clicked() {
                        swap = Some((i, i - 1));
                    }
                    if ui
                        .add_enabled(i + 1 < len, egui::Button::new("Вниз"))
                        .clicked()
                    {
                        swap = Some((i, i + 1));
                    }
                    if ui.button("Удалить").clicked() {
                        remove = Some(i);
                    }
                });
                let name = CHOICES
                    .iter()
                    .find(|c| c.0 == s.form)
                    .map_or("Исходный", |c| c.1);
                egui::ComboBox::from_id_salt("form")
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        for (form, label) in CHOICES {
                            changed |= ui.selectable_value(&mut s.form, form, label).changed();
                        }
                    });
                changed |= parameters(ui, b, s);
                ui.label(format!(
                    "{}° · {}",
                    90 * (s.turn % 4) as u16,
                    if s.disabled {
                        "Выкл.".into()
                    } else if let Some(d) = status[i] {
                        format!("{d:.0} м²")
                    } else {
                        "Не помещается · пропуск".into()
                    }
                ));
            });
        }
        if let Some((i, j)) = swap {
            ops.swap(i, j);
            changed = true;
        }
        if let Some(i) = remove {
            ops.remove(i);
            changed = true;
        }
        if ops.len() < LIMIT {
            ui.menu_button("+ Добавить операцию", |ui| {
                for (form, name) in CHOICES {
                    if ui.button(name).clicked() {
                        if ops.len() == 1 && ops[0].form == Form::Block {
                            ops.clear();
                        }
                        let base = ops
                            .last()
                            .map_or(1, |s| s.base.saturating_add(1))
                            .min((b.count - 1).min(65535) as u16);
                        ops.push(Composition {
                            form,
                            base,
                            cut: 30,
                            ..default()
                        });
                        changed = true;
                        ui.close_menu();
                    }
                }
            });
        }
        if ops.len() > 1 && ui.button("Вернуть исходное").clicked() {
            ops.clear();
            changed = true;
        }
        if changed {
            spec.composition = ops.first().copied().unwrap_or_default();
            spec.operations = ops.into_iter().skip(1).collect();
        }
        let stack = if changed { generate(b, spec) } else { preview };
        let gfa: f64 = stack
            .iter()
            .map(|t| t.area() * (t.end - t.first) as f64)
            .sum();
        ui.label(format!(
            "Ярусов {} · {:.0} м² этажей\nОткрытых террас {:.0} м²",
            stack.len(),
            gfa,
            b.footprint.unsigned_area() - stack.last().unwrap().area()
        ));
    });
    changed
}

// Clip inset perimeter lines to the exposed roof only. Shared walls must stay clear.
pub(super) fn rails(lower: &Tier, upper: &Tier, height: f32, out: &mut BoxBatch) {
    let exposed = MultiPolygon(lower.parts.clone()).difference(&MultiPolygon(upper.parts.clone()));
    let mut lines = vec![];
    for p in &lower.parts {
        for ring in std::iter::once(p.exterior()).chain(p.interiors()) {
            for edge in ring.0.windows(2) {
                let a = Vec2::new(edge[0].x as f32, edge[0].y as f32);
                let b = Vec2::new(edge[1].x as f32, edge[1].y as f32);
                let Some(dir) = (b - a).try_normalize() else {
                    continue;
                };
                for offset in [-0.12, 0.12] {
                    let n = dir.perp() * offset;
                    lines.push(LineString::from(vec![
                        ((a + n).x as f64, (a + n).y as f64),
                        ((b + n).x as f64, (b + n).y as f64),
                    ]));
                }
            }
        }
    }
    for line in exposed.clip(&geo::MultiLineString(lines), false).0 {
        for edge in line.0.windows(2) {
            let point = |i: usize| Vec3::new(edge[i].x as f32, height, edge[i].y as f32);
            let a = point(0);
            let b = point(1);
            if a.distance(b) < 0.3 {
                continue;
            }
            let n = (b - a).normalize().cross(Vec3::Y);
            for (low, high) in [(0., 0.17), (0.99, 1.05)] {
                let face = [
                    a + Vec3::Y * low,
                    b + Vec3::Y * low,
                    b + Vec3::Y * high,
                    a + Vec3::Y * high,
                ];
                for normal in [n, -n] {
                    add_quad(out, face, normal);
                }
                let top = Vec3::Y * high;
                add_quad(
                    out,
                    [
                        a + top - n * 0.04,
                        b + top - n * 0.04,
                        b + top + n * 0.04,
                        a + top + n * 0.04,
                    ],
                    Vec3::Y,
                );
            }
            let posts = (a.distance(b) / 1.35).ceil().min(128.) as usize;
            for i in 0..=posts {
                out.add(
                    a.lerp(b, i as f32 / posts as f32) + Vec3::Y * 0.5,
                    Vec3::new(0.046, 1., 0.046),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> BuildingRecord {
        BuildingRecord {source:None,
            key: 1,
            owner: None,
            footprint: rect(Vec2::ZERO, Vec2::new(30., 20.)),
            floor: 3.,
            count: 6,
            height: 18.,
            kind: 0,
            imported: false,
        }
    }
    #[test]
    fn nested_and_complete() {
        let b = sample();
        for form in [
            Form::Terrace,
            Form::Podium,
            Form::Twin,
            Form::Triple,
            Form::Court,
            Form::Crown,
        ] {
            for turn in 0..4 {
                let stack = tiers(
                    &b,
                    Composition {
                        form,
                        turn,
                        ..default()
                    },
                );
                assert!(stack.len() > 1);
                let plates = areas(&stack, Area::unsigned_area);
                assert_eq!(plates.len(), 6);
                assert_eq!(plates[0], 600.);
                assert!(plates.windows(2).all(|a| a[0] >= a[1]));
                for pair in stack.windows(2) {
                    assert_eq!(pair[0].end, pair[1].first);
                    let extra = MultiPolygon(pair[1].parts.clone())
                        .difference(&MultiPolygon(pair[0].parts.clone()));
                    assert!(extra.unsigned_area() < 0.001);
                }
            }
        }
    }
    #[test]
    fn twin_gap_and_rails() {
        let b = sample();
        let stack = tiers(
            &b,
            Composition {
                form: Form::Twin,
                base: 2,
                cut: 50,
                ..default()
            },
        );
        assert_eq!(stack[1].parts.len(), 2);
        let area: f64 = areas(&stack, Area::unsigned_area).iter().sum();
        assert!((area - (1200. + 4. * 348.)).abs() < 0.01);
        let mut mesh = BoxBatch::default();
        rails(&stack[0], &stack[1], 6., &mut mesh);
        assert!(!mesh.positions.is_empty());
        assert!(mesh.positions.iter().all(|p| p[0] > 8. && p[0] < 22.));
    }
    #[test]
    fn narrow_site_and_legacy_settings() {
        let mut b = sample();
        b.footprint = rect(Vec2::ZERO, Vec2::new(5., 4.));
        assert_eq!(
            tiers(
                &b,
                Composition {
                    form: Form::Twin,
                    ..default()
                }
            )
            .len(),
            1
        );
        let mut data = serde_json::to_value(BuildingSpec::new(6, 0)).unwrap();
        data.as_object_mut().unwrap().remove("composition");
        let restored: BuildingSpec = serde_json::from_value(data).unwrap();
        assert_eq!(restored.composition.form, Form::Block);
    }

    #[test]
    fn combined_steps_preserve_support_and_roundtrip() {
        let b = sample();
        for i in 0..3 {
            let mut spec = BuildingSpec::new(b.count, 0);
            example(&mut spec, i);
            let (stack, status) = evaluate(&b, &spec);
            assert!(status.iter().all(Option::is_some), "{i} {status:?}");
            let areas_before = areas(&stack, Area::unsigned_area);
            assert_eq!(areas_before.len(), b.count);
            assert!(
                (areas_before.iter().sum::<f64>() - 3600. - status.iter().flatten().sum::<f64>())
                    .abs()
                    < 0.01
            );
            for pair in stack.windows(2) {
                let protrusion = MultiPolygon(pair[1].parts.clone())
                    .difference(&MultiPolygon(pair[0].parts.clone()));
                assert!(protrusion.unsigned_area() < 0.001);
            }
            let saved = serde_json::to_string(&spec).unwrap();
            let reloaded: BuildingSpec = serde_json::from_str(&saved).unwrap();
            assert_eq!(
                areas_before,
                areas(&generate(&b, &reloaded), Area::unsigned_area)
            );
        }
    }
    #[test]
    fn order_and_bypass_are_non_destructive() {
        let b = sample();
        let mut spec = BuildingSpec::new(6, 0);
        spec.composition = Composition {
            form: Form::Twin,
            cut: 25,
            ..default()
        };
        spec.operations.push(Composition {
            form: Form::Podium,
            cut: 25,
            ..default()
        });
        let first = generate(&b, &spec);
        std::mem::swap(&mut spec.composition, &mut spec.operations[0]);
        let second = generate(&b, &spec);
        assert_ne!(first[1].parts, second[1].parts);
        spec.composition.disabled = true;
        assert_eq!(
            generate(&b, &spec)[1].parts,
            tiers(&b, spec.operations[0])[1].parts
        );
    }
    #[test]
    fn rejected_step_does_not_discard_previous_or_next() {
        let mut b = sample();
        b.footprint = rect(Vec2::ZERO, Vec2::new(10., 10.));
        let mut spec = BuildingSpec::new(6, 0);
        spec.composition = Composition {
            form: Form::Podium,
            cut: 20,
            ..default()
        };
        spec.operations = vec![
            Composition {
                form: Form::Twin,
                cut: 65,
                ..default()
            },
            Composition {
                form: Form::Crown,
                base: 4,
                ..default()
            },
        ];
        let (stack, status) = evaluate(&b, &spec);
        assert!(matches!(status.as_slice(), [Some(_), None, Some(_)]));
        assert_eq!(stack.len(), 3);
    }
}

impl Composition {
    pub(super) fn zone(form:Form,base:u16,interval:u16)->Self{
        Self{form,base:base.max(1),interval:interval.max(1),..Self::default()}
    }
}
