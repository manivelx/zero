//! The Parakeet encoder's 24 layers on a Phoenix NPU.
//!
//! The compiled NPU program and its buffer layout come from the `model-v1`
//! release of AbhiramJayasankar/ryzenai-npu-lab (MIT). After any error the
//! engine must exit: a failed NPU run is never retried.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::Path;

#[repr(C)]
struct Raw {
    _private: [u8; 0],
}

extern "C" {
    fn zx_open(name: *mut c_char, name_len: usize, err: *mut c_char, len: usize) -> *mut Raw;
    fn zx_load(h: *mut Raw, xclbin: *const c_char, err: *mut c_char, len: usize) -> c_int;
    fn zx_buffer(
        h: *mut Raw,
        bytes: usize,
        instructions: c_int,
        err: *mut c_char,
        len: usize,
    ) -> c_int;
    fn zx_map(h: *mut Raw, buffer: c_int, err: *mut c_char, len: usize) -> *mut c_void;
    fn zx_sync(h: *mut Raw, buffer: c_int, to_device: c_int, err: *mut c_char, len: usize)
        -> c_int;
    fn zx_run(
        h: *mut Raw,
        insts: c_int,
        insts_bytes: u32,
        ctrl: c_int,
        weights: c_int,
        pos: c_int,
        io: c_int,
        timeout_ms: u32,
        err: *mut c_char,
        len: usize,
    ) -> c_int;
}

/// Encoder frames the program handles at once (10.24 s of audio).
pub const MAX_FRAMES: usize = 128;
/// Width of one frame.
pub const WIDTH: usize = 1024;
const RUN_TIMEOUT_MS: u32 = 20_000;

struct Message([u8; 512]);

