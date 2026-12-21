//! Scale-dependent footprint coverage. Never used for quantities or selection.
use super::*;

#[derive(Clone, Copy, Default)]
struct Cell {
    area: f64,
    accent: f64,
}
#[derive(Default)]
pub(super) struct Fabric {
    // All resolutions share the local project origin, so panning cannot move bins.
    levels: [Vec<(Vec2, Cell)>; 3],
}
const STEPS: [f32; 3] = [200., 800., 3200.];

fn level(mpp: f32) -> usize {
    if mpp >= 100. {
        2
    } else if mpp >= 25. {
        1
    } else {
        0
    }
}
impl Fabric {
    pub(super) fn build<'a>(
        items: impl Iterator<Item = &'a Object>,
        filter: &str,
        highlight: &str,
        sources: &BTreeMap<u64, Vec<u64>>,
    ) -> Self {
        let mut bins = HashMap::<(i32, i32), Cell>::new();
        for f in items {
            if f.area <= 0.
                || (!sources.is_empty() && sources.contains_key(&f.key))
                || (!filter.is_empty() && !f.index.contains(filter))
            {
                continue;
            }
            let q = ((f.min + f.max) * (0.5 / STEPS[0])).floor().as_ivec2();
            let cell = bins.entry((q.x, q.y)).or_default();
            cell.area += f.area;
            if !highlight.is_empty() && f.index.contains(highlight) {
                cell.accent += f.area
            }
        }
        let mut result = Self::default();
        for (i, step) in STEPS.iter().enumerate() {
            let mut next = HashMap::<(i32, i32), Cell>::new();
            for ((x, y), cell) in bins {
                result.levels[i].push((Vec2::new(x as f32, y as f32) * *step, cell));
                if i + 1 < STEPS.len() {
                    let parent = next.entry((x.div_euclid(4), y.div_euclid(4))).or_default();
                    parent.area += cell.area;
                    parent.accent += cell.accent;
                }
            }
            bins = next;
        }
        result
    }
}

#[derive(Default)]
pub(super) struct FabricState {
    pub(super) original: HashMap<usize, Fabric>,
    custom: HashMap<usize, Fabric>,
    rules: (String, String),
    transferred: Vec<u64>,
    pub(super) mesh: Option<egui::Mesh>,
    view: Option<(Rect, Pos2, f32, Vec<(usize, Ink, u8)>)>,
}

impl Map {
    // Run once before individual layers so lines, symbols and selection stay above the tint.
    pub(in crate::territory) fn fabric(
        &mut self,
        p: &egui::Painter,
        link: &Link,
        px: f32,
        project: &impl Fn(Vec2) -> Pos2,
    ) {
        let opt = &link.map;
        let mpp = 1. / px;
        if !opt.auto || mpp < 5. {
            return;
        }
        let state = &mut self.fabric;
        let rules = (
            opt.filter.trim().to_lowercase(),
            opt.highlight.trim().to_lowercase(),
        );
        let transferred: Vec<_> = link
            .sources
            .iter()
            .filter(|(_, ids)| ids.is_empty())
            .map(|(key, _)| *key)
            .collect();
        if rules != state.rules || state.transferred != transferred {
            state.rules = rules;
            state.transferred = transferred;
            state.custom.clear();
            state.view = None;
        }
        let layers: Vec<_> = link
            .styles
            .iter()
            .filter(|s| s.visible && s.opacity > 0 && state.original.contains_key(&s.id))
            .map(|s| {
                (
                    s.id,
                    opt.paint(s, 3),
                    opt.pens.get(&s.id).map_or(165, |p| p.fill),
                )
            })
            .collect();
        let clip = p.clip_rect();
        let origin = project(Vec2::ZERO);
        let key = (clip, origin, px, layers);
        if state.view.as_ref() != Some(&key) {
            let mut mesh = egui::Mesh::default();
            let lvl = level(mpp);
            let step = STEPS[lvl];
            let size = step * px;
            let gap = if lvl == 0 {
                (size * 0.055).min(1.2)
            } else {
                0.
            };
            let screen = clip.expand(size);
            for &(id, color, fill) in &key.3 {
                if fill == 0 {
                    continue;
                }
                let grid = if state.rules.0.is_empty()
                    && state.rules.1.is_empty()
                    && state.transferred.is_empty()
                {
                    &state.original[&id]
                } else {
                    state.custom.entry(id).or_insert_with(|| {
                        Fabric::build(
                            self.by_layer[&id].iter().map(|&i| self.objects[i].as_ref()),
                            &state.rules.0,
                            &state.rules.1,
                            &link.sources,
                        )
                    })
                };
                for &(corner, cell) in &grid.levels[lvl] {
                    let a = project(corner);
                    if !screen.contains(a) {
                        continue;
                    }
                    let coverage = (cell.area as f32 / (step * step)).clamp(0., 1.);
                    let strength = (coverage.sqrt() * 1.85).clamp(0.055, 0.96) * fill as f32 / 255.;
                    let ink = if cell.accent > 0. {
                        Ink::from_rgba_unmultiplied(237, 48, 116, color.a())
                    } else {
                        color
                    };
                    mesh.add_colored_rect(
                        Rect::from_min_size(a, vec2(size, size)).shrink(gap),
                        ink.gamma_multiply(strength),
                    );
                }
            }
            state.mesh = Some(mesh);
            state.view = Some(key);
        }
        if let Some(mesh) = state.mesh.as_ref().filter(|m| !m.is_empty()) {
            p.add(Shape::mesh(mesh.clone()));
            let label = format!("Est. coverage · {} m", STEPS[level(mpp)] as u32);
            let ink = state.view.as_ref().unwrap().3[0].1;
            self.legend.push((label, ink));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scale_boundaries() {
        assert_eq!([5., 24.99, 25., 99.99, 100.].map(level), [0, 0, 1, 1, 2]);
    }
    #[test]
    fn footprint_rollup_and_rules() {
        let o = Object::read(&serde_json::json!({"properties":{"name":"Atlas"},"geometry":{"type":"Polygon","coordinates":[[[-0.001,0.],[0.,0.],[0.,0.001],[-0.001,0.001],[-0.001,0.]]]}}),0,[0.,0.]).unwrap();
        let grid = Fabric::build([&o].into_iter(), "atl", "atlas", &BTreeMap::new());
        assert!(o.area > 0.);
        for (cells, step) in grid.levels.iter().zip(STEPS) {
            assert_eq!(cells.len(), 1);
            assert_eq!(cells[0].0.x, -step);
            assert_eq!(cells[0].1.area, o.area);
            assert_eq!(cells[0].1.accent, o.area);
        }
        for (rule, sources) in [
            ("missing", BTreeMap::new()),
            ("", BTreeMap::from([(o.key, vec![])])),
        ] {
            assert!(Fabric::build([&o].into_iter(), rule, "", &sources)
                .levels
                .iter()
                .all(Vec::is_empty));
        }
    }
}
