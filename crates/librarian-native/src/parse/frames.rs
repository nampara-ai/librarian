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

pub const FORMATS: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp", "gif"];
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

fn tags_u64<R: Read + Seek>(decoder: &mut Decoder<R>, number: u16) -> Vec<u64> {
    use tiff::decoder::ifd::Value;
    let Ok(Some(value)) = decoder.find_tag(Tag::from_u16_exhaustive(number)) else {
        return Vec::new();
    };
    fn one(value: &Value) -> Option<u64> {
        match *value {
            Value::Byte(v) => Some(u64::from(v)),
            Value::Short(v) => Some(u64::from(v)),
            Value::Unsigned(v) => Some(u64::from(v)),
            Value::UnsignedBig(v) => Some(v),
            _ => None,
        }
    }
    match value {
        Value::List(items) => items.iter().filter_map(one).collect(),
        other => one(&other).into_iter().collect(),
    }
}

fn tag_f64<R: Read + Seek>(decoder: &mut Decoder<R>, tag: Tag) -> Option<f64> {
    use tiff::decoder::ifd::Value;
    match decoder.get_tag(tag).ok()? {
        Value::Rational(num, den) if den != 0 => Some(f64::from(num) / f64::from(den)),
        Value::SRational(num, den) if den != 0 => Some(f64::from(num) / f64::from(den)),
        Value::Double(v) => Some(v),
        Value::Float(v) => Some(f64::from(v)),
        Value::Unsigned(v) => Some(f64::from(v)),
        Value::Short(v) => Some(f64::from(v)),
        Value::Byte(v) => Some(f64::from(v)),
        _ => None,
    }
}

fn turned<R: Read + Seek>(decoder: &mut Decoder<R>) -> Orientation {
    tag(decoder, 274)
        .and_then(|code| Orientation::from_exif(code as u8))
        .unwrap_or(Orientation::NoTransforms)
}

