// A TFLite file as far as a small int8 image network needs it (178-DRV-0183): the first subgraph's tensors and its
// operators in their order. FlatBuffers read in place, every offset checked: what is not there reads as its default, what
// lies outside the file as nothing. Written from the schema (tensorflow/lite/schema/schema.fbs), field numbers beside use.
use alloc::vec::Vec;

/// An int8 or int32 tensor: its constant bytes (none for one a run makes), one scale and zero point or one a channel.
pub struct Tensor<'a> { pub shape: Vec<u32>, pub kind: u8, pub data: &'a [u8], pub scales: Vec<f32>, pub zeros: Vec<i64> }
pub const INT32: u8 = 2;
pub const INT8: u8 = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { AveragePool, Conv, DepthwiseConv, Reshape, Softmax, Other(i32) }
/// An operator: its tensors by number, and those of its options the converter asks for.
#[derive(Debug)]
pub struct Op { pub kind: Kind, pub inputs: Vec<usize>, pub output: usize, pub same: bool, pub stride: (u32, u32), pub filter: (u32, u32), pub activation: u8, pub beta: f32 }
pub const RELU: u8 = 1;
pub const RELU6: u8 = 3;

pub struct Model<'a> { pub tensors: Vec<Tensor<'a>>, pub ops: Vec<Op>, pub input: usize, pub output: usize }

#[derive(Clone, Copy)]
struct Table<'a> { file: &'a [u8], at: usize }
fn bytes<const N: usize>(file: &[u8], at: usize) -> Option<[u8; N]> { file.get(at..at.checked_add(N)?)?.try_into().ok() }
fn u32_at(file: &[u8], at: usize) -> Option<u32> { bytes(file, at).map(u32::from_le_bytes) }
fn follow(file: &[u8], at: usize) -> Option<usize> { at.checked_add(u32_at(file, at)? as usize) }
impl<'a> Table<'a> {
    // Where field `n` lies, or none when the table leaves it out.
    fn field(&self, n: usize) -> Option<usize> {
        let vtable = usize::try_from(self.at as i64 - i32::from_le_bytes(bytes(self.file, self.at)?) as i64).ok()?;
        let size = u16::from_le_bytes(bytes(self.file, vtable)?) as usize;
        if 4 + 2 * n + 2 > size { return None; }
        match u16::from_le_bytes(bytes(self.file, vtable + 4 + 2 * n)?) { 0 => None, offset => Some(self.at + offset as usize) }
    }
    fn u8(&self, n: usize) -> u8 { self.field(n).and_then(|at| self.file.get(at)).copied().unwrap_or(0) }
    fn u32(&self, n: usize) -> u32 { self.field(n).and_then(|at| u32_at(self.file, at)).unwrap_or(0) }
    fn table(&self, n: usize) -> Option<Table<'a>> { Some(Table { file: self.file, at: follow(self.file, self.field(n)?)? }) }
    // A vector's elements of `size` bytes, all within the file; none given: an empty one.
    fn vector(&self, n: usize, size: usize) -> &'a [u8] {
        let read = || { let at = follow(self.file, self.field(n)?)?; self.file.get(at + 4..)?.get(..(u32_at(self.file, at)? as usize).checked_mul(size)?) };
        read().unwrap_or(&[])
    }
    fn words(&self, n: usize) -> impl Iterator<Item = [u8; 4]> + 'a { self.vector(n, 4).chunks_exact(4).map(|w| [w[0], w[1], w[2], w[3]]) }
    fn tables(&self, n: usize) -> Vec<Table<'a>> {
        let Some(at) = self.field(n).and_then(|at| follow(self.file, at)) else { return Vec::new() };
        (0..self.vector(n, 4).len() / 4).filter_map(|i| Some(Table { file: self.file, at: follow(self.file, at + 4 + 4 * i)? })).collect()
    }
}

impl<'a> Model<'a> {
    /// The model in `file`, or none for a file that is not one or whose tensor and operator numbers do not hold.
    pub fn read(file: &'a [u8]) -> Option<Model<'a>> {
        if file.get(4..8)? != b"TFL3" { return None; }
        let model = Table { file, at: follow(file, 0)? };
        // Model: 1 operator codes, 2 subgraphs, 4 buffers. OperatorCode: 0 the old byte, 3 the builtin code.
        let codes: Vec<i32> = model.tables(1).iter().map(|c| (c.u8(0) as i8 as i32).max(c.u32(3) as i32)).collect();
        let (buffers, graph) = (model.tables(4), *model.tables(2).first()?);
        // SubGraph: 0 tensors, 1 inputs, 2 outputs, 3 operators. Tensor: 0 shape, 1 type, 2 buffer, 4 quantization.
        let tensors: Vec<Tensor> = graph.tables(0).iter().map(|t| {
            let quantization = t.table(4); // 2 scales, 3 zero points
            Tensor { shape: t.words(0).map(u32::from_le_bytes).collect(), kind: t.u8(1), data: buffers.get(t.u32(2) as usize).map_or(&[], |b| b.vector(0, 1)),
                scales: quantization.map_or(Vec::new(), |q| q.words(2).map(f32::from_le_bytes).collect()),
                zeros: quantization.map_or(Vec::new(), |q| q.vector(3, 8).chunks_exact(8).map(|z| i64::from_le_bytes(z.try_into().unwrap_or_default())).collect()) }
        }).collect();
        let tensor = |w: [u8; 4]| Some(u32::from_le_bytes(w) as usize).filter(|&n| n < tensors.len());
        let mut ops = Vec::new();
        for o in graph.tables(3) {
            // Operator: 0 the code's index, 1 inputs, 2 outputs, 4 options.
            let kind = match codes.get(o.u32(0) as usize)? { 1 => Kind::AveragePool, 3 => Kind::Conv, 4 => Kind::DepthwiseConv, 22 => Kind::Reshape, 25 => Kind::Softmax, &n => Kind::Other(n) };
            let options = o.table(4);
            let (byte, word) = (|n| options.map_or(0, |t| t.u8(n)), |n| options.map_or(0, |t| t.u32(n)));
            // Conv2DOptions: 0 padding, 1 and 2 strides, 3 activation; DepthwiseConv2DOptions: 4 activation (3 the depth
            // multiplier, which the shapes tell too); Pool2DOptions: 3 and 4 the filter, 5 activation; SoftmaxOptions: 0 beta.
            let activation = match kind { Kind::Conv => byte(3), Kind::DepthwiseConv => byte(4), Kind::AveragePool => byte(5), _ => 0 };
            ops.push(Op { kind, inputs: o.words(1).map(tensor).collect::<Option<_>>()?, output: tensor(o.words(2).next()?)?, same: byte(0) == 0, stride: (word(1), word(2)), filter: (word(3), word(4)), activation, beta: f32::from_bits(word(0)) });
        }
        let (input, output) = (tensor(graph.words(1).next()?)?, tensor(graph.words(2).next()?)?);
        Some(Model { tensors, ops, input, output })
    }
}
