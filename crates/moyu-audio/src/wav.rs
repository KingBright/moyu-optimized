use std::path::Path;

/// Stereo floating-point audio buffer (normalized [-1.0, 1.0]).
#[derive(Debug, Clone)]
pub struct StereoBuffer {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub sample_rate: u32,
}

impl StereoBuffer {
    pub fn len(&self) -> usize {
        self.left.len()
    }

    pub fn is_empty(&self) -> bool {
        self.left.is_empty()
    }

    pub fn resample(&self, target_sr: u32) -> Self {
        if self.sample_rate == target_sr || self.left.is_empty() || self.sample_rate == 0 {
            return self.clone();
        }
        let ratio = self.sample_rate as f64 / target_sr as f64;
        let out_len = ((self.left.len() as f64 / ratio).round() as usize).max(1);
        let mut left = Vec::with_capacity(out_len);
        let mut right = Vec::with_capacity(out_len);
        let max_i = self.left.len() - 1;
        for i in 0..out_len {
            let pos = i as f64 * ratio;
            let idx = (pos.floor() as usize).min(max_i);
            let next = (idx + 1).min(max_i);
            let frac = (pos - idx as f64) as f32;
            left.push(self.left[idx] + (self.left[next] - self.left[idx]) * frac);
            right.push(self.right[idx] + (self.right[next] - self.right[idx]) * frac);
        }
        Self { left, right, sample_rate: target_sr }
    }
}

/// Pure-Rust RIFF/WAVE decoder supporting PCM 8/16/24-bit and IEEE float 32-bit (mono/stereo).
pub fn decode_wav(bytes: &[u8]) -> Result<StereoBuffer, String> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE file".into());
    }
    let mut audio_format = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut data_slice: Option<&[u8]> = None;

    let mut pos = 12usize;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        let end = (pos + size).min(bytes.len());
        if id == b"fmt " && end - pos >= 16 {
            audio_format = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]);
            channels = u16::from_le_bytes([bytes[pos + 2], bytes[pos + 3]]);
            sample_rate = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap());
            bits_per_sample = u16::from_le_bytes([bytes[pos + 14], bytes[pos + 15]]);
        } else if id == b"data" {
            data_slice = Some(&bytes[pos..end]);
        }
        pos = end + (size & 1);
    }

    let data = data_slice.ok_or_else(|| "missing WAV data chunk".to_string())?;
    if channels == 0 || sample_rate == 0 {
        return Err("invalid WAV fmt chunk".into());
    }
    let ch = channels as usize;
    let bps = (bits_per_sample / 8) as usize;
    if bps == 0 {
        return Err("unsupported WAV bit depth".into());
    }
    let frame_bytes = ch * bps;
    let frames = data.len() / frame_bytes;
    let mut left = Vec::with_capacity(frames);
    let mut right = Vec::with_capacity(frames);

    let read_sample = |off: usize| -> f32 {
        match (audio_format, bits_per_sample) {
            (1, 16) => i16::from_le_bytes([data[off], data[off + 1]]) as f32 / 32768.0,
            (1, 24) => {
                let b0 = data[off] as i32;
                let b1 = (data[off + 1] as i32) << 8;
                let b2 = (data[off + 2] as i8 as i32) << 16;
                (b0 | b1 | b2) as f32 / 8_388_608.0
            }
            (1, 8) => (data[off] as f32 - 128.0) / 128.0,
            (3, 32) => f32::from_le_bytes(data[off..off + 4].try_into().unwrap()),
            _ => 0.0,
        }
    };

    for f in 0..frames {
        let base = f * frame_bytes;
        let l = read_sample(base);
        let r = if ch >= 2 { read_sample(base + bps) } else { l };
        left.push(l);
        right.push(r);
    }

    Ok(StereoBuffer { left, right, sample_rate })
}

pub fn load_wav_file(path: &Path) -> Option<StereoBuffer> {
    let bytes = std::fs::read(path).ok()?;
    decode_wav(&bytes).ok()
}
