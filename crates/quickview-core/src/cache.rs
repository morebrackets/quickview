use crate::decode::DecodedImage;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::Semaphore;

const DEFAULT_CACHE_CAPACITY: usize = 9;

/// Bounded LRU in-memory cache of decoded images paired with background neighbor preloading.
#[derive(Clone)]
pub struct ImageCache {
    inner: Arc<Mutex<CacheInner>>,
    semaphore: Arc<Semaphore>,
}

struct CacheInner {
    capacity: usize,
    entries: HashMap<PathBuf, Arc<DecodedImage>>,
    order: VecDeque<PathBuf>,
    in_flight: HashSet<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct PreloadHandle {
    pub path: PathBuf,
    pub decoded: Arc<DecodedImage>,
}

impl Default for ImageCache {
    fn default() -> Self {
        Self::new(DEFAULT_CACHE_CAPACITY, 3)
    }
}

impl ImageCache {
    pub fn new(capacity: usize, max_workers: usize) -> Self {
        Self {
            inner: Arc::new(Mutex::new(CacheInner {
                capacity: capacity.max(3),
                entries: HashMap::new(),
                order: VecDeque::new(),
                in_flight: HashSet::new(),
            })),
            semaphore: Arc::new(Semaphore::new(max_workers.max(1))),
        }
    }

    pub fn get(&self, path: &Path) -> Option<Arc<DecodedImage>> {
        let mut g = self.inner.lock().ok()?;
        let found = g.entries.get(path).cloned()?;
        g.order.retain(|p| p != path);
        g.order.push_back(path.to_path_buf());
        Some(found)
    }

    pub fn insert(&self, path: PathBuf, img: Arc<DecodedImage>) {
        if let Ok(mut g) = self.inner.lock() {
            g.in_flight.remove(&path);
            g.order.retain(|p| p != &path);
            while g.entries.len() >= g.capacity {
                if let Some(oldest) = g.order.pop_front() {
                    g.entries.remove(&oldest);
                } else {
                    break;
                }
            }
            g.order.push_back(path.clone());
            g.entries.insert(path, img);
        }
    }

    pub fn invalidate(&self, path: &Path) {
        if let Ok(mut g) = self.inner.lock() {
            g.entries.remove(path);
            g.order.retain(|p| p != path);
            g.in_flight.remove(path);
        }
    }

    pub fn clear(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.entries.clear();
            g.order.clear();
            g.in_flight.clear();
        }
    }

    /// Loads `path` immediately from cache or decodes on a blocking worker thread.
    pub async fn load_or_decode(
        &self,
        path: PathBuf,
    ) -> Result<Arc<DecodedImage>, crate::decode::QuickViewError> {
        if let Some(hit) = self.get(&path) {
            return Ok(hit);
        }
        let _permit = self
            .semaphore
            .acquire()
            .await
            .map_err(|e| crate::decode::QuickViewError::TaskJoin(e.to_string()))?;
        let p_clone = path.clone();
        let decoded =
            tokio::task::spawn_blocking(move || crate::decode::decode_image_sync(&p_clone))
                .await
                .map_err(|e| crate::decode::QuickViewError::TaskJoin(e.to_string()))??;
        let arc = Arc::new(decoded);
        self.insert(path, Arc::clone(&arc));
        Ok(arc)
    }

    /// Warms neighboring images silently in the background without blocking the UI thread.
    pub fn preload_neighbors(&self, paths: Vec<PathBuf>) {
        for path in paths {
            let should_spawn = {
                let Ok(mut g) = self.inner.lock() else {
                    return;
                };
                if g.entries.contains_key(&path) || g.in_flight.contains(&path) {
                    false
                } else {
                    g.in_flight.insert(path.clone());
                    true
                }
            };
            if !should_spawn {
                continue;
            }
            let cache = self.clone();
            tokio::spawn(async move {
                let Ok(_permit) = cache.semaphore.acquire().await else {
                    if let Ok(mut g) = cache.inner.lock() {
                        g.in_flight.remove(&path);
                    }
                    return;
                };
                let p_clone = path.clone();
                let res =
                    tokio::task::spawn_blocking(move || crate::decode::decode_image_sync(&p_clone))
                        .await;
                if let Ok(Ok(decoded)) = res {
                    cache.insert(path, Arc::new(decoded));
                } else if let Ok(mut g) = cache.inner.lock() {
                    g.in_flight.remove(&path);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::{DecodedFrame, Histogram};

    fn dummy_img(name: &str) -> Arc<DecodedImage> {
        Arc::new(DecodedImage {
            path: PathBuf::from(name),
            frames: vec![DecodedFrame {
                rgba: Arc::from(vec![0u8; 16].into_boxed_slice()),
                width: 2,
                height: 2,
                delay_ms: 0,
            }],
            intrinsic_width: 2,
            intrinsic_height: 2,
            format_label: "PNG".into(),
            color_space: "Rgba8".into(),
            is_vector: false,
            histogram: Histogram::default(),
        })
    }

    #[test]
    fn lru_evicts_least_recently_used_entry() {
        let cache = ImageCache::new(3, 2);
        cache.insert(PathBuf::from("a"), dummy_img("a"));
        cache.insert(PathBuf::from("b"), dummy_img("b"));
        cache.insert(PathBuf::from("c"), dummy_img("c"));
        // Touch "a" so "b" becomes LRU
        assert!(cache.get(Path::new("a")).is_some());
        cache.insert(PathBuf::from("d"), dummy_img("d"));
        assert!(cache.get(Path::new("b")).is_none());
        assert!(cache.get(Path::new("a")).is_some());
        assert!(cache.get(Path::new("d")).is_some());
    }
}
