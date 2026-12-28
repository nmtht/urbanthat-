//! Original GeoJSON is the backing store. IDs stay in source order even when
//! a viewport is revisited after its decoded geometry has been evicted.
pub(super) mod disk;
use super::*;
use serde_json::value::RawValue;
use std::io::{Read, Seek, SeekFrom};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Mutex,
};

const CACHE_BYTES: usize = 32 << 20;
const RESIDENT_BYTES: usize = 2 << 20;

#[derive(Deserialize)]
struct Collection<'a> {
    #[serde(borrow)]
    features: Vec<&'a RawValue>,
}
struct Source {
    file: std::fs::File,
    origin: [f64; 2],
    first: usize,
    spans: Vec<(u64, usize)>,
}
impl Source {
    fn fetch(&mut self, id: usize, item: &Object) -> Option<Arc<Object>> {
        let &(offset, len) = self.spans.get(id.checked_sub(self.first)?)?;
        self.file.seek(SeekFrom::Start(offset)).ok()?;
        let mut bytes = vec![0; len];
        self.file.read_exact(&mut bytes).ok()?;
        let v: Value = serde_json::from_slice(&bytes).ok()?;
        let object = Object::read(&v, item.layer, self.origin)?;
        (object.key == item.key && object.attrs == item.attrs).then(|| Arc::new(object))
    }
}
#[derive(Default)]
pub(super) struct Cache {
    sources: HashMap<usize, Arc<Mutex<Source>>>,
    pending: HashSet<usize>,
    oversize: HashSet<usize>,
    sender: Option<mpsc::SyncSender<(usize, Arc<Object>)>>,
    entries: HashMap<usize, (Arc<Object>, usize, bool)>,
    order: std::collections::VecDeque<usize>,
    bytes: usize,
    failed: HashSet<usize>,
}
impl Cache {
    fn hit(&mut self, id: usize) -> Option<Arc<Object>> {
        let (obj, _, recent) = self.entries.get_mut(&id)?;
        *recent = true;
        Some(obj.clone())
    }
    fn insert(&mut self, id: usize, obj: Arc<Object>) {
        if self.entries.contains_key(&id) {
            return;
        }

        // Include parsed strings, path capacities and triangulation in the estimate.
        let cost = 512
            + obj.index.len() * 4
            + obj
                .parts
                .iter()
                .map(|p| {
                    64 + p.tri.capacity() * 8
                        + p.paths
                            .iter()
                            .map(|line| 32 + line.capacity() * 8)
                            .sum::<usize>()
                })
                .sum::<usize>();
        if cost <= CACHE_BYTES {
            while self.bytes + cost > CACHE_BYTES {
                // Second chance keeps hot shapes without re-sorting on every paint.
                let old = self.order.pop_front().unwrap();
                if std::mem::take(&mut self.entries.get_mut(&old).unwrap().2) {
                    self.order.push_back(old);
                    continue;
                }
                self.bytes -= self.entries.remove(&old).unwrap().1;
            }
            self.bytes += cost;
            self.order.push_back(id);
            self.entries.insert(id, (obj, cost, false));
        } else {
            self.oversize.insert(id);
        }
    }
}
pub(in crate::territory) struct LayerData {
    id: usize,
    objects: Vec<Arc<Object>>,
    tree: Option<SpatialIndex>,
    source: Option<Source>,
    pages: Option<disk::Pages>,
    warm: bool,
    fabric: Option<fabric::Fabric>,
}
// Build each layer atomically so a broken source never contributes partial
// quantities or shifts the IDs of a later successfully loaded layer mid-frame.
impl LayerData {
    fn read(
        path: &Path,
        id: usize,
        c: &Catalog,
        start: usize,
        budget: &mut usize,
        cancel: &AtomicBool,
    ) -> Result<Self, String> {
        let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        let paged = bytes.len() > *budget;
        let path = paged.then(|| disk::path(path)).flatten();
        if let Some(snapshot) = path
            .as_ref()
            .and_then(|p| disk::read(p, &bytes, c.origin, id, c.layers[id].count))
        {
            return Ok(Self {
                id,
                objects: snapshot.objects,
                tree: None,
                pages: Some(snapshot.pages),
                warm: true,
                fabric: None,
                source: Some(Source {
                    file,
                    origin: c.origin,
                    first: start,
                    spans: snapshot.spans,
                }),
            });
        }
        let data: Collection = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let count = data.features.len();
        if count as u64 != c.layers[id].count {
            return Err(format!(
                "Ожидалось записей {}, найдено {count}",
                c.layers[id].count
            ));
        }
        let mut spans = Vec::new();
        let mut objects = Vec::with_capacity(count);
        for (i, raw) in data.features.into_iter().enumerate() {
            if i % 256 == 0 && cancel.load(Ordering::Relaxed) {
                return Err("Отменено".into());
            }
            let v: Value = serde_json::from_str(raw.get()).map_err(|e| e.to_string())?;
            let mut item = Object::read(&v, id, c.origin)
                .ok_or_else(|| format!("Ошибка геометрии №{}", i + 1))?;
            if paged {
                let offset = raw.get().as_ptr() as usize - bytes.as_ptr() as usize;
                spans.push((offset as u64, raw.get().len()));
                item.parts = Vec::new();
            }
            objects.push(Arc::new(item));
        }
        if !paged {
            *budget -= bytes.len();
        }
        let pages = paged.then(|| disk::Pages::build(&objects));
        if let (Some(path), Some(pages)) = (path, pages.as_ref()) {
            if !cancel.load(Ordering::Relaxed) {
                if let Err(e) = disk::write(&path, &bytes, c.origin, &objects, &spans, pages) {
                    eprintln!("Векторный кеш — {e}");
                }
            }
        }
        drop(bytes);
        let tree = (!paged && count >= 128).then(|| {
            RTree::bulk_load(
                objects
                    .iter()
                    .enumerate()
                    .map(|(i, f)| {
                        GeomWithData::new(
                            Rectangle::from_corners(f.min.to_array(), f.max.to_array()),
                            start + i,
                        )
                    })
                    .collect(),
            )
        });
        Ok(Self {
            id,
            objects,
            tree,
            pages,
            warm: false,
            fabric: None,
            source: paged.then_some(Source {
                file,
                origin: c.origin,
                first: start,
                spans,
            }),
        })
    }
}
impl Map {
    pub(in crate::territory) fn scan(
        root: &str,
        c: &Catalog,
        cancel: &AtomicBool,
        mut emit: impl FnMut(Result<LayerData, String>) -> bool,
    ) {
        let mut start = 0;
        let mut budget = RESIDENT_BYTES;
        for (id, l) in c.layers.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if l.raster {
                continue;
            }
            let mut path = Path::new(root).join(format!("vector-{id}.geojson"));
            if !path.exists()
                && Path::new(root).join("OSM.txt").exists()
                && !l.name.contains(['/', '\\'])
                && !matches!(l.name.as_str(), "." | "..")
            {
                path = Path::new(root)
                    .join("sources")
                    .join(id.to_string())
                    .join(format!("{}.geojson", l.name));
            }
            if !path.exists() && !l.tiles.is_empty() {
                continue;
            }
            let mut result = LayerData::read(&path, id, c, start, &mut budget, cancel)
                .map_err(|e| format!("{} · {e}", l.name));
            if let Ok(data) = &mut result {
                if kind(&l.name) == 3 {
                    data.fabric = Some(fabric::Fabric::build(
                        data.objects.iter().map(AsRef::as_ref),
                        "",
                        "",
                        &BTreeMap::new(),
                    ));
                }
                start += data.objects.len();
            }
            if !emit(result) {
                break;
            }
        }
    }
    pub(in crate::territory) fn append(&mut self, result: Result<LayerData, String>) {
        let data = match result {
            Ok(data) => data,
            Err(e) => {
                self.errors.push(e);
                return;
            }
        };
        let id = data.id;
        if let Some(grid) = data.fabric {
            self.fabric.original.insert(id, grid);
        }
        let start = self.objects.len();
        self.objects.extend(data.objects);
        if data.warm {
            self.restored += 1
        }
        if let Some(pages) = data.pages {
            self.pages.insert(id, (start, pages));
        }
        if let Some(tree) = data.tree {
            self.index.insert(id, tree);
        }
        if let Some(source) = data.source {
            self.cache
                .lock()
                .unwrap()
                .sources
                .insert(id, Arc::new(Mutex::new(source)));
        }
        self.by_layer
            .insert(id, (start..self.objects.len()).collect());
    }
    // Paint never waits for disk. Limit queued work after a camera jump.
    // The thread holds only a weak reference between requests so an old
    // package cannot deliver geometry to a new one with the same IDs.
    pub(in crate::territory) fn start_reader(&self) {
        let mut state = self.cache.lock().unwrap();
        if state.sources.is_empty() || state.sender.is_some() {
            return;
        }
        let (tx, rx) = mpsc::sync_channel::<(usize, Arc<Object>)>(1024);
        let weak = Arc::downgrade(&self.cache);
        std::thread::spawn(move || {
            while let Ok((id, item)) = rx.recv() {
                let Some(shared) = weak.upgrade() else { break };
                fetch(&shared, id, &item);
                shared.lock().unwrap().pending.remove(&id);
            }
        });
        state.sender = Some(tx);
    }
    pub(super) fn has_reader(&self) -> bool {
        self.cache.lock().unwrap().sender.is_some()
    }
    pub(super) fn visible_geometry(&self, id: usize) -> Option<Arc<Object>> {
        let item = self.objects.get(id)?;
        if !item.parts.is_empty() {
            return Some(item.clone());
        }
        let mut cache = self.cache.lock().unwrap();
        if let Some(obj) = cache.hit(id) {
            return Some(obj);
        }
        if cache.failed.contains(&item.layer) || cache.pending.contains(&id) {
            return None;
        }
        if let Some(tx) = &cache.sender {
            if !cache.oversize.contains(&id) {
                if tx.try_send((id, item.clone())).is_ok() {
                    cache.pending.insert(id);
                }
                return None;
            }
        }
        drop(cache);
        fetch(&self.cache, id, item)
    }
    // Explicit edits require exact geometry even if painting is still catching up.
    pub(super) fn resolve(&self, id: usize) -> Option<Arc<Object>> {
        let item = self.objects.get(id)?;
        if !item.parts.is_empty() {
            return Some(item.clone());
        }
        fetch(&self.cache, id, item)
    }
    pub(in crate::territory) fn pending(&self) -> usize {
        self.cache.lock().unwrap().pending.len()
    }
    pub(super) fn stats(&self, ui: &mut egui::Ui) {
        let cache = self.cache.lock().unwrap();
        if !cache.sources.is_empty() {
            ui.small(format!(
                "Повторно использовано индексов {} / {}",
                self.restored,
                cache.sources.len()
            ));
            ui.small(format!(
                "Слоёв {} · объектов в кеше {} · ≈ {:.1} МиБ",
                cache.sources.len(),
                cache.entries.len(),
                cache.bytes as f32 / 1048576.
            ));
        }
        if !cache.pending.is_empty() {
            ui.small(format!("Чтение геометрии · в очереди {}", cache.pending.len()));
        }
        if !cache.failed.is_empty() {
            ui.colored_label(
                Ink::RED,
                "Источник изменён или недоступен. Откройте пакет снова.",
            );
        }
        for e in &self.errors {
            ui.colored_label(Ink::RED, e);
        }
    }
    #[cfg(test)]
    pub(in crate::territory) fn load(root: &str, c: &Catalog) -> Self {
        let mut map = Self::default();
        Self::scan(root, c, &AtomicBool::new(false), |layer| {
            map.append(layer);
            true
        });
        map
    }
}

