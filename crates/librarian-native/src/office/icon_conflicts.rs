//! Deterministic detection of incompatible image descriptions within a table column.
//!
//! When visually identical (or re-encoded) artwork in the same table column is
//! assigned incompatible labels and one of those labels also belongs to visually
//! distinct artwork in that column, Librarian flags the table for review without
//! modifying or guessing the intended text.

use base64::Engine;
use image::{DynamicImage, imageops::FilterType};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    path::{Component, Path, PathBuf},
};

const THUMB_SIDE: u32 = 16;
const THUMB_BYTES: usize = (THUMB_SIDE * THUMB_SIDE * 3) as usize;
const MAX_LOCAL_IMAGE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_DATA_URI_BYTES: usize = 4 * 1024 * 1024;
const MAX_ASPECT_DRIFT: f32 = 0.15;
const MAX_THUMB_MAE_SUM: u64 = 6 * THUMB_BYTES as u64;
const MAX_THUMB_CHANNEL_DIFF: u8 = 32;

/// Canonical visual fingerprint independent of filename, container, or alpha layout.
#[derive(Clone, Debug)]
pub(crate) struct ImageFingerprint {
    exact_hash: [u8; 32],
    aspect: f32,
    thumb: Box<[u8; THUMB_BYTES]>,
}

impl ImageFingerprint {
    pub(crate) fn from_image(img: &DynamicImage) -> Option<Self> {
        let (w, h) = (img.width(), img.height());
        if w == 0 || h == 0 {
            return None;
        }
        let rgb = flatten_to_rgb(img);
        let mut hasher = blake3::Hasher::new();
        hasher.update(&w.to_le_bytes());
        hasher.update(&h.to_le_bytes());
        hasher.update(rgb.as_raw());
        let exact_hash = *hasher.finalize().as_bytes();

        let small = DynamicImage::ImageRgb8(rgb)
            .resize_exact(THUMB_SIDE, THUMB_SIDE, FilterType::Triangle)
            .to_rgb8();
        let mut thumb = Box::new([0u8; THUMB_BYTES]);
        thumb.copy_from_slice(small.as_raw());

        Some(Self {
            exact_hash,
            aspect: w as f32 / h as f32,
            thumb,
        })
    }

    pub(crate) fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let img = image::load_from_memory(bytes).ok()?;
        Self::from_image(&img)
    }

    pub(crate) fn visually_equivalent(&self, other: &Self) -> bool {
        if self.exact_hash == other.exact_hash {
            return true;
        }
        let ratio = self.aspect / other.aspect.max(f32::EPSILON);
        if (ratio - 1.0).abs() > MAX_ASPECT_DRIFT {
            return false;
        }
        let mut sum_abs = 0u64;
        for (&a, &b) in self.thumb.iter().zip(other.thumb.iter()) {
            let diff = a.abs_diff(b);
            if diff > MAX_THUMB_CHANNEL_DIFF {
                return false;
            }
            sum_abs += u64::from(diff);
        }
        sum_abs <= MAX_THUMB_MAE_SUM
    }
}

fn flatten_to_rgb(image: &DynamicImage) -> image::RgbImage {
    if !image.color().has_alpha() {
        return image.to_rgb8();
    }
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut rgb = image::RgbImage::new(w, h);
    for (dst, src) in rgb.pixels_mut().zip(rgba.pixels()) {
        let [r, g, b, a] = src.0;
        let alpha = u32::from(a);
        let inv = 255 - alpha;
        dst.0 = [
            ((u32::from(r) * alpha + 255 * inv) / 255) as u8,
            ((u32::from(g) * alpha + 255 * inv) / 255) as u8,
            ((u32::from(b) * alpha + 255 * inv) / 255) as u8,
        ];
    }
    rgb
}

/// Decode an inline `data:image/...;base64,...` URI without network or filesystem I/O.
pub(crate) fn fingerprint_data_uri(src: &str) -> Option<ImageFingerprint> {
    let rest = src.trim().strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    let meta_lower = meta.to_ascii_lowercase();
    if !meta_lower.starts_with("image/") || !meta_lower.contains(";base64") {
        return None;
    }
    // Reject SVG (vector XML, not raster) and oversized inline payloads.
    if meta_lower.starts_with("image/svg") || payload.len() > (MAX_DATA_URI_BYTES * 4) / 3 + 16 {
        return None;
    }
    let cleaned: String = payload
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(cleaned)
        .ok()?;
    if decoded.len() > MAX_DATA_URI_BYTES {
        return None;
    }
    ImageFingerprint::from_bytes(&decoded)
}

/// Resolve a safe relative HTML `src` inside `base_dir` (never traversing upward or fetching URLs).
pub(crate) fn fingerprint_html_src(
    base_dir: Option<&Path>,
    src: &str,
    cache: &mut HashMap<String, Option<ImageFingerprint>>,
) -> Option<ImageFingerprint> {
    let key = src.trim();
    if key.is_empty() {
        return None;
    }
    if let Some(cached) = cache.get(key) {
        return cached.clone();
    }
    let fp = if key.starts_with("data:") {
        fingerprint_data_uri(key)
    } else if let Some(dir) = base_dir {
        fingerprint_local_relative(dir, key)
    } else {
        None
    };
    cache.insert(key.to_owned(), fp.clone());
    fp
}

