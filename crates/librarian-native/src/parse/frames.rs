use super::facsimile::{self, Scheme};
use anyhow::{Context, Result, bail, ensure};
use flate2::{Compression, write::ZlibEncoder};
use image::{
    DynamicImage, GrayImage, ImageBuffer, ImageDecoder, ImageFormat, RgbImage,
    metadata::Orientation,
};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::Path,
};
use tiff::{
    ColorType,
    decoder::{Decoder, DecodingResult},
    tags::Tag,
};

pub use librarian_core::locations::FRAME_FORMATS as FORMATS;
const SIDE: u32 = 16_000;
const PIXELS: u64 = 100_000_000;
const FRAMES: usize = 100_000;
const SHEET: f32 = 11.0 * 72.0;
const SCREEN: f32 = 96.0;
const SCANNED: f32 = 1400.0;

type Source = BufReader<File>;

struct Patched {
    file: Source,
    at: u64,
    bytes: [u8; 2],
}

impl Read for Patched {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let start = self.file.stream_position()?;
        let length = self.file.read(buffer)?;
        for (offset, byte) in (self.at..).zip(self.bytes) {
            if (start..start + length as u64).contains(&offset) {
                buffer[(offset - start) as usize] = byte;
            }
        }
        Ok(length)
    }
}

impl Seek for Patched {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(to)
    }
}

fn tag<R: Read + Seek>(decoder: &mut Decoder<R>, number: u16) -> Option<u32> {
    decoder
        .find_tag_unsigned(Tag::from_u16_exhaustive(number))
        .ok()
        .flatten()
}

fn tags<R: Read + Seek>(decoder: &mut Decoder<R>, number: u16) -> Vec<u32> {
    decoder
        .find_tag_unsigned_vec(Tag::from_u16_exhaustive(number))
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn turned<R: Read + Seek>(decoder: &mut Decoder<R>) -> Orientation {
    tag(decoder, 274)
        .and_then(|code| Orientation::from_exif(code as u8))
        .unwrap_or(Orientation::NoTransforms)
}

fn stretch<R: Read + Seek>(decoder: &mut Decoder<R>) -> f32 {
    use tiff::decoder::ifd::Value;
    // TIFF XResolution and YResolution are normally RATIONAL.
    // The decoder's f64 getter only accepts a DOUBLE tag.
    let mut density = |tag| {
        let value = match decoder.get_tag(tag) {
            Ok(Value::Rational(n, d)) if d != 0 => f64::from(n) / f64::from(d),
            Ok(Value::Double(v)) => v,
            _ => return 0.,
        };
        if value.is_finite() && value > 0. {
            value
        } else {
            0.
        }
    };
    let ratio = density(Tag::XResolution) / density(Tag::YResolution);
    if (0.3..3.5).contains(&ratio) {
        ratio as f32
    } else {
        1.0
    }
}

fn unpacked(data: &[u8], width: u32, height: u32, bits: u8) -> Vec<u8> {
    let stride = (width as usize * usize::from(bits)).div_ceil(8);
    let mask = (1u16 << bits) as u8 - 1;
    let each = usize::from(8 / bits);
    data.chunks(stride)
        .take(height as usize)
        .flat_map(|row| {
            (0..width as usize).map(move |x| {
                let byte = row.get(x / each).copied().unwrap_or(0);
                (byte >> (8 - bits - (x % each) as u8 * bits)) & mask
            })
        })
        .collect()
}

fn grey(pixels: Vec<u8>, width: u32, height: u32) -> Result<DynamicImage> {
    GrayImage::from_raw(width, height, pixels)
        .map(DynamicImage::ImageLuma8)
        .context("Its pixels are incomplete")
}

fn coloured(pixels: Vec<u8>, width: u32, height: u32) -> Result<DynamicImage> {
    RgbImage::from_raw(width, height, pixels)
        .map(DynamicImage::ImageRgb8)
        .context("Its pixels are incomplete")
}

fn sheet(decoder: &mut Decoder<Source>) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let strips = tags(decoder, 273).into_iter().zip(tags(decoder, 279));
    for (offset, length) in strips.collect::<Vec<_>>() {
        let file = decoder.inner();
        file.seek(SeekFrom::Start(offset.into()))?;
        file.take(length.into()).read_to_end(&mut data)?;
    }
    Ok(data)
}

