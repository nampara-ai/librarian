use anyhow::{Context, Result, ensure};
use image::{DynamicImage, RgbImage, imageops::FilterType};
use librarian_core::layout::{
    ModelRegion, PageInput, Rect, RegionKind, ShapeCell, TableShape, table_extent,
};
use ndarray::ArrayView5;
use ort::{
    environment::Environment,
    session::Session,
    value::{DynValue, Tensor},
};
use std::path::{Path, PathBuf};

mod decoder;
mod markup;
mod placing;
mod verified;
pub(crate) use verified::checked_readings;
pub use verified::replay_table_reading;
mod slices;
pub(crate) mod transcripts;
mod weights;
use decoder::{Decoder, HEADS, LAYERS, MAX_TAGS, Progress, SPAN, WIDTH};

const LAYOUT_SIDE: u32 = 640;
const TABLE_SIDE: u32 = 448;
const MEMORY: usize = 784;
const CELLS: usize = 16;
const FIRST_REACH: usize = 4;
const LAST_REACH: usize = 48;
const MIN_SCORE: f32 = 0.5;
const MEAN: [f32; 3] = [0.942_478_5, 0.942_546_7, 0.942_926_1];
const SPREAD: [f32; 3] = [0.179_109_56, 0.179_404_03, 0.179_316_63];

const KINDS: [RegionKind; 17] = [
    RegionKind::Caption,
    RegionKind::Footnote,
    RegionKind::Formula,
    RegionKind::ListItem,
    RegionKind::PageFooter,
    RegionKind::PageHeader,
    RegionKind::Picture,
    RegionKind::SectionHeader,
    RegionKind::Table,
    RegionKind::Text,
    RegionKind::Title,
    RegionKind::DocumentIndex,
    RegionKind::Code,
    RegionKind::CheckboxSelected,
    RegionKind::CheckboxUnselected,
    RegionKind::Form,
    RegionKind::KeyValueRegion,
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tag {
    Empty,
    Full,
    Left,
    Up,
    Cross,
    Line,
    ColumnHeader,
    RowHeader,
    Section,
}

const START: usize = 2;
const END: usize = 3;

impl Tag {
    fn from_index(index: usize) -> Option<Self> {
        Some(match index {
            4 => Tag::Empty,
            5 => Tag::Full,
            6 => Tag::Left,
            7 => Tag::Up,
            8 => Tag::Cross,
            9 => Tag::Line,
            10 => Tag::ColumnHeader,
            11 => Tag::RowHeader,
            12 => Tag::Section,
            _ => return None,
        })
    }
    fn index(self) -> usize {
        match self {
            Tag::Empty => 4,
            Tag::Full => 5,
            Tag::Left => 6,
            Tag::Up => 7,
            Tag::Cross => 8,
            Tag::Line => 9,
            Tag::ColumnHeader => 10,
            Tag::RowHeader => 11,
            Tag::Section => 12,
        }
    }
    fn opens_cell(self) -> bool {
        matches!(
            self,
            Tag::Empty | Tag::Full | Tag::ColumnHeader | Tag::RowHeader | Tag::Section
        )
    }
}

pub struct Structure {
    layout: Session,
    tables: Option<TableSessions>,
    engines: PathBuf,
    threads: usize,
    environment: Environment,
}

struct TableSessions {
    encoder: Session,
    decoder: Decoder,
    boxes: Session,
}

fn memory(value: &DynValue) -> Result<ArrayView5<'_, f32>> {
    let (shape, values) = value.try_extract_tensor::<f32>()?;
    let sizes: Vec<usize> = shape
        .iter()
        .map(|n| usize::try_from(*n))
        .collect::<Result<_, _>>()?;
    ensure!(
        matches!(sizes[..], [LAYERS, 1, HEADS, MEMORY, SPAN]),
        "Unexpected table model memory"
    );
    Ok(ArrayView5::from_shape(
        (LAYERS, 1, HEADS, MEMORY, SPAN),
        values,
    )?)
}