fn fingerprint_local_relative(base_dir: &Path, src: &str) -> Option<ImageFingerprint> {
    let clean = src.split(['?', '#']).next().unwrap_or(src);
    if clean.is_empty()
        || clean.contains([':', '\\'])
        || !Path::new(clean)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return None;
    }
    let root: PathBuf = base_dir.canonicalize().ok()?;
    let path = root.join(clean).canonicalize().ok()?;
    if !path.starts_with(&root) || !path.is_file() {
        return None;
    }
    let meta = std::fs::metadata(&path).ok()?;
    if meta.len() == 0 || meta.len() > MAX_LOCAL_IMAGE_BYTES {
        return None;
    }
    let img = image::open(path).ok()?;
    ImageFingerprint::from_image(&img)
}

/// Normalize a label for semantic equivalence while ignoring trivial case/whitespace/punctuation drift.
pub(crate) fn normalize_label(label: &str) -> String {
    let collapsed = label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    collapsed
        .trim_end_matches(['.', ',', ';', ':', '!', '?'])
        .trim()
        .to_owned()
}

/// One described image observed in a non-header table cell.
#[derive(Clone, Debug)]
pub(crate) struct TableIconEntry {
    pub row: u32,
    pub col: u32,
    pub label: String,
    pub fingerprint: ImageFingerprint,
}

