//! Publish source crops only from the verified document. The project can supply
//! both a cached PNG and its checksum, so neither authenticates the pixels or
//! the blank/trim decisions. Leave legacy `renders` entries untouched.
use super::surface;
use anyhow::Result;
use image::{DynamicImage, GenericImageView, ImageFormat};
use serde::Serialize;
use std::io::Cursor;

#[derive(Serialize)]
pub(super) struct Derivative {
    /// Pixel offsets in the requested source crop, before whitespace removal.
    pub trim: Option<(u32, u32, u32, u32)>,
    pub likely_blank: bool,
    pub width: u32,
    pub height: u32,
    pub png_blake3: String,
}

pub(super) struct Plate {
    pub detail: Derivative,
    pub bytes: Vec<u8>,
}

fn compact_png_channels(image: &DynamicImage) -> Option<DynamicImage> {
    let (width, height) = image.dimensions();
    // Compare even fully transparent pixels. Copy gray samples without a luma transform.
    match image {
        DynamicImage::ImageRgba8(buf) => {
            let opaque = buf.pixels().all(|p| p[3] == 255);
            let gray = buf.pixels().all(|p| p[0] == p[1] && p[1] == p[2]);
            match (gray, opaque) {
                (true, true) => Some(DynamicImage::ImageLuma8(image::GrayImage::from_fn(
                    width,
                    height,
                    |x, y| image::Luma([buf.get_pixel(x, y)[0]]),
                ))),
                (true, false) => Some(DynamicImage::ImageLumaA8(image::GrayAlphaImage::from_fn(
                    width,
                    height,
                    |x, y| {
                        let p = buf.get_pixel(x, y);
                        image::LumaA([p[0], p[3]])
                    },
                ))),
                (false, true) => Some(DynamicImage::ImageRgb8(image.to_rgb8())),
                (false, false) => None,
            }
        }
        DynamicImage::ImageRgb8(buf) if buf.pixels().all(|p| p[0] == p[1] && p[1] == p[2]) => Some(
            DynamicImage::ImageLuma8(image::GrayImage::from_fn(width, height, |x, y| {
                image::Luma([buf.get_pixel(x, y)[0]])
            })),
        ),
        DynamicImage::ImageLumaA8(buf) if buf.pixels().all(|p| p[1] == 255) => {
            Some(DynamicImage::ImageLuma8(image.to_luma8()))
        }
        _ => None,
    }
}

pub(super) fn png(image: &DynamicImage) -> Result<Vec<u8>> {
    let compact = compact_png_channels(image);
    let mut bytes = Cursor::new(Vec::new());
    compact
        .as_ref()
        .unwrap_or(image)
        .write_to(&mut bytes, ImageFormat::Png)?;
    Ok(bytes.into_inner())
}

pub(super) struct Render {
    pub trim: Option<surface::Content>,
    pub inspect: bool,
}

impl Render {
    pub fn encode(&self, region: DynamicImage) -> Result<Plate> {
        let (width, height) = region.dimensions();
        let likely_blank = self.inspect && surface::likely_blank(&region);
        let trim = self
            .trim
            .as_ref()
            .and_then(|content| surface::trim(&region, content));
        let bytes = match trim {
            Some((x, y, w, h)) => png(&region.crop_imm(x, y, w, h))?,
            None => png(&region)?,
        };
        let detail = Derivative {
            width,
            height,
            trim,
            likely_blank,
            png_blake3: blake3::hash(&bytes).to_hex().to_string(),
        };
        Ok(Plate { detail, bytes })
    }
}