fn faxed(decoder: &mut Decoder<Source>, compression: u32) -> Result<DynamicImage> {
    let (width, height) = decoder.dimensions()?;
    let scheme = match compression {
        2 => Scheme::Aligned,
        3 => Scheme::Lines {
            mixed: tag(decoder, 292).unwrap_or(0) & 1 == 1,
        },
        _ => Scheme::Continuous,
    };
    let backward = tag(decoder, 266) == Some(2);
    let inverted = tag(decoder, 262) == Some(1);
    let tiled = !tags(decoder, 324).is_empty();
    let (across, down, places, sizes) = if tiled {
        (322, 323, 324, 325)
    } else {
        (256, 278, 273, 279)
    };
    let across = tag(decoder, across).unwrap_or(width).clamp(1, SIDE) as usize;
    let down = tag(decoder, down).unwrap_or(height).clamp(1, SIDE) as usize;
    let (width, height) = (width as usize, height as usize);
    let down = if tiled { down } else { down.min(height) };
    let mut pixels = vec![255; width * height];
    let chunks = tags(decoder, places).into_iter().zip(tags(decoder, sizes));
    let columns = width.div_ceil(across);
    let chunks = chunks.take(columns * height.div_ceil(down));
    for (chunk, (offset, length)) in chunks.collect::<Vec<_>>().into_iter().enumerate() {
        let mut data = Vec::new();
        let file = decoder.inner();
        file.seek(SeekFrom::Start(offset.into()))?;
        file.take(length.into()).read_to_end(&mut data)?;
        if backward {
            data.iter_mut().for_each(|byte| *byte = byte.reverse_bits());
        }
        let (left, top) = (chunk % columns * across, chunk / columns * down);
        let rows = if tiled { down } else { down.min(height - top) };
        let part = facsimile::read(&data, across, rows, scheme);
        let kept = across.min(width - left);
        for (row, line) in part.chunks_exact(across).take(height - top).enumerate() {
            let start = (top + row) * width + left;
            pixels[start..start + kept].copy_from_slice(&line[..kept]);
        }
    }
    if inverted {
        pixels.iter_mut().for_each(|pixel| *pixel = !*pixel);
    }
    grey(pixels, width as u32, height as u32)
}

fn painted(path: &Path, decoder: &mut Decoder<Source>, frame: usize) -> Result<DynamicImage> {
    let (width, height) = decoder.dimensions()?;
    let map = tags(decoder, 320);
    let start = decoder.ifd_pointer().context("It has no directory")?.0;
    let mut file = BufReader::new(File::open(path)?);
    let mut head = [0; 4];
    file.read_exact(&mut head)?;
    let little = head.starts_with(b"II");
    let large = head[2..].contains(&43);
    let (count, step, value) = if large { (8, 20, 12) } else { (2, 12, 8) };
    let short = |bytes: &[u8]| {
        let pair = [bytes[0], bytes[1]];
        if little {
            u16::from_le_bytes(pair)
        } else {
            u16::from_be_bytes(pair)
        }
    };
    file.seek(SeekFrom::Start(start + count))?;
    let mut at = start + count;
    let mut entry = vec![0; step];
    loop {
        file.read_exact(&mut entry)?;
        if short(&entry) == 262 {
            break;
        }
        at += step as u64;
    }
    let mut plain = Decoder::new(Patched {
        file: BufReader::new(File::open(path)?),
        at: at + value,
        bytes: if little { [1, 0] } else { [0, 1] },
    })?;
    if frame > 0 {
        plain.seek_to_image(frame)?;
    }
    let ColorType::Gray(bits @ (1 | 2 | 4 | 8)) = plain.colortype()? else {
        bail!("Unsupported TIFF palette");
    };
    let DecodingResult::U8(data) = plain.read_image()? else {
        bail!("Unsupported TIFF palette");
    };
    let shift = if map.iter().any(|shade| *shade > 255) {
        8
    } else {
        0
    };
    let size = map.len() / 3;
    let pixels = unpacked(&data, width, height, bits)
        .into_iter()
        .flat_map(|index| {
            let map = &map;
            (0..3).map(move |band| {
                let shade = map.get(band * size + usize::from(index)).unwrap_or(&0);
                (shade >> shift) as u8
            })
        })
        .collect();
    coloured(pixels, width, height)
}

fn woven(data: DecodingResult, bands: usize) -> DecodingResult {
    fn mixed<T: Copy>(data: &[T], bands: usize) -> Vec<T> {
        let size = data.len() / bands;
        (0..size)
            .flat_map(|at| (0..bands).map(move |band| data[band * size + at]))
            .collect()
    }
    match data {
        DecodingResult::U8(data) => DecodingResult::U8(mixed(&data, bands)),
        DecodingResult::U16(data) => DecodingResult::U16(mixed(&data, bands)),
        other => other,
    }
}

