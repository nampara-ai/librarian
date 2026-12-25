use anyhow::{Context, Result, bail, ensure};
use ndarray::{Array1, Array2};
use std::collections::BTreeMap;

const GRAPH: u64 = 7;
const INITIALIZER: u64 = 5;
const DIMENSION: u64 = 1;
const ELEMENT: u64 = 2;
const NAME: u64 = 8;
const RAW: u64 = 9;
const FLOAT: u64 = 1;

enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn number(&mut self) -> Result<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let (byte, rest) = self.0.split_first().context("Truncated model file")?;
            self.0 = rest;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        bail!("Malformed model file")
    }

    fn bytes(&mut self, length: usize) -> Result<&'a [u8]> {
        let (taken, rest) = self
            .0
            .split_at_checked(length)
            .context("Truncated model file")?;
        self.0 = rest;
        Ok(taken)
    }

    fn next(&mut self) -> Result<Option<(u64, Value<'a>)>> {
        if self.0.is_empty() {
            return Ok(None);
        }
        let key = self.number()?;
        let value = match key & 7 {
            0 => Value::Number(self.number()?),
            1 => Value::Bytes(self.bytes(8)?),
            2 => {
                let length = usize::try_from(self.number()?)?;
                Value::Bytes(self.bytes(length)?)
            }
            5 => Value::Bytes(self.bytes(4)?),
            _ => bail!("Malformed model file"),
        };
        Ok(Some((key >> 3, value)))
    }
}

struct Tensor {
    shape: Vec<usize>,
    values: Vec<f32>,
}

pub(super) struct Weights {
    named: BTreeMap<String, Tensor>,
    ordered: std::vec::IntoIter<Tensor>,
}

fn tensor(bytes: &[u8]) -> Result<Option<(String, Tensor)>> {
    let mut fields = Fields(bytes);
    let (mut shape, mut name, mut raw, mut element) = (Vec::new(), "", None, 0);
    while let Some((field, value)) = fields.next()? {
        match (field, value) {
            (DIMENSION, Value::Number(n)) => shape.push(usize::try_from(n)?),
            (ELEMENT, Value::Number(n)) => element = n,
            (NAME, Value::Bytes(b)) => name = std::str::from_utf8(b)?,
            (RAW, Value::Bytes(b)) => raw = Some(b),
            _ => {}
        }
    }
    let Some(raw) = raw.filter(|_| element == FLOAT) else {
        return Ok(None);
    };
    let values: Vec<f32> = raw
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    ensure!(
        values.len() == shape.iter().product::<usize>(),
        "Unexpected tensor size in the model file"
    );
    Ok(Some((name.to_owned(), Tensor { shape, values })))
}

impl Weights {
    pub(super) fn read(model: &[u8]) -> Result<Self> {
        let mut named = BTreeMap::new();
        let mut numbered = BTreeMap::new();
        let mut fields = Fields(model);
        while let Some((field, value)) = fields.next()? {
            let (GRAPH, Value::Bytes(graph)) = (field, value) else {
                continue;
            };
            let mut nodes = Fields(graph);
            while let Some((field, value)) = nodes.next()? {
                let (INITIALIZER, Value::Bytes(bytes)) = (field, value) else {
                    continue;
                };
                let Some((name, tensor)) = tensor(bytes)? else {
                    continue;
                };
                let number = name
                    .strip_prefix("onnx::")
                    .and_then(|n| n.rsplit_once('_'))
                    .and_then(|(_, n)| n.parse::<u32>().ok());
                match number {
                    Some(number) if tensor.values.len() > 1 => {
                        numbered.insert(number, tensor);
                    }
                    Some(_) => {}
                    None => {
                        named.insert(name, tensor);
                    }
                }
            }
        }
        Ok(Self {
            named,
            ordered: numbered.into_values().collect::<Vec<_>>().into_iter(),
        })
    }

    pub(super) fn matrix(&mut self, name: &str, rows: usize, cols: usize) -> Result<Array2<f32>> {
        let tensor = self
            .named
            .remove(name)
            .with_context(|| format!("The table model has no {name}"))?;
        Ok(Array2::from_shape_vec((rows, cols), tensor.values)?)
    }

    pub(super) fn vector(&mut self, name: &str, length: usize) -> Result<Array1<f32>> {
        Ok(self
            .matrix(name, 1, length)?
            .into_shape_with_order(length)?)
    }

    pub(super) fn next_matrix(&mut self, rows: usize, cols: usize) -> Result<Array2<f32>> {
        let tensor = self
            .ordered
            .next()
            .context("The table model is incomplete")?;
        ensure!(
            tensor.shape == [rows, cols],
            "Unexpected tensor shape in the table model"
        );
        Ok(Array2::from_shape_vec((rows, cols), tensor.values)?)
    }

    pub(super) fn next_vector(&mut self, length: usize) -> Result<Array1<f32>> {
        let tensor = self
            .ordered
            .next()
            .context("The table model is incomplete")?;
        ensure!(
            tensor.shape == [length],
            "Unexpected tensor shape in the table model"
        );
        Ok(Array1::from_vec(tensor.values))
    }
}
