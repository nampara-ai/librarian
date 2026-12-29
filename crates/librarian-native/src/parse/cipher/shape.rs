//! The reader of single glyph outlines: a small network over the drawn area
//! and the proportions of the glyph. It gives a score for each character.
use super::sketch::Sketch;
use std::sync::LazyLock;

struct Layer {
    /// One row of weights for each output.
    rows: Vec<Vec<f32>>,
    bias: Vec<f32>,
}

pub struct Net {
    /// The characters of the outputs. One more output stands for anything else.
    pub classes: Vec<char>,
    layers: [Layer; 3],
}

pub static NET: LazyLock<Net> = LazyLock::new(|| Net::load(include_bytes!("shapes.bin")));

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> &'a [u8] {
        let (head, rest) = self.0.split_at(count);
        self.0 = rest;
        head
    }
    fn short(&mut self) -> usize {
        usize::from(u16::from_le_bytes(self.take(2).try_into().unwrap()))
    }
    fn reals(&mut self, count: usize) -> Vec<f32> {
        let bytes = self.take(4 * count).chunks_exact(4);
        bytes
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect()
    }
}

impl Layer {
    fn load(bytes: &mut Bytes<'_>) -> Self {
        let (outputs, inputs) = (bytes.short(), bytes.short());
        let scales = bytes.reals(outputs);
        let bias = bytes.reals(outputs);
        let row = |scale: f32| {
            let weights = bytes.take(inputs).iter();
            weights.map(|w| f32::from(*w as i8) * scale).collect()
        };
        Self {
            rows: scales.into_iter().map(row).collect(),
            bias,
        }
    }

    fn run(&self, input: &[f32]) -> Vec<f32> {
        let outputs = self.rows.iter().zip(&self.bias);
        outputs
            .map(|(row, bias)| bias + row.iter().zip(input).map(|(w, x)| w * x).sum::<f32>())
            .collect()
    }
}

impl Net {
    fn load(bytes: &[u8]) -> Self {
        let mut bytes = Bytes(bytes);
        let length = bytes.short();
        let classes = std::str::from_utf8(bytes.take(length)).unwrap();
        Self {
            classes: classes.chars().collect(),
            layers: std::array::from_fn(|_| Layer::load(&mut bytes)),
        }
    }

    /// The logarithm of the likelihood of each class, and of none last.
    pub fn read(&self, sketch: &Sketch) -> Option<Vec<f32>> {
        let mut values = sketch.features()?;
        for (index, layer) in self.layers.iter().enumerate() {
            values = layer.run(&values);
            if index < 2 {
                values.iter_mut().for_each(|v| *v = v.max(0.0));
            }
        }
        let peak = values.iter().copied().fold(f32::MIN, f32::max);
        let total: f32 = values.iter().map(|v| (v - peak).exp()).sum();
        let base = peak + total.ln();
        values.iter_mut().for_each(|v| *v = (*v - base).max(-20.0));
        Some(values)
    }
}
