use super::weights::Weights;
use anyhow::Result;
use ndarray::{Array1, Array2, ArrayView2, ArrayView5, Axis, Slice};

pub(super) const WIDTH: usize = 512;
pub(super) const MAX_TAGS: usize = 1024;
const WIDE: usize = 1024;
const VOCABULARY: usize = 13;
pub(super) const LAYERS: usize = 6;
pub(super) const HEADS: usize = 8;
pub(super) const SPAN: usize = WIDTH / HEADS;

struct Linear {
    weight: Array2<f32>,
    bias: Array1<f32>,
}

impl Linear {
    fn apply(&self, input: &Array2<f32>) -> Array2<f32> {
        input.dot(&self.weight) + &self.bias
    }
}

struct Norm {
    scale: Array1<f32>,
    shift: Array1<f32>,
}

impl Norm {
    fn apply(&self, mut input: Array2<f32>) -> Array2<f32> {
        for mut row in input.rows_mut() {
            let mean = row.sum() / WIDTH as f32;
            row -= mean;
            let spread = (row.dot(&row) / WIDTH as f32 + 1e-5).sqrt();
            row /= spread;
            row *= &self.scale;
            row += &self.shift;
        }
        input
    }
}

struct Layer {
    query: Linear,
    key: Linear,
    value: Linear,
    join: Linear,
    look: Linear,
    gather: Linear,
    widen: Linear,
    narrow: Linear,
    norms: [Norm; 3],
}

pub(super) struct Decoder {
    embedding: Array2<f32>,
    positions: Array2<f32>,
    layers: Vec<Layer>,
    output: Linear,
}

pub(super) struct Progress {
    keys: Vec<Array2<f32>>,
    values: Vec<Array2<f32>>,
}

impl Default for Progress {
    fn default() -> Self {
        let room = || {
            (0..LAYERS)
                .map(|_| Array2::zeros((MAX_TAGS, WIDTH)))
                .collect()
        };
        Self {
            keys: room(),
            values: room(),
        }
    }
}

fn span(head: usize) -> Slice {
    Slice::from(head * SPAN..(head + 1) * SPAN)
}

fn columns(whole: ArrayView2<'_, f32>, head: usize) -> ArrayView2<'_, f32> {
    whole.slice_axis_move(Axis(1), span(head))
}

fn attend<'a>(
    query: &Array2<f32>,
    memory: impl Fn(usize) -> (ArrayView2<'a, f32>, ArrayView2<'a, f32>),
    past: Option<usize>,
) -> Array2<f32> {
    let mut result = Array2::zeros(query.dim());
    let scale = 1.0 / (SPAN as f32).sqrt();
    for head in 0..HEADS {
        let (keys, values) = memory(head);
        let mut scores = columns(query.view(), head).dot(&keys.t());
        for (i, mut row) in scores.rows_mut().into_iter().enumerate() {
            let visible = past.map_or(row.len(), |past| past + i + 1);
            let (mut seen, mut later) = row.view_mut().split_at(Axis(0), visible);
            later.fill(0.0);
            let top = seen.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            seen.mapv_inplace(|v| ((v - top) * scale).exp());
            let total = seen.sum();
            seen /= total;
        }
        result
            .slice_axis_mut(Axis(1), span(head))
            .assign(&scores.dot(&values));
    }
    result
}

fn page<'a>(memory: &'a ArrayView5<'_, f32>, layer: usize, head: usize) -> ArrayView2<'a, f32> {
    memory
        .index_axis(Axis(0), layer)
        .index_axis_move(Axis(0), 0)
        .index_axis_move(Axis(0), head)
}

