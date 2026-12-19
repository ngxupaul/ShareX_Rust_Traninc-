//! Lossless in-memory storage for inactive screenshots and their shared undo pixels.
//! Active editing and the render APIs always see a complete Document.
use super::Document;
use image::RgbaImage;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, LazyLock};

type Deferred = LazyLock<Document, Box<dyn FnOnce() -> Document + Send + Sync>>;
type SharedPixels =
    Arc<LazyLock<Arc<RgbaImage>, Box<dyn FnOnce() -> Arc<RgbaImage> + Send + Sync>>>;

#[derive(Clone, Debug)]
pub(super) enum SnapshotImage {
    Live(Arc<RgbaImage>),
    Sleeping(SharedPixels),
}

impl SnapshotImage {
    pub(super) fn restore(self) -> Arc<RgbaImage> {
        match self {
            Self::Live(image) => image,
            Self::Sleeping(shared) => LazyLock::force(&shared).clone(),
        }
    }

    fn shares(&self, image: &Arc<RgbaImage>) -> bool {
        match self {
            Self::Live(old) => Arc::ptr_eq(image, old),
            Self::Sleeping(shared) => {
                LazyLock::get(shared).is_some_and(|old| Arc::ptr_eq(image, old))
            }
        }
    }
}

impl super::Editor {
    /// Preserve the selection, annotations, edit counter and both history stacks.
    /// An undo step from before a crop or resize owns a different bitmap.
    pub fn compact_inactive(&mut self) {
        if self.is_interacting() || self.text_edit.is_some() || self.live_expand_original.is_some()
        {
            return;
        }
        let history = self.history.undo.iter_mut().chain(&mut self.history.redo);
        self.document
            .compact_with(history.map(|step| &mut step.image));
    }
}

enum Pixels {
    Lz4(Vec<u8>),
    // Opaque photos can have essentially random RGB bytes. The alpha
    // channel still costs a quarter of the original buffer.
    Opaque(Vec<u8>),
}

impl Pixels {
    fn pack(rgba: &[u8]) -> Option<Self> {
        let mut bytes = lz4_flex::block::compress(rgba);
        if bytes.len() <= rgba.len() / 2 {
            bytes.shrink_to_fit();
            return Some(Self::Lz4(bytes));
        }
        drop(bytes);
        if !rgba.chunks_exact(4).all(|p| p[3] == 255) {
            return None;
        }
        let mut rgb = vec![0; rgba.len() / 4 * 3];
        for (src, dst) in rgba.chunks_exact(4).zip(rgb.chunks_exact_mut(3)) {
            dst.copy_from_slice(&src[..3]);
        }
        Some(Self::Opaque(rgb))
    }

    fn restore(self, len: usize) -> Vec<u8> {
        match self {
            Self::Lz4(bytes) => {
                lz4_flex::block::decompress(&bytes, len).expect("internally encoded RGBA block")
            }
            Self::Opaque(rgb) => {
                let mut rgba = vec![255; len];
                for (src, dst) in rgb.chunks_exact(3).zip(rgba.chunks_exact_mut(4)) {
                    dst[..3].copy_from_slice(src);
                }
                rgba
            }
        }
    }
}

pub struct EditorDocument(Storage);

enum Storage {
    Live(Document),
    Compact {
        width: u32,
        height: u32,
        document: Deferred,
    },
}

impl EditorDocument {
    pub(super) fn new(image: RgbaImage) -> Self {
        Self(Storage::Live(Document::new(image)))
    }

    /// Metadata and thumbnail checks should not wake inactive tabs.
    pub fn loaded(&self) -> Option<&Document> {
        match &self.0 {
            Storage::Live(doc) => Some(doc),
            Storage::Compact { document, .. } => LazyLock::get(document),
        }
    }

    pub fn width(&self) -> u32 {
        match &self.0 {
            Storage::Compact {
                width, document, ..
            } if LazyLock::get(document).is_none() => *width,
            _ => self.deref().width(),
        }
    }
    pub fn height(&self) -> u32 {
        match &self.0 {
            Storage::Compact {
                height, document, ..
            } if LazyLock::get(document).is_none() => *height,
            _ => self.deref().height(),
        }
    }