/// Analyze all described icon entries in a single table and return review findings.
///
/// A finding is emitted only when:
///   1. A visual artwork class carries at least two distinct normalized labels
///      within the same column, AND
///   2. At least one of those labels is also assigned to a visually distinct
///      artwork class in the same column.
///
/// This distinguishes genuine state-code contradictions (e.g. identical artwork
/// labelled both "Failed" and "Operational" while different artwork is also
/// labelled "Operational") from legitimate reuse such as a single generic
/// placeholder avatar, a single generic advisory icon beside unique messages,
/// mixed real photos + shared default avatar, or case/punctuation variants.
pub(crate) fn detect_table_conflicts(
    entries: &[TableIconEntry],
    column_headers: &BTreeMap<u32, String>,
) -> Vec<String> {
    let mut by_col: BTreeMap<u32, Vec<&TableIconEntry>> = BTreeMap::new();
    for entry in entries {
        if !normalize_label(&entry.label).is_empty() {
            by_col.entry(entry.col).or_default().push(entry);
        }
    }

    let mut findings = Vec::new();
    for (col, items) in by_col {
        if items.len() < 3 {
            continue;
        }
        // Cluster visually equivalent icons in this column.
        let mut prototypes: Vec<&ImageFingerprint> = Vec::new();
        let mut class_labels: Vec<BTreeMap<String, (String, Vec<u32>)>> = Vec::new();
        for item in &items {
            let norm = normalize_label(&item.label);
            let class_idx = match prototypes
                .iter()
                .position(|proto| proto.visually_equivalent(&item.fingerprint))
            {
                Some(idx) => idx,
                None => {
                    prototypes.push(&item.fingerprint);
                    class_labels.push(BTreeMap::new());
                    prototypes.len() - 1
                }
            };
            let slot = class_labels[class_idx]
                .entry(norm)
                .or_insert_with(|| (item.label.trim().to_owned(), Vec::new()));
            slot.1.push(item.row + 1);
        }

        if prototypes.len() < 2 {
            continue;
        }

        // Map each normalized label to all visual classes where it appears.
        let mut label_classes: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
        for (cid, labels) in class_labels.iter().enumerate() {
            for norm in labels.keys() {
                label_classes.entry(norm.clone()).or_default().insert(cid);
            }
        }

        for (cid, labels) in class_labels.iter().enumerate() {
            if labels.len() < 2 {
                continue;
            }
            let shared: Vec<(&String, &(String, Vec<u32>))> = labels
                .iter()
                .filter(|(norm, _)| label_classes.get(*norm).is_some_and(|set| set.len() >= 2))
                .collect();
            if shared.is_empty() {
                continue;
            }
            let (shared_norm, (shared_raw, _)) = shared[0];
            let other_cid = *label_classes[shared_norm]
                .iter()
                .find(|&&other| other != cid)
                .unwrap();
            let other_rows = &class_labels[other_cid][shared_norm].1;

            let mut parts: Vec<String> = labels
                .values()
                .map(|(raw, rows)| {
                    let row_list = rows
                        .iter()
                        .map(|r| format!("row {r}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("\"{raw}\" ({row_list})")
                })
                .collect();
            parts.sort();

            let col_desc = match column_headers.get(&col).filter(|h| !h.trim().is_empty()) {
                Some(header) => format!("column {} ({})", col + 1, header.trim()),
                None => format!("column {}", col + 1),
            };
            let other_row_list = other_rows
                .iter()
                .map(|r| format!("row {r}"))
                .collect::<Vec<_>>()
                .join(", ");
            findings.push(format!(
                "Conflicting image descriptions in table {col_desc}: visually matching artwork carries incompatible labels [{}] while \"{shared_raw}\" also appears with visually different artwork ({other_row_list}); verify artwork and text against the source",
                parts.join(", ")
            ));
            break;
        }
    }
    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};
    use std::io::Cursor;

    fn solid_rgb(r: u8, g: u8, b: u8) -> DynamicImage {
        DynamicImage::ImageRgb8(ImageBuffer::from_pixel(16, 16, Rgb([r, g, b])))
    }

    fn jpeg_roundtrip(img: &DynamicImage) -> ImageFingerprint {
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Jpeg).unwrap();
        ImageFingerprint::from_bytes(&buf.into_inner()).unwrap()
    }

    #[test]
    fn detects_blinded_contradictory_lamp_across_png_and_jpeg() {
        let red_png = ImageFingerprint::from_image(&solid_rgb(220, 30, 30)).unwrap();
        let green_png = ImageFingerprint::from_image(&solid_rgb(30, 180, 60)).unwrap();
        let red_jpg = jpeg_roundtrip(&solid_rgb(220, 30, 30));

        assert!(red_png.visually_equivalent(&red_jpg));
        assert!(!red_png.visually_equivalent(&green_png));

        let entries = vec![
            TableIconEntry {
                row: 1,
                col: 1,
                label: "Failed".into(),
                fingerprint: red_png,
            },
            TableIconEntry {
                row: 2,
                col: 1,
                label: "Operational".into(),
                fingerprint: green_png,
            },
            TableIconEntry {
                row: 3,
                col: 1,
                label: "Operational".into(),
                fingerprint: red_jpg,
            },
        ];
        let mut headers = BTreeMap::new();
        headers.insert(1, "Status".into());
        let findings = detect_table_conflicts(&entries, &headers);
        assert_eq!(findings.len(), 1, "expected 1 conflict: {findings:?}");
        assert!(findings[0].contains("Conflicting image descriptions"));
        assert!(findings[0].contains("column 2 (Status)"));
        assert!(findings[0].contains("verify artwork and text against the source"));
    }

    #[test]
    fn zero_false_positives_on_legitimate_reuse_controls() {
        let avatar = ImageFingerprint::from_image(&solid_rgb(120, 130, 150)).unwrap();
        let photo_a = ImageFingerprint::from_image(&solid_rgb(200, 160, 120)).unwrap();
        let photo_b = ImageFingerprint::from_image(&solid_rgb(60, 90, 140)).unwrap();

        // 1. Single generic placeholder avatar beside unique names
        let single_avatar = vec![
            TableIconEntry {
                row: 1,
                col: 0,
                label: "Alice Chen".into(),
                fingerprint: avatar.clone(),
            },
            TableIconEntry {
                row: 2,
                col: 0,
                label: "Bob Rivera".into(),
                fingerprint: avatar.clone(),
            },
            TableIconEntry {
                row: 3,
                col: 0,
                label: "Carol Okafor".into(),
                fingerprint: avatar.clone(),
            },
        ];
        assert!(detect_table_conflicts(&single_avatar, &BTreeMap::new()).is_empty());

        // 2. Mixed real portraits + shared default avatar (no cross-class label collision)
        let mixed_directory = vec![
            TableIconEntry {
                row: 1,
                col: 0,
                label: "Alice Chen".into(),
                fingerprint: photo_a,
            },
            TableIconEntry {
                row: 2,
                col: 0,
                label: "Bob Rivera".into(),
                fingerprint: photo_b,
            },
            TableIconEntry {
                row: 3,
                col: 0,
                label: "Carol Okafor".into(),
                fingerprint: avatar.clone(),
            },
            TableIconEntry {
                row: 4,
                col: 0,
                label: "Dave Patel".into(),
                fingerprint: avatar,
            },
        ];
        assert!(detect_table_conflicts(&mixed_directory, &BTreeMap::new()).is_empty());

        // 3. Case/punctuation variants on consistent status lamps
        let red = ImageFingerprint::from_image(&solid_rgb(220, 30, 30)).unwrap();
        let green = ImageFingerprint::from_image(&solid_rgb(30, 180, 60)).unwrap();
        let variants = vec![
            TableIconEntry {
                row: 1,
                col: 1,
                label: "Failed".into(),
                fingerprint: red.clone(),
            },
            TableIconEntry {
                row: 2,
                col: 1,
                label: "Operational".into(),
                fingerprint: green.clone(),
            },
            TableIconEntry {
                row: 3,
                col: 1,
                label: "failed.".into(),
                fingerprint: red,
            },
            TableIconEntry {
                row: 4,
                col: 1,
                label: "Operational ".into(),
                fingerprint: green,
            },
        ];
        assert!(detect_table_conflicts(&variants, &BTreeMap::new()).is_empty());
    }
}