impl Decoder {
    pub(super) fn read(model: &[u8]) -> Result<Self> {
        let mut weights = Weights::read(model)?;
        let mut layers = Vec::with_capacity(LAYERS);
        for index in 0..LAYERS {
            let at = |name: &str| format!("layers.{index}.{name}");
            let query = weights.next_vector(WIDTH)?;
            let key = weights.next_vector(WIDTH)?;
            let value = weights.next_vector(WIDTH)?;
            let mut linear = |bias: Array1<f32>, from: usize, to: usize| -> Result<Linear> {
                Ok(Linear {
                    weight: weights.next_matrix(from, to)?,
                    bias,
                })
            };
            let (query, key, value) = (
                linear(query, WIDTH, WIDTH)?,
                linear(key, WIDTH, WIDTH)?,
                linear(value, WIDTH, WIDTH)?,
            );
            let mut linear = |bias: &str, from: usize, to: usize| -> Result<Linear> {
                Ok(Linear {
                    bias: weights.vector(&at(bias), to)?,
                    weight: weights.next_matrix(from, to)?,
                })
            };
            let join = linear("self_attn.out_proj.bias", WIDTH, WIDTH)?;
            let look = Linear {
                bias: weights.next_vector(WIDTH)?,
                weight: weights.next_matrix(WIDTH, WIDTH)?,
            };
            let mut linear = |bias: &str, from: usize, to: usize| -> Result<Linear> {
                Ok(Linear {
                    bias: weights.vector(&at(bias), to)?,
                    weight: weights.next_matrix(from, to)?,
                })
            };
            let gather = linear("multihead_attn.out_proj.bias", WIDTH, WIDTH)?;
            let widen = linear("linear1.bias", WIDTH, WIDE)?;
            let narrow = linear("linear2.bias", WIDE, WIDTH)?;
            let mut norm = |place: u8| -> Result<Norm> {
                Ok(Norm {
                    scale: weights.vector(&at(&format!("norm{place}.weight")), WIDTH)?,
                    shift: weights.vector(&at(&format!("norm{place}.bias")), WIDTH)?,
                })
            };
            let norms = [norm(1)?, norm(2)?, norm(3)?];
            layers.push(Layer {
                query,
                key,
                value,
                join,
                look,
                gather,
                widen,
                narrow,
                norms,
            });
        }
        Ok(Self {
            embedding: weights.matrix("embedding.weight", VOCABULARY, WIDTH)?,
            positions: weights.matrix("pos_enc.pe", MAX_TAGS, WIDTH)?,
            output: Linear {
                weight: weights
                    .matrix("fc.weight", VOCABULARY, WIDTH)?
                    .reversed_axes(),
                bias: weights.vector("fc.bias", VOCABULARY)?,
            },
            layers,
        })
    }

    pub(super) fn advance(
        &self,
        tags: &[usize],
        past: usize,
        memory: (&ArrayView5<'_, f32>, &ArrayView5<'_, f32>),
        progress: &mut Progress,
    ) -> Array2<f32> {
        let count = tags.len();
        let mut state = Array2::zeros((count, WIDTH));
        for (i, (mut row, tag)) in state.rows_mut().into_iter().zip(tags).enumerate() {
            row += &self.embedding.row(*tag);
            row += &self.positions.row(past + i);
        }
        for (index, layer) in self.layers.iter().enumerate() {
            let (keys, values) = (&mut progress.keys[index], &mut progress.values[index]);
            let fresh = Slice::from(past..past + count);
            keys.slice_axis_mut(Axis(0), fresh)
                .assign(&layer.key.apply(&state));
            values
                .slice_axis_mut(Axis(0), fresh)
                .assign(&layer.value.apply(&state));
            let known = Slice::from(..past + count);
            let (keys, values) = (
                keys.slice_axis(Axis(0), known),
                values.slice_axis(Axis(0), known),
            );
            let own = attend(
                &layer.query.apply(&state),
                |head| (columns(keys, head), columns(values, head)),
                Some(past),
            );
            state = layer.norms[0].apply(state + layer.join.apply(&own));
            let seen = attend(
                &layer.look.apply(&state),
                |head| (page(memory.0, index, head), page(memory.1, index, head)),
                None,
            );
            state = layer.norms[1].apply(state + layer.gather.apply(&seen));
            let mut wide = layer.widen.apply(&state);
            wide.mapv_inplace(|v| v.max(0.0));
            state = layer.norms[2].apply(state + layer.narrow.apply(&wide));
        }
        state
    }

    pub(super) fn choices(&self, state: &Array2<f32>) -> Vec<usize> {
        self.output
            .apply(state)
            .rows()
            .into_iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .fold((0, f32::NEG_INFINITY), |best, (i, v)| {
                        if *v > best.1 { (i, *v) } else { best }
                    })
                    .0
            })
            .collect()
    }
}
