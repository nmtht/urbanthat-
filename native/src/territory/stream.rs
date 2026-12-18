use super::*;
use bevy::tasks::{block_on, poll_once, IoTaskPool, Task};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};

type Message = Result<cartography::paging::LayerData, String>;
struct Worker {
    rx: Mutex<mpsc::Receiver<Message>>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

const CAPACITY: usize = 96;
const IN_FLIGHT: usize = 8;
const UPLOADS: usize = 4;

#[derive(Default)]
pub(super) struct Stream {
    vectors: Option<Worker>,
    pending: HashMap<String, Task<Option<egui::ColorImage>>>,
    cache: HashMap<String, (u64, egui::TextureHandle)>,
    failed: HashSet<String>,
    frame: u64,
}

impl Stream {
    // All tasks belong to this package. Dropping the stream also drops its
    // result channels, including when a package is reopened at the same path.
    pub fn start(root: String, catalog: Arc<Catalog>) -> Self {
        let (tx, rx) = mpsc::sync_channel(1);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        // Keep long CPU-bound indexing out of Bevy's shared task pool.
        std::thread::spawn(move || {
            cartography::Map::scan(&root, &catalog, &flag, |layer| tx.send(layer).is_ok());
        });
        Self {
            vectors: Some(Worker {
                rx: Mutex::new(rx),
                cancel,
            }),
            ..default()
        }
    }
    pub fn poll(&mut self, map: &mut cartography::Map) {
        let Some(worker) = &mut self.vectors else {
            return;
        };
        match worker.rx.get_mut().unwrap().try_recv() {
            Ok(layer) => {
                map.append(layer);
                map.start_reader();
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => self.vectors = None,
        }
    }
    pub fn loading(&self) -> bool {
        self.vectors.is_some()
    }
    pub fn status(&self, ui: &mut egui::Ui) {
        if self.loading() {
            ui.small("Indexing vector layers…");
        }
        if !self.pending.is_empty() || !self.cache.is_empty() {
            ui.small(format!(
                "Tiles   {} cached · {} loading",
                self.cache.len(),
                self.pending.len()
            ));
        }
    }
    pub fn begin(&mut self) {
        self.frame += 1;
    }
    pub fn tile(&mut self, root: &str, key: &str) -> Option<egui::TextureId> {
        if let Some((stamp, texture)) = self.cache.get_mut(key) {
            *stamp = self.frame;
            return Some(texture.id());
        }
        if self.pending.len() < IN_FLIGHT
            && !self.pending.contains_key(key)
            && !self.failed.contains(key)
        {
            let path = Path::new(root).join(format!("{key}.png"));
            self.pending.insert(
                key.into(),
                IoTaskPool::get().spawn(async move {
                    let image = image::open(path).ok()?;
                    if image.width() != 512 || image.height() != 512 {
                        return None;
                    }
                    Some(egui::ColorImage::from_rgba_unmultiplied(
                        [512, 512],
                        &image.into_rgba8(),
                    ))
                }),
            );
        }
        None
    }
    // Display the corresponding part of a coarser tile during zoom-in.
    pub fn parent(
        &self,
        layer: usize,
        n: usize,
        x: usize,
        y: usize,
    ) -> Option<(egui::TextureId, egui::Rect)> {
        for parent in [4, 1] {
            if parent >= n {
                continue;
            }
            let ratio = n / parent;
            let key = format!("{layer}-{parent}-{}-{}", x / ratio, y / ratio);
            if let Some((_, texture)) = self.cache.get(&key) {
                let scale = 1. / ratio as f32;
                let start = egui::pos2((x % ratio) as f32 * scale, (y % ratio) as f32 * scale);
                return Some((
                    texture.id(),
                    egui::Rect::from_min_size(start, egui::Vec2::splat(scale)),
                ));
            }
        }
        None
    }
    pub fn finish(&mut self, ctx: &egui::Context, visible: &HashSet<String>, error: &mut String) {
        self.failed.retain(|key| visible.contains(key));
        let mut budget = UPLOADS;
        self.pending.retain(|key, task| {
            if !visible.contains(key) {
                return false;
            }
            if budget == 0 {
                return true;
            }
            let Some(result) = block_on(poll_once(task)) else {
                return true;
            };
            let Some(image) = result else {
                *error = format!("Missing or invalid tile {key}");
                self.failed.insert(key.clone());
                return false;
            };
            budget -= 1;
            if self.cache.len() >= CAPACITY {
                let oldest = self
                    .cache
                    .iter()
                    .filter(|(k, _)| !visible.contains(*k))
                    .min_by_key(|(_, entry)| entry.0)
                    .map(|(k, _)| k.clone());
                if let Some(old) = oldest {
                    self.cache.remove(&old);
                }
            }
            let texture = ctx.load_texture(key, image, egui::TextureOptions::LINEAR);
            self.cache.insert(key.clone(), (self.frame, texture));
            false
        });
        if self.loading() || !self.pending.is_empty() || budget < UPLOADS {
            ctx.request_repaint();
        }
    }
}