fn shaded(decoder: &mut Decoder<Source>) -> Result<DynamicImage> {
    let (width, height) = decoder.dimensions()?;
    let color = decoder.colortype()?;
    let mut data = DecodingResult::U8(Vec::new());
    decoder.read_image_to_buffer(&mut data)?;
    if tag(decoder, 284) == Some(2) && color.num_samples() > 1 {
        data = woven(data, usize::from(color.num_samples()));
    }
    let image = match (color, data) {
        (ColorType::Gray(8), DecodingResult::U8(data)) => return grey(data, width, height),
        (ColorType::Gray(bits @ (1 | 2 | 4)), DecodingResult::U8(data)) => {
            let full = 255 / ((1u16 << bits) - 1) as u8;
            let mut pixels = unpacked(&data, width, height, bits);
            pixels.iter_mut().for_each(|pixel| *pixel *= full);
            return grey(pixels, width, height);
        }
        (ColorType::RGB(8), DecodingResult::U8(data)) => return coloured(data, width, height),
        (ColorType::CMYK(8), DecodingResult::U8(data)) => {
            let pixels = data
                .chunks_exact(4)
                .flat_map(|ink| {
                    let light = 255 - u16::from(ink[3]);
                    [0, 1, 2].map(|band| (((255 - u16::from(ink[band])) * light + 127) / 255) as u8)
                })
                .collect();
            return coloured(pixels, width, height);
        }
        (ColorType::YCbCr(8), DecodingResult::U8(data)) => {
            let pixels = data
                .chunks_exact(3)
                .flat_map(|pixel| {
                    let [light, blue, red] = [pixel[0], pixel[1], pixel[2]].map(f32::from);
                    let (blue, red) = (blue - 128.0, red - 128.0);
                    [
                        light + 1.402 * red,
                        light - 0.344_136 * blue - 0.714_136 * red,
                        light + 1.772 * blue,
                    ]
                    .map(|shade| shade.round() as u8)
                })
                .collect();
            return coloured(pixels, width, height);
        }
        (ColorType::GrayA(8), DecodingResult::U8(data)) => {
            ImageBuffer::from_raw(width, height, data).map(DynamicImage::ImageLumaA8)
        }
        (ColorType::RGBA(8), DecodingResult::U8(data)) => {
            ImageBuffer::from_raw(width, height, data).map(DynamicImage::ImageRgba8)
        }
        (ColorType::Gray(16), DecodingResult::U16(data)) => {
            ImageBuffer::from_raw(width, height, data).map(DynamicImage::ImageLuma16)
        }
        (ColorType::RGB(16), DecodingResult::U16(data)) => {
            ImageBuffer::from_raw(width, height, data).map(DynamicImage::ImageRgb16)
        }
        (ColorType::RGBA(16), DecodingResult::U16(data)) => {
            ImageBuffer::from_raw(width, height, data).map(DynamicImage::ImageRgba16)
        }
        (color, _) => bail!("Unsupported TIFF color encoding {color:?}"),
    };
    image.context("Its pixels are incomplete")
}

fn developed(path: &Path, decoder: &mut Decoder<Source>, frame: usize) -> Result<DynamicImage> {
    let (width, height) = decoder.dimensions()?;
    ensure!(
        (1..=SIDE).contains(&width)
            && (1..=SIDE).contains(&height)
            && u64::from(width) * u64::from(height) <= PIXELS,
        "TIFF frame exceeds pixel limit"
    );
    let compression = tag(decoder, 259).unwrap_or(1);
    let mut image = match compression {
        2..=4 if tag(decoder, 277).unwrap_or(1) == 1 => faxed(decoder, compression)?,
        6 => {
            let (start, length) = (tag(decoder, 513), tag(decoder, 514));
            let data = match (start, length) {
                (Some(start), Some(length)) => {
                    let mut data = Vec::new();
                    let file = decoder.inner();
                    file.seek(SeekFrom::Start(start.into()))?;
                    file.take(length.into()).read_to_end(&mut data)?;
                    data
                }
                _ => sheet(decoder)?,
            };
            image::load_from_memory_with_format(&data, ImageFormat::Jpeg)
                .context("Unsupported TIFF JPEG encoding")?
        }
        _ if tag(decoder, 262) == Some(3) => painted(path, decoder, frame)?,
        _ => shaded(decoder)?,
    };
    image.apply_orientation(turned(decoder));
    Ok(image)
}