fn foresee(history: &[usize], reach: usize) -> Vec<usize> {
    let length = history.len();
    let Some(from) = (1..length).max_by_key(|&from| {
        let shared = history[..from]
            .iter()
            .rev()
            .zip(history.iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        (shared, from)
    }) else {
        return Vec::new();
    };
    let mut seen = history.to_vec();
    for step in 0..reach {
        seen.push(seen[from + step]);
    }
    seen.split_off(length)
}

fn written_out(table: &ModelRegion, surer: &[ModelRegion]) -> bool {
    use RegionKind::*;
    let mut area = 0.0;
    let mut trust = 0.0;
    let within = surer.iter().filter(|r| {
        matches!(r.kind, Text | ListItem | SectionHeader | Footnote | Code)
            && r.bbox.intersection_area(&table.bbox) > 0.8 * r.bbox.area()
    });
    for region in within {
        area += region.bbox.area();
        trust += region.score * region.bbox.area();
    }
    area >= 0.6 * table.bbox.area() && trust >= 0.9 * area && trust >= (table.score + 0.3) * area
}

fn open_session(environment: &Environment, path: &Path, threads: usize) -> Result<Session> {
    // Layout, tables and OCR share one worker. Do not retain a peak
    // activation arena for each model.
    Ok(Session::builder(environment)?
        .with_execution_providers([ort::ep::CPU::default()
            .with_arena_allocator(false)
            .build()
            .error_on_failure()])
        .map_err(|e| anyhow::anyhow!(e.to_string()))?
        .with_intra_threads(threads)
        .map_err(|e| anyhow::anyhow!(e.to_string()))?
        .with_config_entry("session.x64quantprecision", "1")
        .map_err(|e| anyhow::anyhow!(e.to_string()))?
        .commit_from_file(path)?)
}

impl Structure {
    /// Onboarding exercises every installed model, even without a document.
    pub fn load(engines: &Path, threads: usize) -> Result<Self> {
        let mut reader = Self::for_pages(engines, threads)?;
        reader.tables()?;
        Ok(reader)
    }

    /// Keep the complete manifest and file checks on the startup path.
    /// Only building the three table runtimes waits for a table crop.
    pub(crate) fn for_pages(engines: &Path, threads: usize) -> Result<Self> {
        let environment = crate::inference::environment(engines)?;
        let threads = threads.clamp(1, 8);
        let path = crate::assets::locate(engines, "layout", "model.onnx")?;
        for folder in ["table-encoder", "table-decoder", "table-boxes"] {
            crate::assets::locate(engines, folder, "model.onnx")?;
        }
        Ok(Self {
            layout: open_session(&environment, &path, threads)?,
            tables: None,
            engines: engines.to_owned(),
            threads,
            environment,
        })
    }

    fn tables(&mut self) -> Result<&mut TableSessions> {
        if let Some(ref mut ready) = self.tables {
            return Ok(ready);
        }
        // Recheck each file at first use. Install only a complete set
        // and propagate failures rather than returning a partial table.
        let model = |folder: &str| crate::assets::locate(&self.engines, folder, "model.onnx");
        let sessions = TableSessions {
            encoder: open_session(&self.environment, &model("table-encoder")?, self.threads)?,
            decoder: Decoder::read(&std::fs::read(model("table-decoder")?)?)?,
            boxes: open_session(&self.environment, &model("table-boxes")?, self.threads)?,
        };
        Ok(self.tables.insert(sessions))
    }

    pub fn read(
        &mut self,
        image: &DynamicImage,
        page: &mut PageInput,
        measured: &[Rect],
    ) -> Result<()> {
        let rgb = image.to_rgb8();
        let (width, height) = (page.width, page.height);
        page.regions = Some(self.regions(&rgb, width, height)?);
        let mut regions = page.regions.clone().unwrap_or_default();
        for bbox in measured {
            let known = regions.iter().any(|r| {
                r.tabular() && r.bbox.intersection_area(bbox) > 0.3 * r.bbox.area().min(bbox.area())
            });
            let table = ModelRegion {
                kind: RegionKind::Table,
                bbox: *bbox,
                score: MIN_SCORE,
                table: None,
            };
            if !known && !written_out(&table, &regions) {
                regions.push(table);
            }
        }
        for index in 0..regions.len() {
            if regions[index].tabular() {
                let others: Vec<Rect> = regions
                    .iter()
                    .enumerate()
                    .filter(|(i, r)| *i != index && r.tabular())
                    .map(|(_, r)| r.bbox)
                    .collect();
                regions[index].bbox = table_extent(page, regions[index].bbox, &others);
            }
        }
        let mut regions: Vec<ModelRegion> = regions
            .into_iter()
            .flat_map(|region| {
                let parts = if region.tabular() {
                    slices::abreast(page, region.bbox)
                } else {
                    vec![region.bbox]
                };
                parts.into_iter().map(move |bbox| ModelRegion {
                    bbox,
                    ..region.clone()
                })
            })
            .collect();
        let (sx, sy) = (rgb.width() as f32 / width, rgb.height() as f32 / height);
        let crop = |b: Rect| {
            let (x, y) = ((b.x * sx) as u32, (b.y * sy) as u32);
            let (w, h) = (
                ((b.right() * sx) as u32).min(rgb.width()).saturating_sub(x),
                ((b.bottom() * sy) as u32)
                    .min(rgb.height())
                    .saturating_sub(y),
            );
            (w >= 8 && h >= 8).then(|| image::imageops::crop_imm(&rgb, x, y, w, h).to_image())
        };
        for region in regions.iter_mut().filter(|r| r.tabular()) {
            let mut parts = slices::cut(page, region.bbox);
            if parts.len() > 1
                && let Some(crop) = crop(region.bbox)
                && let Some(shape) = self.shape(&crop, region.bbox, slices::ROWS)?
            {
                region.table = Some(shape);
                continue;
            }
            let mut shapes = Vec::new();
            for part in parts.drain(..) {
                let shape = match crop(part) {
                    Some(crop) => self.shape(&crop, part, MAX_TAGS)?,
                    None => None,
                };
                shapes.push(shape);
            }
            let shapes: Option<Vec<TableShape>> = shapes.into_iter().collect();
            region.table = shapes.and_then(slices::stitch);
        }
        page.regions = Some(regions);
        Ok(())
    }

    fn regions(&mut self, page: &RgbImage, width: f32, height: f32) -> Result<Vec<ModelRegion>> {
        let side = LAYOUT_SIDE as usize;
        let resized = image::imageops::resize(page, LAYOUT_SIDE, LAYOUT_SIDE, FilterType::Triangle);
        let mut pixels = vec![0u8; 3 * side * side];
        for (i, pixel) in resized.pixels().enumerate() {
            for c in 0..3 {
                pixels[c * side * side + i] = pixel[c];
            }
        }
        crate::parse::usage::record("layout");
        let output = self.layout.run(ort::inputs![
            "images" => Tensor::from_array(([1, 3, side, side], pixels))?,
            "orig_target_sizes" => Tensor::from_array(([1usize, 2], vec![1i64, 1]))?,
        ])?;
        let (_, labels) = output["labels"].try_extract_tensor::<i64>()?;
        let (_, boxes) = output["boxes"].try_extract_tensor::<f32>()?;
        let (_, scores) = output["scores"].try_extract_tensor::<f32>()?;
        ensure!(
            labels.len() == scores.len() && boxes.len() == 4 * scores.len(),
            "Unexpected layout model output"
        );
        let sheet = Rect::new(0.0, 0.0, width, height);
        let mut found: Vec<ModelRegion> = labels
            .iter()
            .zip(scores)
            .zip(boxes.chunks_exact(4))
            .filter(|((_, score), _)| **score >= MIN_SCORE)
            .filter_map(|((label, score), b)| {
                let bbox = Rect::from_edges(
                    (b[0] * width).max(sheet.x),
                    (b[1] * height).max(sheet.y),
                    (b[2] * width).min(sheet.right()),
                    (b[3] * height).min(sheet.bottom()),
                );
                (bbox.finite() && bbox.w > 0.0 && bbox.h > 0.0).then_some(ModelRegion {
                    kind: *KINDS.get(usize::try_from(*label).ok()?)?,
                    bbox,
                    score: *score,
                    table: None,
                })
            })
            .collect();
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut kept: Vec<ModelRegion> = Vec::new();
        for region in found {
            let repeated = kept.iter().any(|k| {
                (k.kind == region.kind || (k.tabular() && region.tabular()))
                    && k.bbox.intersection_area(&region.bbox)
                        > 0.7 * k.bbox.area().min(region.bbox.area())
            });
            let outvoted = region.tabular() && written_out(&region, &kept);
            if !repeated && !outvoted {
                kept.push(region);
            }
        }
        kept.sort_by(|a, b| {
            a.bbox
                .y
                .total_cmp(&b.bbox.y)
                .then(a.bbox.x.total_cmp(&b.bbox.x))
        });
        Ok(kept)
    }

    fn shape(
        &mut self,
        crop: &RgbImage,
        area: Rect,
        most_rows: usize,
    ) -> Result<Option<TableShape>> {
        let tables = self
            .tables()
            .context("Cannot initialize local table models for a detected region")?;
        crate::parse::usage::record("table-encoder");
        let encoded = tables.encoder.run(ort::inputs![
            "imgs" => Tensor::from_array(([1, 3, TABLE_SIDE as usize, TABLE_SIDE as usize], table_pixels(crop)))?,
        ])?;
        let keys = memory(&encoded["mem_k"])?;
        let values = memory(&encoded["mem_v"])?;
        let mut progress = Progress::default();
        let mut tags: Vec<Tag> = Vec::new();
        let mut history = vec![START];
        let mut cells = CellStates::default();
        let mut rows = 0;
        let mut reach = FIRST_REACH;
        'reading: while history.len() <= MAX_TAGS {
            let past = history.len() - 1;
            let guesses = foresee(&history, reach.min(MAX_TAGS - history.len()));
            let tried = [&history[past..], &guesses].concat();
            crate::parse::usage::record("table-decoder");
            let states = tables
                .decoder
                .advance(&tried, past, (&keys, &values), &mut progress);
            let choices = tables.decoder.choices(&states);
            let mut agreed = 0;
            for (choice, state) in choices.into_iter().zip(states.rows()) {
                if choice == END {
                    break 'reading;
                }
                let Some(mut tag) = Tag::from_index(choice) else {
                    return Ok(None);
                };
                if tag == Tag::Cross {
                    tag = Tag::Left;
                }
                if tags.last() == Some(&Tag::Up) && tag == Tag::Left {
                    tag = Tag::Full;
                }
                let state = state.to_slice().context("Unexpected table model state")?;
                cells.observe(tag, tags.last().copied(), state);
                tags.push(tag);
                rows += usize::from(tag == Tag::Line);
                if rows > most_rows {
                    return Ok(None);
                }
                history.push(tag.index());
                if guesses.get(agreed) != Some(&tag.index()) {
                    break;
                }
                agreed += 1;
            }
            reach = if agreed == guesses.len() {
                (2 * reach).min(LAST_REACH)
            } else {
                (agreed + 2).max(FIRST_REACH)
            };
        }
        if cells.count == 0 || history.len() > MAX_TAGS {
            return Ok(None);
        }
        let (_, memory) = encoded["bbox_enc"].try_extract_tensor::<f32>()?;
        ensure!(
            memory.len() == MEMORY * WIDTH,
            "Unexpected table model memory"
        );
        let mut boxes = Vec::with_capacity(4 * cells.count);
        for states in cells.states.chunks(CELLS * WIDTH) {
            let count = states.len() / WIDTH;
            crate::parse::usage::record("table-boxes");
            let output = tables.boxes.run(ort::inputs![
                "bbox_enc_flat" => &encoded["bbox_enc"],
                "tag_H" => Tensor::from_array(([count, WIDTH], states.to_vec()))?,
            ])?;
            let (_, found) = output["pred_bboxes"].try_extract_tensor::<f32>()?;
            ensure!(found.len() == 4 * count, "Unexpected table model boxes");
            boxes.extend_from_slice(found);
        }
        Ok(table_shape(&tags, &cells.merged(&boxes, area)))
    }
}

