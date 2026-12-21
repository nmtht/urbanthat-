//! Disposable, versioned per-user index. No writes in the project folder.
use super::*;
use std::hash::{Hash, Hasher};
use std::{fs, io::Write, path::PathBuf};
const MAGIC: &[u8; 8] = b"UTINDEX1";
pub(super) fn path(source: &Path) -> Option<PathBuf> {
    let mut key = std::collections::hash_map::DefaultHasher::new();
    source.canonicalize().ok()?.hash(&mut key);
    let base = std::env::var_os("URBANTHAT_CACHE")
        .map(PathBuf::from)
        .or_else(|| {
            let home = PathBuf::from(std::env::var_os("HOME")?);
            Some(
                home.join(if cfg!(target_os = "macos") {
                    "Library/Caches"
                } else {
                    ".cache"
                })
                .join("urbanthat"),
            )
        })?;
    Some(
        base.join("vectors")
            .join(format!("{:016x}.idx", key.finish())),
    )
}

#[derive(Default)]
pub(in crate::territory::cartography) struct Pages {
    pub cells: Vec<(Rect, Vec<usize>)>,
}
impl Pages {
    pub(super) fn build(objects: &[Arc<Object>]) -> Self {
        let mut cells = HashMap::<(i32, i32), (Rect, Vec<usize>)>::new();
        for (i, f) in objects.iter().enumerate() {
            let center = (f.min + f.max) / 1024.;
            let cell = cells
                .entry((center.x.floor() as i32, center.y.floor() as i32))
                .or_insert_with(|| (Rect::NOTHING, vec![]));
            cell.0 = cell.0.union(Rect::from_two_pos(
                egui::pos2(f.min.x, f.min.y),
                egui::pos2(f.max.x, f.max.y),
            ));
            cell.1.push(i);
        }
        Self {
            cells: cells.into_values().collect(),
        }
    }
}
pub(super) struct Snapshot {
    pub objects: Vec<Arc<Object>>,
    pub spans: Vec<(u64, usize)>,
    pub pages: Pages,
}
fn header(bytes: &[u8], origin: [f64; 2]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    for x in origin {
        out.extend(x.to_le_bytes());
    }
    out.extend((bytes.len() as u64).to_le_bytes());
    out.extend(crc32fast::hash(bytes).to_le_bytes());
    out
}
pub(super) fn write(
    path: &Path,
    bytes: &[u8],
    origin: [f64; 2],
    objects: &[Arc<Object>],
    spans: &[(u64, usize)],
    pages: &Pages,
) -> std::io::Result<()> {
    let mut out = header(bytes, origin);
    out.reserve(objects.len() * 68);
    for (f, &(offset, len)) in objects.iter().zip(spans) {
        for n in [
            offset,
            len as u64,
            f.key,
            f.length.to_bits(),
            f.area.to_bits(),
        ] {
            out.extend_from_slice(&n.to_le_bytes());
        }
        for v in [f.min.x, f.min.y, f.max.x, f.max.y] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        if f.attrs.is_empty() {
            out.extend_from_slice(&0u32.to_le_bytes());
        } else {
            let payload = serde_json::to_vec(&(&f.name, &f.index, &f.attrs))?;
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend(payload);
        }
    }
    for (rect, ids) in &pages.cells {
        for x in [rect.min.x, rect.min.y, rect.max.x, rect.max.y] {
            out.extend_from_slice(&x.to_le_bytes());
        }
        out.extend_from_slice(&(ids.len() as u32).to_le_bytes());
        for &id in ids {
            out.extend_from_slice(&(id as u32).to_le_bytes());
        }
    }
    out.extend_from_slice(&crc32fast::hash(&out).to_le_bytes());
    fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension(format!(
        "{}.{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.create_new(true).write(true).open(&tmp)?;
    let result = file.write_all(&out).and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub(super) fn read(
    path: &Path,
    bytes: &[u8],
    origin: [f64; 2],
    layer: usize,
    count: u64,
) -> Option<Snapshot> {
    let raw = fs::read(path).ok()?;
    let (body, crc) = raw.split_at_checked(raw.len().checked_sub(4)?)?;
    if crc32fast::hash(body).to_le_bytes() != crc {
        return None;
    }
    let mut body = body.strip_prefix(header(bytes, origin).as_slice())?;
    let count = usize::try_from(count).ok()?;
    if count > body.len() / 60 {
        return None;
    }
    let mut objects = Vec::with_capacity(count);
    let mut spans = Vec::with_capacity(count);
    macro_rules! read {
        ($ty:ty) => {{
            let (v, r) = body.split_first_chunk()?;
            body = r;
            <$ty>::from_le_bytes(*v)
        }};
    }
    for _ in 0..count {
        let offset = read!(u64);
        let len = usize::try_from(read!(u64)).ok()?;
        bytes.get(usize::try_from(offset).ok()?..)?.get(..len)?;
        spans.push((offset, len));
        let key = read!(u64);
        let length = read!(f64);
        let area = read!(f64);
        let min = Vec2::new(read!(f32), read!(f32));
        let max = Vec2::new(read!(f32), read!(f32));
        if !min.is_finite() || !max.is_finite() || min.cmpgt(max).any() {
            return None;
        }
        let n = read!(u32) as usize;
        let (name, index, attrs) = if n == 0 {
            Default::default()
        } else {
            let (data, rest) = body.split_at_checked(n)?;
            body = rest;
            serde_json::from_slice(data).ok()?
        };
        objects.push(Arc::new(Object {
            layer,
            key,
            min,
            max,
            name,
            index,
            attrs,
            length,
            area,
            parts: vec![],
        }));
    }
    let mut seen = vec![false; count];
    let mut pages = Pages::default();
    while !body.is_empty() {
        let rect = Rect::from_min_max(
            egui::pos2(read!(f32), read!(f32)),
            egui::pos2(read!(f32), read!(f32)),
        );
        let n = read!(u32) as usize;
        if n == 0 || n > count {
            return None;
        }
        let mut ids = Vec::with_capacity(n);
        for _ in 0..n {
            let i = read!(u32) as usize;
            if std::mem::replace(seen.get_mut(i)?, true) {
                return None;
            }
            ids.push(i);
        }
        pages.cells.push((rect, ids));
    }
    seen.iter().all(|v| *v).then_some(Snapshot {
        objects,
        spans,
        pages,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn index_roundtrip_rejects_stale_and_truncated_data() {
        let path =
            std::env::temp_dir().join(format!("atlas-{}-index-test.idx", std::process::id()));
        let origin = [53., 47.];
        let raw=r#"{"properties":{"name":"Река"},"geometry":{"type":"LineString","coordinates":[[46.9,53],[47.1,53]]}}"#.as_bytes();
        let objects = vec![Arc::new(
            Object::read(&serde_json::from_slice(raw).unwrap(), 1, origin).unwrap(),
        )];
        let spans = [(0, raw.len())];
        write(
            &path,
            raw,
            origin,
            &objects,
            &spans,
            &Pages::build(&objects),
        )
        .unwrap();
        let snapshot = read(&path, raw, origin, 2, 1).unwrap();
        assert_eq!(snapshot.objects[0].name, "Река");
        assert_eq!(snapshot.objects[0].layer, 2);
        assert_eq!(snapshot.objects[0].key, objects[0].key);
        assert_eq!(snapshot.spans, spans);
        let mut map = Map::default();
        map.objects = snapshot.objects;
        map.by_layer.insert(2, vec![0]);
        map.pages.insert(2, (0, snapshot.pages));
        let query = Rect::from_center_size(egui::pos2(3500., 0.), egui::vec2(2., 2.));
        assert_eq!(&*map.candidates(2, query), &[0]);
        assert!(map
            .candidates(2, query.translate(egui::vec2(0., 100.)))
            .is_empty());
        assert!(read(&path, raw, [53., 48.], 2, 1).is_none());
        let mut changed = raw.to_vec();
        changed[5] ^= 1;
        assert!(read(&path, &changed, origin, 2, 1).is_none());
        assert!(read(&path, raw, origin, 2, 2).is_none());
        fs::write(&path, b"broken").unwrap();
        assert!(read(&path, raw, origin, 2, 1).is_none());
        fs::remove_file(path).unwrap();
    }
}