type Open<'a> = &'a mut dyn FnMut() -> Result<DynamicImage>;

// A logical page can skip a stored thumbnail. Use this same selection
// rule for input rendering and for the independent location command.
fn sheet_ratio(decoder: &mut Decoder<Source>, page: usize, more: bool) -> Option<f32> {
    let preview = tag(decoder, 254).unwrap_or(0) & 1 == 1;
    if preview && (page != 0 || more) {
        return None;
    }
    let ratio = stretch(decoder);
    Some(if matches!(tag(decoder, 274), Some(5..=8)) {
        1.0 / ratio
    } else {
        ratio
    })
}

/// A logical image page and the original source frame it refers to.
/// A reader must apply the orientation once before normalizing to the
/// page rectangle. Never count reduced TIFF images as logical pages.
#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub struct FrameGeometry {
    /// One-based logical page number in the accompanying layout.
    pub page: u32,
    /// Zero-based file directory for TIFF, zero for a still image.
    pub frame_index: u32,
    /// The EXIF transform used by the decoder. One means upright.
    pub orientation: u8,
    /// Dimensions after orientation and before any density correction.
    pub oriented_width: u32,
    pub oriented_height: u32,
    /// Multiplier applied to the oriented height for pixel aspect.
    pub height_scale: f32,
}

/// Coordinates and frame identity checked against the same input file.
#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub struct ImageLocations {
    #[serde(flatten)]
    pub locations: librarian_core::locations::ImageReport,
    pub frames: Vec<FrameGeometry>,
}

impl FrameGeometry {
    fn from_header(
        page: usize,
        index: usize,
        dimensions: (u32, u32),
        orientation: Orientation,
        height_scale: f32,
    ) -> Self {
        let orientation = orientation.to_exif();
        let (oriented_width, oriented_height) = if (5..=8).contains(&orientation) {
            (dimensions.1, dimensions.0)
        } else {
            dimensions
        };
        Self {
            page: page as u32 + 1,
            frame_index: index as u32,
            orientation,
            oriented_width,
            oriented_height,
            height_scale,
        }
    }

    fn validate(&self, page: &librarian_core::locations::Page) -> Result<()> {
        ensure!(
            self.page == page.number && self.oriented_width > 0 && self.oriented_height > 0,
            "Image and layout pages differ"
        );
        // An unread frame can have a placeholder sheet instead of the
        // original aspect. Its stop and empty block list still apply.
        if page
            .stops
            .contains(&librarian_core::locations::Stop::UnreadPage)
        {
            ensure!(page.blocks.is_empty(), "Unread frame has assigned words");
            return Ok(());
        }
        let width = self.oriented_width as f64;
        let height = self.oriented_height as f64 * self.height_scale as f64;
        let a = page.width as f64 * height;
        let b = page.height as f64 * width;
        ensure!(
            (a - b).abs() <= 0.00002 * a.max(b),
            "Image proportions differ from the positioned page"
        );
        Ok(())
    }
}

fn read_frame_headers(file: &mut File) -> Result<Vec<FrameGeometry>> {
    let mut head = [0; 4];
    file.read_exact(&mut head)?;
    file.rewind()?;
    if !head.starts_with(b"II") && !head.starts_with(b"MM") {
        let reader =
            image::ImageReader::new(BufReader::new(file.try_clone()?)).with_guessed_format()?;
        let mut decoder = reader.into_decoder()?;
        return Ok(vec![FrameGeometry::from_header(
            0,
            0,
            decoder.dimensions(),
            decoder.orientation()?,
            1.,
        )]);
    }
    let mut frames = Vec::new();
    let mut decoder = Decoder::new(BufReader::new(file.try_clone()?))?;
    for index in 0..FRAMES {
        let more = decoder.more_images();
        if let Some(ratio) = sheet_ratio(&mut decoder, frames.len(), more) {
            frames.push(FrameGeometry::from_header(
                frames.len(),
                index,
                decoder.dimensions()?,
                turned(&mut decoder),
                ratio,
            ));
        }
        if !more {
            return Ok(frames);
        }
        decoder
            .next_image()
            .context("Cannot register TIFF page sequence")?;
    }
    bail!("TIFF exceeds page limit")
}