#[derive(Default)]
struct CellStates {
    states: Vec<f32>,
    count: usize,
    spanning: Option<usize>,
    merges: std::collections::BTreeMap<usize, Option<usize>>,
}

impl CellStates {
    fn push(&mut self, hidden: &[f32]) -> usize {
        self.states.extend_from_slice(hidden);
        self.count += 1;
        self.count - 1
    }

    fn observe(&mut self, tag: Tag, previous: Option<Tag>, hidden: &[f32]) {
        let skipped = previous.is_none_or(|t| matches!(t, Tag::Line | Tag::Up));
        if !skipped && (tag.opens_cell() || matches!(tag, Tag::Line | Tag::Up)) {
            let index = self.push(hidden);
            if let Some(first) = self.spanning {
                self.merges.insert(first, Some(index));
            }
        }
        if tag != Tag::Left {
            self.spanning = None;
        } else if self.spanning.is_none() {
            let index = self.push(hidden);
            self.merges.insert(index, None);
            self.spanning = Some(index);
        }
    }

    fn merged(&self, boxes: &[f32], area: Rect) -> Vec<Rect> {
        let place = |i: usize| {
            let b = &boxes[4 * i..4 * i + 4];
            Rect::from_edges(
                area.x + (b[0] - b[2] / 2.0) * area.w,
                area.y + (b[1] - b[3] / 2.0) * area.h,
                area.x + (b[0] + b[2] / 2.0) * area.w,
                area.y + (b[1] + b[3] / 2.0) * area.h,
            )
        };
        let absorbed: std::collections::BTreeSet<usize> =
            self.merges.values().flatten().copied().collect();
        (0..self.count)
            .filter(|i| !absorbed.contains(i))
            .map(|i| match self.merges.get(&i) {
                Some(Some(last)) => place(i).union(&place(*last)),
                _ => place(i),
            })
            .collect()
    }
}