    #[cfg(test)]
    fn compact(&mut self) {
        self.compact_with(std::iter::empty());
    }

    fn compact_with<'a>(&mut self, history: impl Iterator<Item = &'a mut SnapshotImage>) {
        let Some(doc) = self.loaded() else { return };
        let pixels = &doc.image;
        let len = pixels.as_raw().len();
        if !(1_048_576..=40_000_000).contains(&len) {
            return;
        }
        // Normalize aliases left by a prior wake-up before counting. An external
        // owner (e.g. a save worker) would otherwise keep the old buffer live.
        let mut aliases: Vec<_> = history.filter(|s| s.shares(pixels)).collect();
        for image in &mut aliases {
            if matches!(image, SnapshotImage::Sleeping(_)) {
                **image = SnapshotImage::Live(pixels.clone());
            }
        }
        if Arc::strong_count(pixels) != aliases.len() + 1 {
            return;
        }
        let (width, height) = pixels.dimensions();
        let Some(bytes) = Pixels::pack(pixels.as_raw()) else {
            return;
        };
        // The block is private, never persisted or read from a file. LazyLock
        // drops the captured bytes once the image is materialized.
        let shared: SharedPixels = Arc::new(LazyLock::new(Box::new(move || {
            let raw = bytes.restore(len);
            Arc::new(RgbaImage::from_raw(width, height, raw).expect("original RGBA dimensions"))
        })));
        for image in aliases {
            *image = SnapshotImage::Sleeping(shared.clone());
        }
        let board = self.board;
        let annotations = std::mem::take(&mut self.annotations);
        let document: Deferred = LazyLock::new(Box::new(move || Document {
            image: LazyLock::force(&shared).clone(),
            annotations,
            board,
        }));
        self.0 = Storage::Compact {
            width,
            height,
            document,
        };
    }
}

impl Deref for EditorDocument {
    type Target = Document;
    fn deref(&self) -> &Self::Target {
        match &self.0 {
            Storage::Live(doc) => doc,
            Storage::Compact { document, .. } => LazyLock::force(document),
        }
    }
}

impl DerefMut for EditorDocument {
    fn deref_mut(&mut self) -> &mut Self::Target {
        match &mut self.0 {
            Storage::Live(doc) => doc,
            Storage::Compact { document, .. } => LazyLock::force_mut(document),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn noisy_photos_use_three_bytes_per_pixel_only_when_fully_opaque() {
        let mut seed = 123456789u32;
        let mut image = RgbaImage::from_fn(769, 521, |_, _| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let [r, g, b, _] = seed.to_le_bytes();
            image::Rgba([r, g, b, 255])
        });
        let mut doc = EditorDocument::new(image.clone());
        doc.compact();
        assert!(doc.loaded().is_none());
        assert_eq!(*doc.image, image);
        let Some(Pixels::Opaque(rgb)) = Pixels::pack(image.as_raw()) else {
            panic!("expected RGB")
        };
        assert_eq!(rgb.len(), 769 * 521 * 3);
        image[(768, 520)][3] = 254;
        assert!(Pixels::pack(image.as_raw()).is_none());
    }

    #[test]
    fn metadata_stays_cold_and_mutations_survive_switches() {
        let original = RgbaImage::from_fn(900, 520, |x, y| image::Rgba([x as u8, 1, 2, y as u8]));
        let mut doc = EditorDocument::new(original.clone());
        let saved = doc.image.clone();
        doc.compact();
        assert!(doc.loaded().is_some());
        drop(saved);
        doc.compact();
        assert_eq!((doc.width(), doc.height()), (900, 520));
        assert!(doc.loaded().is_none());
        assert_eq!(*doc.image, original);
        doc.compact();
        doc.image = Arc::new(RgbaImage::new(700, 480));
        assert_eq!((doc.width(), doc.height()), (700, 480));
        doc.compact();
        assert!(doc.loaded().is_none());
        assert_eq!(doc.image.dimensions(), (700, 480));
    }
}
