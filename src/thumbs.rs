//! Miniaturas de imagens: decodificação em segundo plano, cache em disco
//! (~/.cache/explora/thumbs) e teto de texturas na memória.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};

use eframe::egui;

const THUMB_SIZE: u32 = 256;
const MAX_TEXTURES: usize = 160;
const MAX_SOURCE_BYTES: u64 = 64 * 1024 * 1024;

pub fn is_image(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp")
    )
}

struct ThumbResult {
    path: PathBuf,
    image: Option<egui::ColorImage>,
}

pub struct Thumbs {
    textures: HashMap<PathBuf, egui::TextureHandle>,
    order: VecDeque<PathBuf>,
    failed: HashSet<PathBuf>,
    pending: HashSet<PathBuf>,
    tx: Sender<PathBuf>,
    rx: Receiver<ThumbResult>,
}

impl Thumbs {
    pub fn new(ctx_holder: std::sync::Arc<std::sync::Mutex<Option<egui::Context>>>) -> Self {
        let (req_tx, req_rx) = std::sync::mpsc::channel::<PathBuf>();
        let (res_tx, res_rx) = std::sync::mpsc::channel::<ThumbResult>();
        std::thread::spawn(move || {
            while let Ok(path) = req_rx.recv() {
                let image = load_thumbnail(&path);
                if res_tx.send(ThumbResult { path, image }).is_err() {
                    break;
                }
                if let Ok(holder) = ctx_holder.lock() {
                    if let Some(ctx) = holder.as_ref() {
                        ctx.request_repaint();
                    }
                }
            }
        });
        Thumbs {
            textures: HashMap::new(),
            order: VecDeque::new(),
            failed: HashSet::new(),
            pending: HashSet::new(),
            tx: req_tx,
            rx: res_rx,
        }
    }

    /// Coleta resultados prontos e vira textura (na thread da interface).
    pub fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(result) = self.rx.try_recv() {
            self.pending.remove(&result.path);
            match result.image {
                Some(image) => {
                    let handle = ctx.load_texture(
                        format!("thumb-{}", result.path.display()),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    if self.textures.insert(result.path.clone(), handle).is_none() {
                        self.order.push_back(result.path);
                    }
                    while self.textures.len() > MAX_TEXTURES {
                        if let Some(old) = self.order.pop_front() {
                            self.textures.remove(&old);
                        } else {
                            break;
                        }
                    }
                }
                None => {
                    self.failed.insert(result.path);
                }
            }
        }
    }

    /// Devolve a textura se pronta; senão enfileira a decodificação.
    pub fn get(&mut self, path: &Path) -> Option<(egui::TextureId, egui::Vec2)> {
        if let Some(handle) = self.textures.get(path) {
            return Some((handle.id(), handle.size_vec2()));
        }
        if !self.failed.contains(path) && !self.pending.contains(path) {
            self.pending.insert(path.to_path_buf());
            let _ = self.tx.send(path.to_path_buf());
        }
        None
    }

    #[cfg(test)]
    pub fn ready_count(&self) -> usize {
        self.textures.len()
    }
}

fn cache_file(path: &Path) -> Option<PathBuf> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    meta.len().hash(&mut hasher);
    modified.hash(&mut hasher);
    let cache_home = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::fs_ops::home_dir().join(".cache"));
    Some(
        cache_home
            .join("explora/thumbs")
            .join(format!("{:016x}.png", hasher.finish())),
    )
}

fn load_thumbnail(path: &Path) -> Option<egui::ColorImage> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() > MAX_SOURCE_BYTES {
        return None;
    }
    // Cache em disco primeiro (PNG pequeno, abre rápido).
    let cache = cache_file(path);
    if let Some(cache) = &cache {
        if let Ok(img) = image::open(cache) {
            return Some(to_color_image(img.to_rgba8()));
        }
    }
    let img = image::ImageReader::open(path).ok()?.decode().ok()?;
    let thumb = img.thumbnail(THUMB_SIZE, THUMB_SIZE).to_rgba8();
    if let Some(cache) = &cache {
        if let Some(parent) = cache.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = thumb.save(cache);
    }
    Some(to_color_image(thumb))
}

fn to_color_image(rgba: image::RgbaImage) -> egui::ColorImage {
    let (w, h) = rgba.dimensions();
    egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw())
}

/// Desenha a textura cobrindo o retângulo (corta o excesso, sem distorcer).
pub fn draw_cover(painter: &egui::Painter, rect: egui::Rect, texture: egui::TextureId, tex_size: egui::Vec2) {
    let rect_ratio = rect.width() / rect.height();
    let tex_ratio = tex_size.x / tex_size.y;
    let uv = if tex_ratio > rect_ratio {
        let w = rect_ratio / tex_ratio;
        egui::Rect::from_min_max(
            egui::pos2((1.0 - w) / 2.0, 0.0),
            egui::pos2((1.0 + w) / 2.0, 1.0),
        )
    } else {
        let h = tex_ratio / rect_ratio;
        egui::Rect::from_min_max(
            egui::pos2(0.0, (1.0 - h) / 2.0),
            egui::pos2(1.0, (1.0 + h) / 2.0),
        )
    };
    painter.image(texture, rect, uv, egui::Color32::WHITE);
}