fn stretch<R: Read + Seek>(decoder: &mut Decoder<R>) -> f32 {
    let Some(x) = tag_f64(decoder, Tag::XResolution).filter(|v| *v > 0.0 && v.is_finite()) else {
        return 1.0;
    };
    let Some(y) = tag_f64(decoder, Tag::YResolution).filter(|v| *v > 0.0 && v.is_finite()) else {
        return 1.0;
    };
    let ratio = x / y;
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

fn decode_tiff_lzw(input: &[u8], expected: usize) -> Result<Vec<u8>> {
    const CLEAR: u16 = 256;
    const EOI: u16 = 257;
    const MAX_TABLE: usize = 4096;
    const NONE: u16 = u16::MAX;

    let mut bit_pos: usize = 0;
    let total_bits = input.len().saturating_mul(8);
    let read_code = |bit_pos: &mut usize, bits: usize| -> Option<u16> {
        if *bit_pos + bits > total_bits {
            return None;
        }
        let byte_idx = *bit_pos / 8;
        let bit_off = *bit_pos % 8;
        let b0 = u32::from(input[byte_idx]);
        let b1 = u32::from(*input.get(byte_idx + 1).unwrap_or(&0));
        let b2 = u32::from(*input.get(byte_idx + 2).unwrap_or(&0));
        let window = (b0 << 16) | (b1 << 8) | b2;
        let shift = 24 - bit_off - bits;
        let code = ((window >> shift) & ((1u32 << bits) - 1)) as u16;
        *bit_pos += bits;
        Some(code)
    };

    let mut prefix = [NONE; MAX_TABLE];
    let mut suffix = [0u8; MAX_TABLE];
    let mut first = [0u8; MAX_TABLE];
    let mut lengths = [0u16; MAX_TABLE];
    for i in 0..256usize {
        suffix[i] = i as u8;
        first[i] = i as u8;
        lengths[i] = 1;
    }

    let mut next_code: usize = 258;
    let mut code_bits: usize = 9;
    let mut prev: Option<u16> = None;
    let mut out = Vec::with_capacity(expected);
    let mut stack = [0u8; MAX_TABLE];
    let max_out = expected.saturating_add(4096);
    let mut saw_eoi = false;

    while let Some(code) = read_code(&mut bit_pos, code_bits) {
        if code == CLEAR {
            next_code = 258;
            code_bits = 9;
            prev = None;
            continue;
        }
        if code == EOI {
            saw_eoi = true;
            break;
        }
        let c = usize::from(code);
        let emit_first;
        let emit_len;
        if c < next_code {
            emit_len = usize::from(lengths[c]);
            emit_first = first[c];
            ensure!(
                emit_len > 0 && emit_len <= MAX_TABLE,
                "Invalid TIFF LZW code length"
            );
            let mut cur = code;
            for pos in (0..emit_len).rev() {
                stack[pos] = suffix[usize::from(cur)];
                cur = prefix[usize::from(cur)];
            }
        } else if c == next_code {
            let p = prev.context("Invalid TIFF LZW sequence")?;
            let pi = usize::from(p);
            let p_len = usize::from(lengths[pi]);
            ensure!(p_len < MAX_TABLE, "TIFF LZW string overflow");
            emit_first = first[pi];
            emit_len = p_len + 1;
            stack[p_len] = emit_first;
            let mut cur = p;
            for pos in (0..p_len).rev() {
                stack[pos] = suffix[usize::from(cur)];
                cur = prefix[usize::from(cur)];
            }
        } else {
            bail!("Invalid TIFF LZW code {code}");
        }
        ensure!(
            out.len().saturating_add(emit_len) <= max_out,
            "TIFF LZW tile exceeds declared dimensions"
        );
        out.extend_from_slice(&stack[..emit_len]);
        if let Some(p) = prev
            && next_code < MAX_TABLE
        {
            let pi = usize::from(p);
            prefix[next_code] = p;
            suffix[next_code] = emit_first;
            first[next_code] = first[pi];
            lengths[next_code] = lengths[pi].saturating_add(1);
            next_code += 1;
            // TIFF 6.0 early code-size switch
            if next_code == (1usize << code_bits) - 1 && code_bits < 12 {
                code_bits += 1;
            }
        }
        prev = Some(code);
    }
    ensure!(
        saw_eoi || out.len() >= expected,
        "Truncated TIFF LZW tile stream"
    );
    Ok(out)
}

fn from_decoded(
    color: ColorType,
    data: DecodingResult,
    width: u32,
    height: u32,
) -> Result<DynamicImage> {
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

fn tiled_lzw(path: &Path, decoder: &mut Decoder<Source>) -> Result<DynamicImage> {
    let (width, height) = decoder.dimensions()?;
    let photometric = tag(decoder, 262).unwrap_or(1);
    let planar = tag(decoder, 284).unwrap_or(1);
    let predictor = tag(decoder, 317).unwrap_or(1);
    ensure!(
        matches!(predictor, 1 | 2),
        "Unsupported tiled TIFF LZW predictor {predictor}"
    );
    let tile_w = tag(decoder, 322).context("Missing TIFF TileWidth")? as usize;
    let tile_h = tag(decoder, 323).context("Missing TIFF TileLength")? as usize;
    ensure!(
        (1..=SIDE as usize).contains(&tile_w)
            && (1..=SIDE as usize).contains(&tile_h)
            && (tile_w as u64) * (tile_h as u64) <= PIXELS,
        "Invalid TIFF tile dimensions"
    );
    let offsets = tags_u64(decoder, 324);
    let counts = tags_u64(decoder, 325);
    let tiles_across = (width as usize).div_ceil(tile_w);
    let tiles_down = (height as usize).div_ceil(tile_h);
    let tiles_per_plane = tiles_across.saturating_mul(tiles_down);

    let mut head = [0u8; 2];
    File::open(path)?.read_exact(&mut head)?;
    let little = head == *b"II";

    let (color, bits, samples) = if photometric == 3 {
        let bits = tag(decoder, 258).unwrap_or(8) as u8;
        ensure!(
            matches!(bits, 1 | 2 | 4 | 8),
            "Unsupported tiled TIFF palette depth {bits}"
        );
        (ColorType::Gray(bits), bits, 1usize)
    } else {
        let color = decoder.colortype()?;
        let bits = color.bit_depth();
        let samples = usize::from(color.num_samples());
        (color, bits, samples)
    };
    ensure!(
        matches!(bits, 1 | 2 | 4 | 8 | 16) && (bits >= 8 || (samples == 1 && predictor == 1)),
        "Unsupported tiled TIFF LZW sample format"
    );

    let planes = if planar == 2 && samples > 1 {
        samples
    } else {
        1
    };
    let tile_samples = if planes > 1 { 1 } else { samples };
    let total_tiles = tiles_per_plane.saturating_mul(planes);
    ensure!(
        offsets.len() >= total_tiles && counts.len() >= total_tiles,
        "TIFF tile directory is incomplete"
    );

    let tile_row_bytes = (tile_w * tile_samples * usize::from(bits)).div_ceil(8);
    let tile_bytes = tile_row_bytes
        .checked_mul(tile_h)
        .context("TIFF tile size overflow")?;
    let max_compressed = tile_bytes.saturating_mul(4).saturating_add(65_536) as u64;

    let (w, h) = (width as usize, height as usize);
    let result = if bits == 16 {
        let img_row_samples = w * tile_samples;
        let plane_samples = img_row_samples * h;
        let mut all = vec![0u16; plane_samples * planes];
        let tile_row_samples = tile_w * tile_samples;
        for plane in 0..planes {
            let plane_out = &mut all[plane * plane_samples..(plane + 1) * plane_samples];
            for tile_idx in 0..tiles_per_plane {
                let global = plane * tiles_per_plane + tile_idx;
                let count = counts[global];
                ensure!(count <= max_compressed, "TIFF LZW tile exceeds size limit");
                let mut compressed = Vec::with_capacity(count as usize);
                let file = decoder.inner();
                file.seek(SeekFrom::Start(offsets[global]))?;
                file.take(count).read_to_end(&mut compressed)?;
                let raw = decode_tiff_lzw(&compressed, tile_bytes)?;
                let tx = (tile_idx % tiles_across) * tile_w;
                let ty = (tile_idx / tiles_across) * tile_h;
                let kept_w = tile_w.min(w - tx);
                let kept_h = tile_h.min(h - ty);
                ensure!(
                    raw.len() >= tile_row_bytes * kept_h,
                    "TIFF LZW tile is shorter than expected"
                );
                let mut row_u16 = vec![0u16; tile_row_samples];
                for row in 0..kept_h {
                    let src = &raw[row * tile_row_bytes..(row + 1) * tile_row_bytes];
                    for (dst, pair) in row_u16.iter_mut().zip(src.chunks_exact(2)) {
                        *dst = if little {
                            u16::from_le_bytes([pair[0], pair[1]])
                        } else {
                            u16::from_be_bytes([pair[0], pair[1]])
                        };
                    }
                    if predictor == 2 {
                        for i in tile_samples..tile_row_samples {
                            row_u16[i] = row_u16[i].wrapping_add(row_u16[i - tile_samples]);
                        }
                    }
                    if photometric == 0 {
                        for v in &mut row_u16[..kept_w * tile_samples] {
                            *v = !*v;
                        }
                    }
                    let dst_start = (ty + row) * img_row_samples + tx * tile_samples;
                    plane_out[dst_start..dst_start + kept_w * tile_samples]
                        .copy_from_slice(&row_u16[..kept_w * tile_samples]);
                }
            }
        }
        DecodingResult::U16(all)
    } else if bits == 8 {
        let img_row_bytes = w * tile_samples;
        let plane_bytes = img_row_bytes * h;
        let mut all = vec![0u8; plane_bytes * planes];
        for plane in 0..planes {
            let plane_out = &mut all[plane * plane_bytes..(plane + 1) * plane_bytes];
            for tile_idx in 0..tiles_per_plane {
                let global = plane * tiles_per_plane + tile_idx;
                let count = counts[global];
                ensure!(count <= max_compressed, "TIFF LZW tile exceeds size limit");
                let mut compressed = Vec::with_capacity(count as usize);
                let file = decoder.inner();
                file.seek(SeekFrom::Start(offsets[global]))?;
                file.take(count).read_to_end(&mut compressed)?;
                let mut raw = decode_tiff_lzw(&compressed, tile_bytes)?;
                let tx = (tile_idx % tiles_across) * tile_w;
                let ty = (tile_idx / tiles_across) * tile_h;
                let kept_w = tile_w.min(w - tx);
                let kept_h = tile_h.min(h - ty);
                ensure!(
                    raw.len() >= tile_row_bytes * kept_h,
                    "TIFF LZW tile is shorter than expected"
                );
                for row in 0..kept_h {
                    let row_slice = &mut raw[row * tile_row_bytes..(row + 1) * tile_row_bytes];
                    if predictor == 2 {
                        for i in tile_samples..tile_row_bytes {
                            row_slice[i] = row_slice[i].wrapping_add(row_slice[i - tile_samples]);
                        }
                    }
                    if photometric == 0 {
                        for b in &mut row_slice[..kept_w * tile_samples] {
                            *b = !*b;
                        }
                    }
                    let dst_start = (ty + row) * img_row_bytes + tx * tile_samples;
                    plane_out[dst_start..dst_start + kept_w * tile_samples]
                        .copy_from_slice(&row_slice[..kept_w * tile_samples]);
                }
            }
        }
        DecodingResult::U8(all)
    } else {
        // Sub-byte Gray or Palette (1, 2, or 4 bits per sample): unpack per tile.
        let mut pixels = vec![0u8; w * h];
        for tile_idx in 0..tiles_per_plane {
            let count = counts[tile_idx];
            ensure!(count <= max_compressed, "TIFF LZW tile exceeds size limit");
            let mut compressed = Vec::with_capacity(count as usize);
            let file = decoder.inner();
            file.seek(SeekFrom::Start(offsets[tile_idx]))?;
            file.take(count).read_to_end(&mut compressed)?;
            let mut raw = decode_tiff_lzw(&compressed, tile_bytes)?;
            let tx = (tile_idx % tiles_across) * tile_w;
            let ty = (tile_idx / tiles_across) * tile_h;
            let kept_w = tile_w.min(w - tx);
            let kept_h = tile_h.min(h - ty);
            ensure!(
                raw.len() >= tile_row_bytes * kept_h,
                "TIFF LZW tile is shorter than expected"
            );
            if photometric == 0 {
                for b in &mut raw[..tile_row_bytes * kept_h] {
                    *b = !*b;
                }
            }
            let flat_tile = unpacked(&raw, tile_w as u32, kept_h as u32, bits);
            for row in 0..kept_h {
                let dst = (ty + row) * w + tx;
                let src = row * tile_w;
                pixels[dst..dst + kept_w].copy_from_slice(&flat_tile[src..src + kept_w]);
            }
        }
        if photometric == 3 {
            let map = tags(decoder, 320);
            let shift = if map.iter().any(|shade| *shade > 255) {
                8
            } else {
                0
            };
            let size = map.len() / 3;
            let rgb = pixels
                .into_iter()
                .flat_map(|index| {
                    let map = &map;
                    (0..3).map(move |band| {
                        let shade = map.get(band * size + usize::from(index)).unwrap_or(&0);
                        (shade >> shift) as u8
                    })
                })
                .collect();
            return coloured(rgb, width, height);
        }
        let full = 255 / ((1u16 << bits) - 1) as u8;
        pixels.iter_mut().for_each(|p| *p *= full);
        return grey(pixels, width, height);
    };

    if photometric == 3 {
        let DecodingResult::U8(indices) = result else {
            bail!("Unsupported TIFF palette");
        };
        let map = tags(decoder, 320);
        let shift = if map.iter().any(|shade| *shade > 255) {
            8
        } else {
            0
        };
        let size = map.len() / 3;
        let rgb = indices
            .into_iter()
            .flat_map(|index| {
                let map = &map;
                (0..3).map(move |band| {
                    let shade = map.get(band * size + usize::from(index)).unwrap_or(&0);
                    (shade >> shift) as u8
                })
            })
            .collect();
        return coloured(rgb, width, height);
    }

    let data = if planes > 1 {
        woven(result, samples)
    } else {
        result
    };
    from_decoded(color, data, width, height)
}

fn shaded(decoder: &mut Decoder<Source>) -> Result<DynamicImage> {
    let (width, height) = decoder.dimensions()?;
    let color = decoder.colortype()?;
    let mut data = DecodingResult::U8(Vec::new());
    decoder.read_image_to_buffer(&mut data)?;
    if tag(decoder, 284) == Some(2) && color.num_samples() > 1 {
        data = woven(data, usize::from(color.num_samples()));
    }
    from_decoded(color, data, width, height)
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
    let tiled = !tags_u64(decoder, 324).is_empty();
    let mut image = match compression {
        2..=4 if tag(decoder, 277).unwrap_or(1) == 1 => faxed(decoder, compression)?,
        5 if tiled && tag(decoder, 317).unwrap_or(1) != 3 => tiled_lzw(path, decoder)?,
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

pub(crate) fn tiff_frames(
    path: &Path,
    mut each: impl FnMut(usize, f32, Open<'_>) -> Result<()>,
) -> Result<()> {
    let mut decoder = Decoder::new(BufReader::new(File::open(path)?))?;
    let (mut frame, mut page) = (0, 0);
    loop {
        let more = decoder.more_images();
        let preview = tag(&mut decoder, 254).unwrap_or(0) & 1 == 1;
        if !preview || (page == 0 && !more) {
            let mut ratio = stretch(&mut decoder);
            if matches!(tag(&mut decoder, 274), Some(5..=8)) {
                ratio = 1.0 / ratio;
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_tiff_lzw(data: &[u8]) -> Vec<u8> {
        // Minimal spec-compliant TIFF MSB LZW encoder for deterministic test fixtures.
        let mut out = Vec::new();
        let mut bit_buf: u32 = 0;
        let mut bit_len: u32 = 0;
        let mut push = |code: u16, bits: u32, out: &mut Vec<u8>| {
            bit_buf = (bit_buf << bits) | u32::from(code);
            bit_len += bits;
            while bit_len >= 8 {
                bit_len -= 8;
                out.push(((bit_buf >> bit_len) & 0xff) as u8);
            }
        };
        let mut table: std::collections::HashMap<(u16, u8), u16> = std::collections::HashMap::new();
        let mut next_code: u16 = 258;
        let mut code_bits: u32 = 9;
        push(256, code_bits, &mut out);
        if let Some((&first, rest)) = data.split_first() {
            let mut prefix = u16::from(first);
            for &byte in rest {
                if let Some(&code) = table.get(&(prefix, byte)) {
                    prefix = code;
                } else {
                    push(prefix, code_bits, &mut out);
                    if next_code < 4094 {
                        table.insert((prefix, byte), next_code);
                        next_code += 1;
                        if next_code == (1u16 << code_bits) && code_bits < 12 {
                            code_bits += 1;
                        }
                    } else {
                        push(256, code_bits, &mut out);
                        table.clear();
                        next_code = 258;
                        code_bits = 9;
                    }
                    prefix = u16::from(byte);
                }
            }
            push(prefix, code_bits, &mut out);
        }
        push(257, code_bits, &mut out);
        if bit_len > 0 {
            out.push(((bit_buf << (8 - bit_len)) & 0xff) as u8);
        }
        out
    }

    fn write_test_tiled_lzw(
        path: &Path,
        (w, h): (u32, u32),
        (tw, th): (u32, u32),
        pixels: &[u8],
        predictor: u16,
        dpi: Option<(u32, u32)>,
        truncate_last: bool,
    ) {
        let tx_n = w.div_ceil(tw);
        let ty_n = h.div_ceil(th);
        let mut tiles = Vec::new();
        for ty in 0..ty_n {
            for tx in 0..tx_n {
                let mut tile = vec![255u8; (tw * th * 3) as usize];
                for row in 0..th.min(h - ty * th) {
                    let kept_w = tw.min(w - tx * tw) as usize;
                    let src = ((ty * th + row) * w + tx * tw) as usize * 3;
                    let dst = (row * tw) as usize * 3;
                    tile[dst..dst + kept_w * 3].copy_from_slice(&pixels[src..src + kept_w * 3]);
                }
                if predictor == 2 {
                    let stride = (tw * 3) as usize;
                    for row in 0..th as usize {
                        let base = row * stride;
                        for col in (3..stride).rev() {
                            tile[base + col] = tile[base + col].wrapping_sub(tile[base + col - 3]);
                        }
                    }
                }
                let mut enc = encode_tiff_lzw(&tile);
                if truncate_last && tx + 1 == tx_n && ty + 1 == ty_n {
                    enc.truncate(2);
                }
                tiles.push(enc);
            }
        }
        let mut entries: Vec<(u16, u16, u32, u32)> = vec![
            (256, 4, 1, w),
            (257, 4, 1, h),
            (258, 3, 3, 0),
            (259, 3, 1, 5),
            (262, 3, 1, 2),
            (277, 3, 1, 3),
            (284, 3, 1, 1),
            (317, 3, 1, u32::from(predictor)),
            (322, 4, 1, tw),
            (323, 4, 1, th),
            (324, 4, tiles.len() as u32, 0),
            (325, 4, tiles.len() as u32, 0),
        ];
        if dpi.is_some() {
            entries.push((282, 5, 1, 0));
            entries.push((283, 5, 1, 0));
            entries.sort_by_key(|e| e.0);
        }
        let ifd_off = 8u32;
        let mut extra_off = ifd_off + 2 + entries.len() as u32 * 12 + 4;
        let bps_off = extra_off;
        extra_off += 6;
        let xres_off = extra_off;
        if dpi.is_some() {
            extra_off += 8;
        }
        let yres_off = extra_off;
        if dpi.is_some() {
            extra_off += 8;
        }
        let offs_off = extra_off;
        if tiles.len() > 1 {
            extra_off += tiles.len() as u32 * 4;
        }
        let cnts_off = extra_off;
        if tiles.len() > 1 {
            extra_off += tiles.len() as u32 * 4;
        }
        let mut tile_offs = Vec::new();
        let mut cur = extra_off;
        for t in &tiles {
            tile_offs.push(cur);
            cur += t.len() as u32;
        }
        let mut buf = Vec::new();
        buf.extend_from_slice(b"II");
        buf.extend_from_slice(&42u16.to_le_bytes());
        buf.extend_from_slice(&ifd_off.to_le_bytes());
        buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        for (tag_id, typ, cnt, val) in entries {
            let v = match tag_id {
                258 => bps_off,
                282 => xres_off,
                283 => yres_off,
                324 => {
                    if tiles.len() == 1 {
                        tile_offs[0]
                    } else {
                        offs_off
                    }
                }
                325 => {
                    if tiles.len() == 1 {
                        tiles[0].len() as u32
                    } else {
                        cnts_off
                    }
                }
                _ => val,
            };
            buf.extend_from_slice(&tag_id.to_le_bytes());
            buf.extend_from_slice(&typ.to_le_bytes());
            buf.extend_from_slice(&cnt.to_le_bytes());
            buf.extend_from_slice(&v.to_le_bytes());
        }
        buf.extend_from_slice(&0u32.to_le_bytes());
        for _ in 0..3 {
            buf.extend_from_slice(&8u16.to_le_bytes());
        }
        if let Some((xr, yr)) = dpi {
            buf.extend_from_slice(&xr.to_le_bytes());
            buf.extend_from_slice(&1u32.to_le_bytes());
            buf.extend_from_slice(&yr.to_le_bytes());
            buf.extend_from_slice(&1u32.to_le_bytes());
        }
        if tiles.len() > 1 {
            for off in &tile_offs {
                buf.extend_from_slice(&off.to_le_bytes());
            }
            for t in &tiles {
                buf.extend_from_slice(&(t.len() as u32).to_le_bytes());
            }
        }
        for t in tiles {
            buf.extend_from_slice(&t);
        }
        std::fs::write(path, buf).unwrap();
    }

    #[test]
    fn tiled_lzw_with_edge_tiles_predictor2_and_rational_fax_ratio_decode_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let (w, h) = (100u32, 80u32);
        let mut pixels = vec![0u8; (w * h * 3) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize * 3;
                pixels[i] = ((x * 3) % 256) as u8;
                pixels[i + 1] = ((y * 5) % 256) as u8;
                pixels[i + 2] = ((x + y) % 256) as u8;
            }
        }
        for predictor in [1u16, 2u16] {
            let file = dir.path().join(format!("tiled_p{predictor}.tif"));
            write_test_tiled_lzw(
                &file,
                (w, h),
                (64, 64),
                &pixels,
                predictor,
                Some((204, 98)),
                false,
            );
            let mut decoded = None;
            let mut got_ratio = 0.0f32;
            tiff_frames(&file, |_page, ratio, open| {
                got_ratio = ratio;
                decoded = Some(open()?);
                Ok(())
            })
            .unwrap();
            let img = decoded.unwrap().to_rgb8();
            assert_eq!(img.dimensions(), (w, h));
            assert_eq!(img.as_raw(), &pixels);
            assert!(
                (got_ratio - 204.0 / 98.0).abs() < 0.01,
                "expected rational fax ratio ~2.08, got {got_ratio}"
            );
        }
        let bad = dir.path().join("corrupt.tif");
        write_test_tiled_lzw(&bad, (w, h), (64, 64), &pixels, 1, None, true);
        let err = tiff_frames(&bad, |_page, _ratio, open| {
            let _ = open()?;
            Ok(())
        });
        assert!(err.is_err(), "truncated LZW tile must fail cleanly");
    }
}