impl Message {
    fn new() -> Self {
        Self([0; 512])
    }
    fn ptr(&mut self) -> *mut c_char {
        self.0.as_mut_ptr().cast()
    }
    fn text(&self) -> String {
        CStr::from_bytes_until_nul(&self.0)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// bfloat16, rounding to nearest even.
fn bf16(value: f32) -> u16 {
    let bits = value.to_bits();
    (bits.wrapping_add(0x7fff + ((bits >> 16) & 1)) >> 16) as u16
}

fn from_bf16(bits: u16) -> f32 {
    f32::from_bits(u32::from(bits) << 16)
}

struct Layout {
    rec: usize,
    aux: usize,
    stride: usize,
    input: usize,
    output: usize,
    ctrl: usize,
    weights: usize,
    pos: usize,
    io: usize,
    parts: usize,
}

impl Layout {
    fn read(bundle: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(bundle.join("manifest.json"))
            .map_err(|e| format!("model manifest: {e}"))?;
        let manifest: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| format!("model manifest: {e}"))?;
        let layout = &manifest["layout"];
        let get = |value: &serde_json::Value| {
            value
                .as_u64()
                .and_then(|v| usize::try_from(v).ok())
                .ok_or_else(|| "model manifest: layout is incomplete".to_owned())
        };
        let field = |name: &str| get(&layout[name]);
        let length = |name: &str| get(&layout["lens"][name]);
        let found = Self {
            rec: field("REC")?,
            aux: field("AUX")?,
            stride: field("S")?,
            input: field("FX")?,
            output: field("FY")?,
            ctrl: length("ctrl")?,
            weights: length("weights")?,
            pos: length("pos")?,
            io: length("io")?,
            parts: field("parts")?,
        };
        let fits = field("D")? == WIDTH
            && field("TPAD")? == MAX_FRAMES
            && found.input + WIDTH <= found.stride
            && found.output + WIDTH <= found.stride
            && found.aux + 2 <= found.io
            && found.rec + (MAX_FRAMES + 8) * found.stride <= found.io;
        fits.then_some(found)
            .ok_or_else(|| "model manifest: unexpected layout".into())
    }
}

/// Lives as long as the engine process; the process exit releases the NPU.
pub struct Npu {
    raw: *mut Raw,
    layout: Layout,
    ctrl: c_int,
    weights: c_int,
    pos: c_int,
    io: c_int,
    io_address: *mut u16,
    insts: Vec<(c_int, u32)>,
}

impl Npu {
    pub fn load(bundle: &Path) -> Result<Self, String> {
        let layout = Layout::read(bundle)?;
        let (mut name, mut err) = (Message::new(), Message::new());
        // SAFETY: both buffers are valid for the lengths passed.
        let raw = unsafe { zx_open(name.ptr(), 512, err.ptr(), 512) };
        if raw.is_null() {
            return Err(format!("cannot open the NPU: {}", err.text()));
        }
        let name = name.text();
        if !["npu1", "Phoenix", "Hawk"].iter().any(|n| name.contains(n)) {
            return Err(format!(
                "{name}: this NPU program is for Phoenix / Hawk Point"
            ));
        }
        let xclbin = CString::new(
            bundle
                .join("encoder.xclbin")
                .into_os_string()
                .into_encoded_bytes(),
        )
        .map_err(|_| "model path contains a NUL byte")?;
        // SAFETY: `raw` is open and `xclbin` is NUL-terminated.
        if unsafe { zx_load(raw, xclbin.as_ptr(), err.ptr(), 512) } != 0 {
            return Err(format!("cannot load the NPU program: {}", err.text()));
        }
        let mut npu = Self {
            raw,
            layout,
            ctrl: 0,
            weights: 0,
            pos: 0,
            io: 0,
            io_address: std::ptr::null_mut(),
            insts: Vec::new(),
        };
        npu.ctrl = npu
            .filled(npu.layout.ctrl * 2, &bundle.join("ctrl.bin"), false)?
            .0;
        npu.weights = npu
            .filled(npu.layout.weights * 2, &bundle.join("weights.bin"), false)?
            .0;
        npu.pos = npu
            .filled(npu.layout.pos * 2, &bundle.join("pos.bin"), false)?
            .0;
        let (io, address) = npu.buffer(npu.layout.io * 2, false)?;
        // SAFETY: the mapping is `io * 2` bytes long.
        unsafe { address.write_bytes(0, npu.layout.io * 2) };
        npu.sync(io, true)?;
        (npu.io, npu.io_address) = (io, address.cast());
        for part in 0..npu.layout.parts {
            let path = bundle.join(format!("insts_{part}.bin"));
            let bytes = std::fs::metadata(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .len();
            let bytes = u32::try_from(bytes).map_err(|_| "instruction file is too large")?;
            let (buffer, _) = npu.filled(bytes as usize, &path, true)?;
            npu.insts.push((buffer, bytes));
        }
        Ok(npu)
    }

    fn buffer(&self, bytes: usize, instructions: bool) -> Result<(c_int, *mut u8), String> {
        let mut err = Message::new();
        // SAFETY: `raw` is open and has its kernel loaded.
        let index = unsafe { zx_buffer(self.raw, bytes, instructions.into(), err.ptr(), 512) };
        if index < 0 {
            return Err(format!("NPU buffer of {} MB: {}", bytes >> 20, err.text()));
        }
        // SAFETY: `index` was just returned by zx_buffer.
        let address = unsafe { zx_map(self.raw, index, err.ptr(), 512) };
        if address.is_null() {
            return Err(format!("cannot map an NPU buffer: {}", err.text()));
        }
        Ok((index, address.cast()))
    }

    fn filled(&self, bytes: usize, path: &Path, instructions: bool) -> Result<(c_int, ()), String> {
        use std::io::Read;
        let (index, address) = self.buffer(bytes, instructions)?;
        // SAFETY: the mapping is `bytes` long and nothing else refers to it.
        let target = unsafe { std::slice::from_raw_parts_mut(address, bytes) };
        let problem = |e: std::io::Error| format!("{}: {e}", path.display());
        let mut file = std::fs::File::open(path).map_err(problem)?;
        if file.metadata().map_err(problem)?.len() != bytes as u64 {
            return Err(format!("{}: wrong size; run setup again", path.display()));
        }
        file.read_exact(target).map_err(problem)?;
        self.sync(index, true)?;
        Ok((index, ()))
    }

    fn sync(&self, buffer: c_int, to_device: bool) -> Result<(), String> {
        let mut err = Message::new();
        // SAFETY: `buffer` belongs to `raw`.
        match unsafe { zx_sync(self.raw, buffer, to_device.into(), err.ptr(), 512) } {
            0 => Ok(()),
            _ => Err(format!("NPU sync: {}", err.text())),
        }
    }

    /// `hidden` is frames x 1024, at most `MAX_FRAMES` frames. Returns the same shape.
    pub fn encode(&mut self, hidden: &[f32]) -> Result<Vec<f32>, String> {
        let frames = hidden.len() / WIDTH;
        if frames == 0 || frames > MAX_FRAMES || !hidden.len().is_multiple_of(WIDTH) {
            return Err(format!(
                "unsupported encoder input of {} values",
                hidden.len()
            ));
        }
        let l = &self.layout;
        // SAFETY: the mapping holds `io` 16-bit values, the NPU is idle, and
        // Layout::read checked that every range below lies inside it.
        let io = unsafe { std::slice::from_raw_parts_mut(self.io_address, l.io) };
        for row in 0..MAX_FRAMES + 8 {
            let start = l.rec + row * l.stride;
            io[start + l.input..start + l.input + WIDTH].fill(0);
            io[start + l.output..start + l.output + WIDTH].fill(0);
        }
        write_frames(io, l, hidden);
        io[l.aux] = frames as u16; // the frame count as a little-endian i32
        io[l.aux + 1] = 0;
        self.sync(self.io, true)?;
        for &(insts, bytes) in &self.insts {
            let mut err = Message::new();
            // SAFETY: all buffers belong to `raw`.
            let state = unsafe {
                zx_run(
                    self.raw,
                    insts,
                    bytes,
                    self.ctrl,
                    self.weights,
                    self.pos,
                    self.io,
                    RUN_TIMEOUT_MS,
                    err.ptr(),
                    512,
                )
            };
            if state != 0 {
                return Err(format!("NPU: {}", err.text()));
            }
        }
        self.sync(self.io, false)?;
        // SAFETY: as above; the run has finished.
        let io = unsafe { std::slice::from_raw_parts(self.io_address, l.io) };
        Ok(read_frames(io, l, frames))
    }
}

fn write_frames(io: &mut [u16], l: &Layout, hidden: &[f32]) {
    for (row, frame) in hidden.as_chunks::<WIDTH>().0.iter().enumerate() {
        let start = l.rec + row * l.stride + l.input;
        for (target, value) in io[start..start + WIDTH].iter_mut().zip(frame) {
            *target = bf16(*value);
        }
    }
}

/// The program leaves the last layer's result in the input column. The other
/// column is its scratch space.
fn read_frames(io: &[u16], l: &Layout, frames: usize) -> Vec<f32> {
    (0..frames)
        .flat_map(|row| {
            let start = l.rec + row * l.stride + l.input;
            io[start..start + WIDTH].iter().map(|v| from_bf16(*v))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_is_read_from_the_input_column() {
        let layout = Layout {
            rec: 4,
            aux: 0,
            stride: 2 * WIDTH,
            input: 0,
            output: WIDTH,
            ctrl: 0,
            weights: 0,
            pos: 0,
            io: 4 + 2 * 2 * WIDTH,
            parts: 1,
        };
        let mut io = vec![0; layout.io];
        let hidden = vec![1.5; 2 * WIDTH];
        write_frames(&mut io, &layout, &hidden);
        assert_eq!(read_frames(&io, &layout, 2), hidden);
    }

    #[test]
    fn bfloat16_rounds_to_even() {
        for v in [0.0_f32, 1.0, -2.5, 100.0] {
            assert_eq!(from_bf16(bf16(v)), v);
        }
        assert_eq!(from_bf16(bf16(1.0 + 1.0 / 256.0)), 1.0);
    }
}
