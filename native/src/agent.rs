//! Agent tools use the same validated draft path as interactive modelling.
use super::*;
use serde_json::{json, Value};
use std::hash::{Hash, Hasher};
type Reply = Result<Value, &'static str>;
pub(super) fn stamp(p: &Planning) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    audit::current_stamp(p).hash(&mut h);
    p.locked.hash(&mut h);
    h.finish()
}
fn relative(points: &[Vec2], anchor: Vec2, start: usize) -> Vec<[f32; 2]> {
    points
        .iter()
        .skip(start)
        .take(256)
        .map(|v| (*v - anchor).to_array())
        .collect()
}
pub(crate) fn call(
    params: &Value,
    p: &Planning,
    s: &StreetEditor,
    orbit: &Orbit,
    territory: bool,
    origin: Option<[f64; 2]>,
    report: &audit::Panel,
    composer: &mut modeling::Composer,
    busy: bool,
) -> Reply {
    if !audit::ready(p, s) {
        return Err("Дождитесь пересчёта модели.");
    }
    let name = params["name"].as_str().ok_or("Нужно имя инструмента")?;
    let args = &params["arguments"];
    let anchor = orbit.target.xz();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    stamp(p).hash(&mut hasher);
    anchor.to_array().map(f32::to_bits).hash(&mut hasher);
    origin.map(|q| q.map(f64::to_bits)).hash(&mut hasher);
    let selected = modeling::selected(p, s, territory);
    if let Some((label, _, tag)) = &selected {
        label.hash(&mut hasher);
        tag.hash(&mut hasher);
    }
    let rev = format!("{:016x}", hasher.finish());
    if name == "project_snapshot" {
        return Ok(
            json!({"revision":rev,"coordinates":"metres relative to viewport center, x east y south","counts":{"buildings":p.buildings.len(),"streets":s.streets.len(),"zones":p.zones.len(),"territory":p.districts.len(),"parking":p.parking.len(),"stops":p.stops.len(),"boundary":usize::from(!p.boundary.is_empty())},"selected":selected.map(|(label,v,_)|json!({"label":label,"vertex_count":v.len(),"points":relative(&v,anchor,0)})),"draft_pending":composer.preview()}),
        );
    }
    if args["revision"].as_str() != Some(rev.as_str()) {
        return Err("Изменились проект, вид или выделение. Получите project_snapshot заново.");
    }
    match name {
        "project_geometry" => {
            let layer = args["layer"].as_str().ok_or("Укажите слой")?;
            let number = |k: &str, d: u64| -> Result<usize, &'static str> {
                match args.get(k) {
                    None => Ok(d as usize),
                    Some(v) => v
                        .as_u64()
                        .filter(|v| *v <= 10_000_000)
                        .map(|v| v as usize)
                        .ok_or("Недопустимый индекс"),
                }
            };
            let start = number("offset", 0)?;
            let take = number("limit", 10)?;
            let vertex = number("vertex_offset", 0)?;
            if !(1..=20).contains(&take) {
                return Err("За запрос доступно от 1 до 20 объектов.");
            }
            let mut rows = Vec::new();
            for i in start..start + take {
                let add = |q: &[Vec2], kind: &str| json!({"index":i,"type":kind,"vertex_count":q.len(),"points":relative(q,anchor,vertex)});
                let row = match layer {
                    "boundary" => {
                        if i == 0 && !p.boundary.is_empty() {
                            add(&p.boundary, "boundary")
                        } else {
                            break;
                        }
                    }
                    "buildings" => {
                        let Some(b) = p.buildings.get(i) else { break };
                        let mut row = add(&ring_points(b.footprint.exterior()), "building");
                        row["height"] = json!(b.height);
                        row["imported"] = json!(b.imported);
                        row
                    }
                    "streets" => {
                        let Some(st) = s.streets.get(i) else { break };
                        let mut row = add(&st.points, "road");
                        row["width"] = json!(st.profile.total());
                        row["lanes"] = json!(st.profile.lanes);
                        row["level"] = json!(st.layer);
                        row
                    }
                    "zones" => {
                        let Some(z) = p.zones.get(i) else { break };
                        let mut row = add(&z.poly, z.spec.use_type.name());
                        row["height"] = json!(z.spec.height);
                        row
                    }
                    "territory" => {
                        let Some(d) = p.districts.get(i) else { break };
                        let mut row = add(&d.points, d.kind.label());
                        row["name"] = json!(d.name.chars().take(80).collect::<String>());
                        row
                    }
                    "parking" => {
                        let Some(lot) = p.parking.get(i) else { break };
                        add(lot, "parking")
                    }
                    "stops" => {
                        let Some(stop) = p.stops.get(i) else { break };
                        add(&[stop.p], "stop")
                    }
                    _ => return Err("Неизвестный слой."),
                };
                rows.push(row);
            }
            Ok(json!({"revision":rev,"objects":rows,"offset":start,"vertex_offset":vertex}))
        }
        "project_analysis" => Ok(
            json!({"revision":rev,"report":report.latest(p,s,50).ok_or("Сначала выполните актуальную проверку в панели анализа.")?}),
        ),
        "propose_geometry" => {
            if busy || args.as_object().is_none_or(|o| o.len() != 2) {
                return Err("Завершите текущий запрос и передайте только revision и ops.");
            }
            composer.stage(
                &json!({"ops":args["ops"]}).to_string(),
                "Эскиз от MCP",
                p,
                s,
                anchor,
                territory,
                origin,
            )?;
            Ok(
                json!({"status":"preview_only","applied":false,"message":"Ожидает проверки в UrbanThat"}),
            )
        }
        _ => Err("Инструмент не разрешён"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_write_without_review() {
        let mut p = Planning::default();
        let mut s = StreetEditor::default();
        p.dirty = false;
        s.dirty = false;
        p.last_revision = s.revision;
        let mut model = modeling::Composer::default();
        let invoke = |q: Value, c: &mut modeling::Composer| {
            call(
                &q,
                &p,
                &s,
                &Orbit {
                    yaw: 0.,
                    pitch: 0.,
                    distance: 300.,
                    target: Vec3::ZERO,
                    top: true,
                },
                true,
                None,
                &audit::Panel::default(),
                c,
                false,
            )
        };
        let snap = invoke(json!({"name":"project_snapshot"}), &mut model).unwrap();
        let rev = &snap["revision"];
        assert!(invoke(json!({"name":"project_geometry","arguments":{"revision":rev,"layer":"zones","limit":21}}),&mut model).is_err());
        let mut req = json!({"name":"propose_geometry","arguments":{"revision":"stale","ops":[{"kind":"park","size":[34,70]}]}});
        assert!(invoke(req.clone(), &mut model).is_err());
        req["arguments"]["revision"] = rev.clone();
        assert_eq!(invoke(req.clone(), &mut model).unwrap()["applied"], false);
        assert!(invoke(req, &mut model).is_err());
        assert!(model.preview());
        assert!(p.districts.is_empty());
    }
}