/// Keep one open descriptor across verification and frame registration.
/// Only image headers are needed. Never construct another PDF or run OCR.
pub fn image_locations(
    bytes: &[u8],
    receipt: &str,
    mut file: File,
    len: u64,
    index: Option<&mut Vec<librarian_core::locations::TargetPage>>,
) -> Result<ImageLocations> {
    let locations = librarian_core::locations::locate_image(bytes, receipt, &mut file, len, index)
        .map_err(anyhow::Error::msg)?;
    file.rewind()?;
    let frames = read_frame_headers(&mut file)?;
    file.rewind()?;
    locations
        .recheck_source(file, len)
        .map_err(anyhow::Error::msg)?;
    ensure!(
        frames.len() == locations.pages.len(),
        "Image frame count differs from the positioned layout"
    );
    for page in &locations.pages {
        let n = page.number.checked_sub(1).context("Invalid image page")?;
        frames
            .get(n as usize)
            .context("No matching frame for image page")?
            .validate(page)?;
    }
    Ok(ImageLocations { locations, frames })
}

pub(crate) fn tiff_frames(
    path: &Path,
    mut each: impl FnMut(usize, f32, Open<'_>) -> Result<()>,
) -> Result<()> {
    let mut decoder = Decoder::new(BufReader::new(File::open(path)?))?;
    let (mut frame, mut page) = (0, 0);
    loop {
        let more = decoder.more_images();
        if let Some(ratio) = sheet_ratio(&mut decoder, page, more) {
            each(page, ratio, &mut || developed(path, &mut decoder, frame))?;
            page += 1;
        }
        if !more {
            return Ok(());
        }
        frame += 1;
        ensure!(frame < FRAMES, "TIFF exceeds page limit");
        if let Err(error) = decoder.next_image() {
            return each(page, 1.0, &mut || {
                bail!("the pages from here on cannot be found: {error}")
            });
        }
    }
}

struct Binder {
    file: BufWriter<File>,
    at: u64,
    offsets: Vec<u64>,
    pages: Vec<usize>,
}

impl Binder {
    fn new() -> Result<Self> {
        let mut binder = Self {
            file: BufWriter::new(tempfile::tempfile()?),
            at: 0,
            offsets: vec![0; 2],
            pages: Vec::new(),
        };
        binder.put(b"%PDF-1.7\n")?;
        Ok(binder)
    }

    fn put(&mut self, bytes: &[u8]) -> Result<()> {
        self.at += bytes.len() as u64;
        Ok(self.file.write_all(bytes)?)
    }

    fn object(&mut self, entries: &str, stream: Option<&[u8]>) -> Result<usize> {
        self.offsets.push(self.at);
        let number = self.offsets.len();
        self.put(format!("{number} 0 obj\n<<{entries}").as_bytes())?;
        if let Some(stream) = stream {
            self.put(format!("/Length {}>>\nstream\n", stream.len()).as_bytes())?;
            self.put(stream)?;
            self.put(b"\nendstream\nendobj\n")?;
        } else {
            self.put(b">>\nendobj\n")?;
        }
        Ok(number)
    }

    fn page(
        &mut self,
        (width, height): (u32, u32),
        ratio: f32,
        turn: u32,
        coding: &str,
        data: &[u8],
    ) -> Result<()> {
        let image = self.object(
            &format!(
                "/Type/XObject/Subtype/Image/Width {width}/Height {height}/BitsPerComponent 8{coding}"
            ),
            Some(data),
        )?;
        let (across, down) = (width as f32, height as f32 * ratio);
        let longest = across.max(down);
        let scale = if longest >= SCANNED {
            SHEET / longest
        } else {
            72.0 / SCREEN
        };
        let (across, down) = (across * scale, down * scale);
        let drawn = format!("{across} 0 0 {down} 0 0 cm /I Do");
        let content = self.object("", Some(drawn.as_bytes()))?;
        let page = self.object(
            &format!(
                "/Type/Page/Parent 1 0 R/MediaBox[0 0 {across} {down}]/Rotate {turn}/Contents {content} 0 R/Resources<</XObject<</I {image} 0 R>>>>"
            ),
            None,
        )?;
        self.pages.push(page);
        Ok(())
    }

    fn blank(&mut self) -> Result<()> {
        let page = self.object(
            "/Type/Page/Parent 1 0 R/MediaBox[0 0 612 792]/Resources<<>>",
            None,
        )?;
        self.pages.push(page);
        Ok(())
    }

    fn picture(&mut self, image: &DynamicImage, ratio: f32) -> Result<()> {
        let size = (image.width(), image.height());
        let mut packed = ZlibEncoder::new(Vec::new(), Compression::fast());
        let space = if image.color().has_color() {
            packed.write_all(flat(image).to_rgb8().as_raw())?;
            "RGB"
        } else {
            packed.write_all(flat(image).to_luma8().as_raw())?;
            "Gray"
        };
        self.page(
            size,
            ratio,
            0,
            &format!("/ColorSpace/Device{space}/Filter/FlateDecode"),
            &packed.finish()?,
        )
    }

    fn finish(mut self) -> Result<File> {
        ensure!(!self.pages.is_empty(), "The file holds no image");
        self.offsets[0] = self.at;
        let pages: Vec<String> = self
            .pages
            .iter()
            .map(|page| format!("{page} 0 R"))
            .collect();
        self.put(
            format!(
                "1 0 obj\n<</Type/Pages/Count {}/Kids[{}]>>\nendobj\n",
                pages.len(),
                pages.join(" ")
            )
            .as_bytes(),
        )?;
        self.offsets[1] = self.at;
        self.put(b"2 0 obj\n<</Type/Catalog/Pages 1 0 R>>\nendobj\n")?;
        let table = self.at;
        let count = self.offsets.len() + 1;
        let mut end = format!("xref\n0 {count}\n0000000000 65535 f \n");
        for offset in &self.offsets {
            end.push_str(&format!("{offset:010} 00000 n \n"));
        }
        end.push_str(&format!(
            "trailer\n<</Size {count}/Root 2 0 R>>\nstartxref\n{table}\n%%EOF\n"
        ));
        self.put(end.as_bytes())?;
        let mut file = self.file.into_inner().map_err(|error| error.into_error())?;
        file.seek(SeekFrom::Start(0))?;
        Ok(file)
    }
}

fn flat(image: &DynamicImage) -> DynamicImage {
    if !image.color().has_alpha() {
        return image.clone();
    }
    let mut paper = image.to_rgba8();
    for pixel in paper.pixels_mut() {
        let [.., alpha] = pixel.0;
        for shade in &mut pixel.0[..3] {
            let ink = u32::from(*shade) * u32::from(alpha) + 255 * (255 - u32::from(alpha));
            *shade = (ink / 255) as u8;
        }
        pixel.0[3] = 255;
    }
    DynamicImage::ImageRgba8(paper)
}

pub struct Bound {
    pub file: File,
    pub lost: Vec<(usize, String)>,
}

pub fn bound(path: &Path) -> Result<Bound> {
    let mut binder = Binder::new()?;
    let mut lost = Vec::new();
    let mut head = [0; 4];
    let _ = File::open(path)?.read(&mut head)?;
    if head.starts_with(b"II") || head.starts_with(b"MM") {
        let mut first = None;
        tiff_frames(path, |page, ratio, open| {
            match open() {
                Ok(image) => binder.picture(&image, ratio)?,
                Err(error) => {
                    lost.push((page, format!("The page cannot be read: {error:#}")));
                    first.get_or_insert(error);
                    binder.blank()?;
                }
            }
            Ok(())
        })?;
        if let Some(error) = first
            && lost.len() == binder.pages.len()
        {
            return Err(error);
        }
        return Ok(Bound {
            file: binder.finish()?,
            lost,
        });
    }
    if head.starts_with(&[0xff, 0xd8]) {
        let mut decoder = image::ImageReader::open(path)?
            .with_guessed_format()?
            .into_decoder()?;
        let turn = match decoder.orientation()? {
            Orientation::NoTransforms => Some(0),
            Orientation::Rotate90 => Some(90),
            Orientation::Rotate180 => Some(180),
            Orientation::Rotate270 => Some(270),
            _ => None,
        };
        let space = match decoder.original_color_type() {
            image::ExtendedColorType::L8 => Some("Gray"),
            image::ExtendedColorType::Rgb8 => Some("RGB"),
            _ => None,
        };
        let (width, height) = decoder.dimensions();
        if let (Some(turn), Some(space)) = (turn, space)
            && width.max(height) <= SIDE
        {
            binder.page(
                (width, height),
                1.0,
                turn,
                &format!("/ColorSpace/Device{space}/Filter/DCTDecode"),
                &std::fs::read(path)?,
            )?;
            return Ok(Bound {
                file: binder.finish()?,
                lost,
            });
        }
    }
    binder.picture(&crate::extract::displayed_image(path)?, 1.0)?;
    Ok(Bound {
        file: binder.finish()?,
        lost,
    })
}
