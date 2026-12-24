//! Wave 2 P1-2: Grouped image attachments — composer draft strip, multi-image
//! grid layout rules, and Lightbox preview state.

use robroz_contract::{
    is_allowed_image_mime, ImageAttachment, IMAGE_ATTACHMENTS_PER_MESSAGE_MAX,
    IMAGE_ATTACHMENT_MAX_BYTES,
};

use crate::i18n::Key;

pub fn add_images() -> &'static str {
    Key::ImageAdd.as_str()
}
pub fn load_failed() -> &'static str {
    Key::ImageLoadFailed.as_str()
}
pub fn prev_label() -> &'static str {
    Key::ImagePrev.as_str()
}
pub fn next_label() -> &'static str {
    Key::ImageNext.as_str()
}

pub fn format_selected_count(count: usize) -> String {
    Key::ImageSelectedCount.fill(&[&count, &IMAGE_ATTACHMENTS_PER_MESSAGE_MAX])
}

pub fn format_limit_exceeded() -> String {
    Key::ImageLimitExceeded.fill(&[&IMAGE_ATTACHMENTS_PER_MESSAGE_MAX])
}

/// One uploaded image staged in the composer draft strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftImage {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub size_bytes: usize,
    pub preview_bytes: Option<Vec<u8>>,
}

/// Per-conversation composer image attachment strip state (max 9 images).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComposerImages {
    pub items: Vec<DraftImage>,
    pub uploading: bool,
    pub error: Option<String>,
}

impl ComposerImages {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn ids(&self) -> Vec<String> {
        self.items.iter().map(|i| i.id.clone()).collect()
    }

    /// Compact right-side mono counter (`N/9`).
    pub fn counter_label(&self) -> String {
        format!("{}/{}", self.items.len(), IMAGE_ATTACHMENTS_PER_MESSAGE_MAX)
    }

    /// Validate before uploading a raw file; never clears already-selected images on error.
    pub fn validate_candidate(&mut self, mime: &str, size_bytes: usize) -> Result<(), String> {
        if self.items.len() >= IMAGE_ATTACHMENTS_PER_MESSAGE_MAX {
            let msg = format_limit_exceeded();
            self.error = Some(msg.clone());
            return Err(msg);
        }
        if !is_allowed_image_mime(mime) {
            let msg = Key::HostUnsupportedImageType.as_str().to_string();
            self.error = Some(msg.clone());
            return Err(msg);
        }
        if size_bytes > IMAGE_ATTACHMENT_MAX_BYTES {
            let msg = Key::HostImageTooLarge.as_str().to_string();
            self.error = Some(msg.clone());
            return Err(msg);
        }
        self.error = None;
        Ok(())
    }

    /// Stage an already-uploaded attachment; rejects >9 without clearing existing items.
    pub fn push(&mut self, img: DraftImage) -> Result<(), String> {
        if self.items.len() >= IMAGE_ATTACHMENTS_PER_MESSAGE_MAX {
            let msg = format_limit_exceeded();
            self.error = Some(msg.clone());
            return Err(msg);
        }
        self.items.push(img);
        self.error = None;
        Ok(())
    }

    pub fn remove(&mut self, id: &str) {
        self.items.retain(|i| i.id != id);
        if self.items.len() < IMAGE_ATTACHMENTS_PER_MESSAGE_MAX {
            self.error = None;
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.uploading = false;
        self.error = None;
    }
}

/// Multi-image grid layout variant per UI spec:
/// - 1: single image, aspect-ratio preserved up to 320×360px
/// - 2: 2-column 1:1
/// - 3: left 2/3 large spanning 2 rows + right 2 stacked (narrow degrades to 3-col 1:1)
/// - 4: 2×2 1:1
/// - 5..=9: 3-column 1:1 (>9 shows `+N` white semibold overlay on tile 9)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GridLayout {
    Single,
    TwoCol,
    ThreeAsymmetric,
    TwoByTwo,
    ThreeColGrid { visible: usize, overflow: usize },
}

pub fn grid_layout(count: usize, narrow: bool) -> GridLayout {
    match count {
        0 | 1 => GridLayout::Single,
        2 => GridLayout::TwoCol,
        3 if !narrow => GridLayout::ThreeAsymmetric,
        3 => GridLayout::ThreeColGrid {
            visible: 3,
            overflow: 0,
        },
        4 => GridLayout::TwoByTwo,
        5..=9 => GridLayout::ThreeColGrid {
            visible: count,
            overflow: 0,
        },
        n => GridLayout::ThreeColGrid {
            visible: 9,
            overflow: n - 9,
        },
    }
}