fn table_pixels(crop: &RgbImage) -> Vec<f32> {
    let side = TABLE_SIDE as usize;
    let resized = image::imageops::resize(crop, TABLE_SIDE, TABLE_SIDE, FilterType::Triangle);
    let mut pixels = vec![0f32; 3 * side * side];
    for (x, y, pixel) in resized.enumerate_pixels() {
        for c in 0..3 {
            pixels[c * side * side + x as usize * side + y as usize] =
                (f32::from(pixel[c]) / 255.0 - MEAN[c]) / SPREAD[c];
        }
    }
    pixels
}

fn table_shape(tags: &[Tag], boxes: &[Rect]) -> Option<TableShape> {
    let mut grid: Vec<Vec<Tag>> = tags
        .split(|t| *t == Tag::Line)
        .map(<[Tag]>::to_vec)
        .collect();
    if grid.last().is_some_and(Vec::is_empty) {
        grid.pop();
    }
    let cols = grid.iter().map(Vec::len).max()?;
    let rows = grid.len();
    if cols == 0 {
        return None;
    }
    for row in &mut grid {
        row.resize(cols, Tag::Empty);
    }
    let mut boxes = boxes.iter();
    let mut cells = Vec::new();
    for (r, row) in grid.iter().enumerate() {
        for (c, tag) in row.iter().enumerate() {
            if !tag.opens_cell() {
                continue;
            }
            let Some(bbox) = boxes.next() else {
                break;
            };
            let colspan = 1 + row[c + 1..].iter().take_while(|t| **t == Tag::Left).count();
            let rowspan = 1 + grid[r + 1..]
                .iter()
                .take_while(|below| below[c] == Tag::Up)
                .count();
            cells.push(ShapeCell {
                row: r as u32,
                col: c as u32,
                rowspan: rowspan as u32,
                colspan: colspan as u32,
                header: *tag == Tag::ColumnHeader,
                empty: *tag == Tag::Empty,
                words: Vec::new(),
                bbox: *bbox,
            });
        }
    }
    Some(TableShape {
        rows: rows as u32,
        cols: cols as u32,
        cells,
    })
}