fn fetch(shared: &Mutex<Cache>, id: usize, item: &Object) -> Option<Arc<Object>> {
    let source = {
        let mut cache = shared.lock().unwrap();
        if let Some(obj) = cache.hit(id) {
            return Some(obj);
        }
        if cache.failed.contains(&item.layer) {
            return None;
        }
        cache.sources.get(&item.layer)?.clone()
    };
    let result = source.lock().unwrap().fetch(id, item);
    let mut cache = shared.lock().unwrap();
    if let Some(obj) = &result {
        cache.insert(id, obj.clone());
    } else {
        cache.failed.insert(item.layer);
    }
    result
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    pub(in crate::territory::cartography) fn paged_demo() -> Map {
        let mut map = Map::default();
        let c = Catalog::read(NIKOLAEVKA).unwrap();
        for id in 0..2 {
            let path = Path::new(NIKOLAEVKA).join(format!("vector-{id}.geojson"));
            map.append(LayerData::read(
                &path,
                id,
                &c,
                map.objects.len(),
                &mut 0,
                &AtomicBool::new(false),
            ));
        }
        assert!(map.errors.is_empty());
        assert_eq!(map.objects.len(), 65);
        map
    }

    #[test]
    fn background_shapes_use_global_ids_and_hold_no_unrequested_geometry() {
        let map = paged_demo();
        assert!(map.objects.iter().all(|f| f.parts.is_empty()));
        map.start_reader();
        assert!(map.visible_geometry(60).is_none());
        let start = Instant::now();
        while map.pending() != 0 {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(1));
        }
        let road = map.visible_geometry(60).unwrap();
        assert_eq!(road.key, map.objects[60].key);
        assert!(road.length > 0.);
        assert_eq!(map.cache.lock().unwrap().entries.len(), 1);
        assert!(!map.resolve(0).unwrap().name.is_empty());
        assert_eq!(map.cache.lock().unwrap().entries.len(), 2);
    }

    #[test]
    fn eviction_reloads_original_geometry_and_preserves_selection() {
        let mut map = paged_demo();
        map.selected = Some(57);
        let target = map.target();
        let road = map.resolve(57).unwrap();
        {
            let mut cache = map.cache.lock().unwrap();
            // Exercise the real eviction loop using a nearly full budget.
            cache.bytes = CACHE_BYTES;
            cache.insert(0, map.objects[0].clone());
            assert!(!cache.entries.contains_key(&57));
            assert!(cache.bytes <= CACHE_BYTES);
        }
        let loaded = map.resolve(57).unwrap();
        assert!(!Arc::ptr_eq(&road, &loaded));
        assert_eq!(loaded.parts[0].paths, road.parts[0].paths);
        assert_eq!(map.target(), target);
    }

    #[test]
    fn rejected_layer_is_atomic_and_scan_can_be_cancelled() {
        let mut c = Catalog::read(NIKOLAEVKA).unwrap();
        c.layers[0].count += 1;
        let mut map = Map::default();
        let cancel = AtomicBool::new(false);
        Map::scan(NIKOLAEVKA, &c, &cancel, |layer| {
            map.append(layer);
            cancel.store(true, Ordering::Relaxed);
            true
        });
        assert!(map.objects.is_empty());
        assert_eq!(map.errors.len(), 1);
        assert!(map.errors[0].contains("Places"));
    }

    #[test]
    fn lod_keeps_only_selected_object_on_hidden_layer() {
        let mut map = paged_demo();
        assert!(map.visible_ids(1, Rect::EVERYTHING, true, 3, 6.).is_empty());
        map.selected = Some(60);
        assert_eq!(&*map.visible_ids(1, Rect::EVERYTHING, true, 3, 6.), &[60]);
        assert_eq!(map.visible_ids(1, Rect::EVERYTHING, false, 3, 6.).len(), 8);
    }
}