/// Lightbox modal state for full-size image group preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageLightbox {
    pub images: Vec<ImageAttachment>,
    pub index: usize,
}

impl ImageLightbox {
    pub fn open(images: Vec<ImageAttachment>, index: usize) -> Option<Self> {
        if images.is_empty() {
            return None;
        }
        let clamped = index.min(images.len() - 1);
        Some(Self {
            images,
            index: clamped,
        })
    }

    pub fn current(&self) -> Option<&ImageAttachment> {
        self.images.get(self.index)
    }

    pub fn has_prev(&self) -> bool {
        self.index > 0
    }

    pub fn has_next(&self) -> bool {
        self.index + 1 < self.images.len()
    }

    pub fn prev(&mut self) {
        if self.has_prev() {
            self.index -= 1;
        }
    }

    pub fn next(&mut self) {
        if self.has_next() {
            self.index += 1;
        }
    }

    /// Top bar mono counter: `current/total` (1-indexed).
    pub fn counter_label(&self) -> String {
        format!("{}/{}", self.index + 1, self.images.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_draft(n: usize) -> DraftImage {
        DraftImage {
            id: format!("img-{n}"),
            name: format!("pic-{n}.png"),
            mime: "image/png".into(),
            size_bytes: 1024,
            preview_bytes: None,
        }
    }

    fn sample_attachment(n: usize) -> ImageAttachment {
        ImageAttachment {
            id: format!("att-{n}"),
            url: format!("/api/groups/g-1/attachments/images/att-{n}"),
            mime: "image/png".into(),
            size_bytes: 2048,
            width: Some(800),
            height: Some(600),
            alt: None,
            sha256: "deadbeef".into(),
        }
    }

    #[test]
    fn composer_images_enforces_limit_without_clearing_existing() {
        let mut strip = ComposerImages::default();
        for i in 0..IMAGE_ATTACHMENTS_PER_MESSAGE_MAX {
            assert!(strip.push(sample_draft(i)).is_ok());
        }
        assert_eq!(strip.counter_label(), "9/9");
        // 10th fails without clearing the 9 selected images
        assert!(strip.push(sample_draft(9)).is_err());
        assert_eq!(strip.items.len(), 9);
        assert!(strip.error.is_some());

        // Removing one clears the limit error
        strip.remove("img-0");
        assert_eq!(strip.items.len(), 8);
        assert_eq!(strip.counter_label(), "8/9");
        assert!(strip.error.is_none());
    }

    #[test]
    fn validate_candidate_rejects_bad_mime_and_oversize() {
        let mut strip = ComposerImages::default();
        assert!(strip.validate_candidate("image/svg+xml", 500).is_err());
        assert!(strip
            .validate_candidate("image/png", IMAGE_ATTACHMENT_MAX_BYTES + 1)
            .is_err());
        assert!(strip.validate_candidate("image/webp", 1024).is_ok());
    }

    #[test]
    fn grid_layout_covers_all_counts_wide_and_narrow() {
        assert_eq!(grid_layout(1, false), GridLayout::Single);
        assert_eq!(grid_layout(2, false), GridLayout::TwoCol);
        assert_eq!(grid_layout(3, false), GridLayout::ThreeAsymmetric);
        assert_eq!(
            grid_layout(3, true),
            GridLayout::ThreeColGrid {
                visible: 3,
                overflow: 0
            }
        );
        assert_eq!(grid_layout(4, false), GridLayout::TwoByTwo);
        assert_eq!(
            grid_layout(7, false),
            GridLayout::ThreeColGrid {
                visible: 7,
                overflow: 0
            }
        );
        assert_eq!(
            grid_layout(12, false),
            GridLayout::ThreeColGrid {
                visible: 9,
                overflow: 3
            }
        );
    }

    #[test]
    fn lightbox_navigation_clamps_and_formats_counter() {
        let imgs = vec![
            sample_attachment(1),
            sample_attachment(2),
            sample_attachment(3),
        ];
        let mut lb = ImageLightbox::open(imgs, 1).expect("lightbox");
        assert_eq!(lb.counter_label(), "2/3");
        assert!(lb.has_prev());
        assert!(lb.has_next());
        lb.prev();
        assert_eq!(lb.counter_label(), "1/3");
        assert!(!lb.has_prev());
        lb.prev();
        assert_eq!(lb.index, 0);
        lb.next();
        lb.next();
        assert_eq!(lb.counter_label(), "3/3");
        assert!(!lb.has_next());
        lb.next();
        assert_eq!(lb.index, 2);
    }
}
