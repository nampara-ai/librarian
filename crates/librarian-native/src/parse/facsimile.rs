use fax::{
    BitReader,
    maps::{Mode, black, mode, white},
};
use std::convert::Infallible;

#[derive(Clone, Copy, PartialEq)]
pub enum Scheme {
    Aligned,
    Lines { mixed: bool },
    Continuous,
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
}

impl BitReader for Bits<'_> {
    type Error = Infallible;

    fn peek(&self, bits: u8) -> Option<u16> {
        let byte =
            |offset: usize| u32::from(self.data.get(self.at / 8 + offset).copied().unwrap_or(0));
        let window = (byte(0) << 16 | byte(1) << 8 | byte(2)) << (8 + self.at % 8);
        Some((window >> 16 >> (16 - u32::from(bits))) as u16)
    }

    fn consume(&mut self, bits: u8) -> Result<(), Infallible> {
        self.at += usize::from(bits);
        Ok(())
    }

    fn bits_to_byte_boundary(&self) -> u8 {
        ((8 - self.at % 8) % 8) as u8
    }
}

impl Bits<'_> {
    fn spent(&self) -> bool {
        self.at >= self.data.len() * 8
    }

    fn ahead(&self) -> bool {
        self.peek(11) == Some(0)
    }

    fn marker(&mut self) -> bool {
        if self.peek(9) != Some(0) {
            return false;
        }
        while !self.spent() {
            self.at += 1;
            if self.data[(self.at - 1) / 8] & (128 >> ((self.at - 1) % 8)) != 0 {
                break;
            }
        }
        true
    }

    fn run(&mut self, dark: bool) -> Option<usize> {
        let mut length = 0;
        loop {
            let part = usize::from(if dark {
                black::decode(self)?
            } else {
                white::decode(self)?
            });
            length += part;
            if part < 64 {
                return Some(length);
            }
        }
    }

    fn plain(&mut self, width: usize) -> Option<Vec<usize>> {
        let (mut line, mut at, mut dark) = (Vec::new(), 0, false);
        while at < width {
            at += self.run(dark)?;
            line.push(at);
            dark = !dark;
        }
        Some(line)
    }

    fn relative(&mut self, above: &[usize], width: usize) -> Option<Vec<usize>> {
        let (mut line, mut at, mut dark) = (Vec::new(), None, false);
        while at.unwrap_or(0) < width {
            let turn = (usize::from(dark)..above.len())
                .step_by(2)
                .find(|turn| at.is_none_or(|at| above[*turn] > at))
                .unwrap_or(above.len());
            let edge = |turn: usize| above.get(turn).copied().unwrap_or(width);
            match mode::decode(self)? {
                Mode::Pass => at = Some(edge(turn + 1)),
                Mode::Vertical(shift) => {
                    let next = edge(turn).checked_add_signed(isize::from(shift))?;
                    if next < at.unwrap_or(0) {
                        return None;
                    }
                    line.push(next);
                    at = Some(next);
                    dark = !dark;
                }
                Mode::Horizontal => {
                    let first = at.unwrap_or(0) + self.run(dark)?;
                    let second = first + self.run(!dark)?;
                    line.extend([first, second]);
                    at = Some(second);
                }
                Mode::Extension | Mode::EOF => return None,
            }
        }
        Some(line)
    }
}

fn settled(line: &[usize], width: usize) -> Vec<usize> {
    let mut edges: Vec<usize> = Vec::new();
    for edge in line {
        if edges.last() == Some(edge) {
            edges.pop();
        } else if *edge < width {
            edges.push(*edge);
        }
    }
    edges
}

pub fn read(data: &[u8], width: usize, height: usize, scheme: Scheme) -> Vec<u8> {
    let mut bits = Bits { data, at: 0 };
    let mut pixels = vec![255; width * height];
    let mut above: Vec<usize> = Vec::new();
    for row in pixels.chunks_exact_mut(width) {
        let line = match scheme {
            Scheme::Aligned => {
                bits.at = bits.at.next_multiple_of(8);
                bits.plain(width)
            }
            Scheme::Continuous => bits.relative(&above, width),
            Scheme::Lines { mixed } => {
                let marked = bits.marker();
                let plain = !mixed || bits.peek(1) == Some(1);
                bits.at += usize::from(mixed);
                if marked && bits.ahead() {
                    break;
                }
                if plain {
                    bits.plain(width)
                } else {
                    bits.relative(&above, width)
                }
            }
        };
        match line {
            Some(line) => above = settled(&line, width),
            None if matches!(scheme, Scheme::Lines { .. }) => {
                while !bits.spent() && !bits.ahead() {
                    bits.at += 1;
                }
            }
            None => break,
        }
        for dark in above.chunks(2) {
            row[dark[0]..dark.get(1).copied().unwrap_or(width)].fill(0);
        }
        if bits.spent() {
            break;
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    use fax::{Color, VecWriter, encoder::Encoder};

    #[test]
    fn encoded_lines_are_read_back_and_damage_is_contained() {
        let (width, height) = (300, 40);
        let dark = |x: usize, y: usize| (x * 7 + y * y * 3) % 61 < 9 + y % 5 || x + y == 299;
        let mut encoder = Encoder::new(VecWriter::new());
        for y in 0..height {
            let line = (0..width).map(|x| {
                if dark(x, y) {
                    Color::Black
                } else {
                    Color::White
                }
            });
            encoder.encode_line(line, width as u16).unwrap();
        }
        let mut data = encoder.finish().unwrap().finish();
        let pixels = read(&data, width, height, Scheme::Continuous);
        for (at, pixel) in pixels.iter().enumerate() {
            assert_eq!(*pixel == 0, dark(at % width, at / width), "pixel {at}");
        }
        for scheme in [
            Scheme::Aligned,
            Scheme::Lines { mixed: false },
            Scheme::Lines { mixed: true },
            Scheme::Continuous,
        ] {
            for at in 0..data.len() {
                data[at] ^= 0x5a;
                assert_eq!(read(&data, width, height, scheme).len(), width * height);
            }
        }
    }
}
