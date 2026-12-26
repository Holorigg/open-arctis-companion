//! Bit-exact Rust port of `libDspConfig.so` (`com.realsil.sdk.bbpro.DspConfig`).
//!
//! Covers all 9 biquad filter types (including custom PeakFilter type 0, RBJ CookBook type 5,
//! LowPass linear gain clamp `[-12, 6]`, AllPass `a2 = 1.0` stored quirk), numerator normalization,
//! Q1.30 coefficient quantization, Q12 global-gain header, `AssembleModuleData` packet packing,
//! 101-pass `BiquadCorrect`, and `ReverseCalEqCoef` decoding.

use std::f64::consts::{LN_10, PI, SQRT_2};

#[derive(Debug, Clone, Copy, Default)]
pub struct BiquadFilter {
    pub order: i32,
    pub scale: f64,
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a0: f64,
    pub a1: f64,
    pub a2: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuantizedStageQ30 {
    pub b0: i32,
    pub b1: i32,
    pub b2: i32,
    pub a1: i32,
    pub a2: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalculatedEqResult {
    pub header_word: u32,
    pub stages: Vec<QuantizedStageQ30>,
    pub packed_packet: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct ParsedEq {
    pub stage_num: usize,
    pub global_gain_db: f64,
    pub sample_rate: i32,
    pub accuracy: i32,
    pub freqs: [f64; 10],
    pub gains: [f64; 10],
    pub qs: [f64; 10],
    pub biquad_types: [i32; 10],
}

#[derive(Debug, Clone)]
pub struct BiquadCorrectResult {
    pub corrected_gains: Vec<f64>,
    pub initial_response_db: Vec<f64>,
    pub final_response_db: Vec<f64>,
}

#[inline]
pub fn db_to_linear(db: f64) -> f64 {
    10.0_f64.powf(db / 20.0)
}

#[inline]
pub fn linear_to_db(x: f64) -> f64 {
    x.log10() * 20.0
}

/// Exact port of `SignedQuant(double x, int bits, int frac)` using AArch64 `FRINTA`
/// (round to nearest, ties away from zero — identical to `f64::round` in Rust).
#[inline]
pub fn signed_quant(x: f64, bits: i32, frac: i32) -> i32 {
    let frac = frac.min(bits - 1);
    let bits = bits.min(32);
    let scale = (2.0_f64).powi(frac);
    let mut y = (x * scale).round();
    let lim = (2.0_f64).powi(bits - 1);
    if y >= lim {
        y = lim - 1.0;
    } else if y <= -lim {
        y = -lim;
    }
    y as i64 as i32
}

#[inline]
pub fn round_to_int(x: f64) -> i32 {
    (x + 0.5).trunc() as i32
}

#[inline]
pub fn round_gain(x: f64) -> f32 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    ((sign * ((x.abs() + 0.005) * 10.0).trunc()) / 10.0) as f32
}

fn normalize_numerator(f: &mut BiquadFilter) {
    let ab0 = f.b0.abs();
    let ab1 = f.b1.abs();
    let ab2 = f.b2.abs();
    if ab0 >= 2.0 || ab1 >= 2.0 || ab2 >= 2.0 {
        let mut scale = if f.b0.is_nan() { 0.0 } else { ab0 };
        if ab1 > scale {
            scale = ab1;
        }
        if ab2 > scale {
            scale = ab2;
        }
        f.scale = scale;
        f.b0 /= scale;
        f.b1 /= scale;
        f.b2 /= scale;
    } else {
        f.scale = 1.0;
    }
}

/// Type 0 / fallback: custom `PeakFilter`.
pub fn peak_filter(g: f64, freq: f64, q: f64, fs: f64) -> BiquadFilter {
    let w0 = 2.0 * PI * freq / fs;
    let denom_g = if g < 1.0 { 2.0 * g } else { 2.0 };
    let alpha = w0 / (denom_g * q);
    let beta = ((1.0 - alpha) * -0.5) / (alpha + 1.0);
    let d4 = beta.mul_add(0.5, 0.25);
    let b0 = 2.0 * ((g - 1.0).mul_add(d4, 0.5));
    let b1 = -2.0 * w0.cos() * (0.5 - beta);
    let b2 = 2.0 * (-(g - 1.0) * d4 - beta);
    let mut f = BiquadFilter {
        order: 2,
        scale: 1.0,
        b0,
        b1,
        b2,
        a0: 1.0,
        a1: b1,
        a2: -2.0 * beta,
    };
    normalize_numerator(&mut f);
    f
}

/// Type 1: `ShelvingLPFilter` (RBJ low shelf).
pub fn shelving_lp_filter(g: f64, freq: f64, q: f64, fs: f64) -> BiquadFilter {
    let a = g.sqrt();
    let w0 = 2.0 * PI * freq / fs;
    let cos_w = w0.cos();
    let sin_w = w0.sin();
    let alpha = sin_w / (2.0 * q);
    let t_sa = a.sqrt() + a.sqrt();
    let ap = a + 1.0;
    let am = a - 1.0;
    let v3 = ap + cos_w * am;
    let v13 = ap - cos_w * am;
    let den = v3 + alpha * t_sa;
    let mut f = BiquadFilter {
        order: 2,
        scale: 1.0,
        b0: a * (v13 + alpha * t_sa) / den,
        b1: (2.0 * a) * (am - cos_w * ap) / den,
        b2: a * (v13 - alpha * t_sa) / den,
        a0: 1.0,
        a1: -2.0 * (am + cos_w * ap) / den,
        a2: (v3 - alpha * t_sa) / den,
    };
    normalize_numerator(&mut f);
    f
}

/// Type 2: `ShelvingHPFilter` (RBJ high shelf).
pub fn shelving_hp_filter(g: f64, freq: f64, q: f64, fs: f64) -> BiquadFilter {
    let a = g.sqrt();
    let w0 = 2.0 * PI * freq / fs;
    let cos_w = w0.cos();
    let sin_w = w0.sin();
    let alpha = sin_w / (2.0 * q);
    let t_sa = a.sqrt() + a.sqrt();
    let ap = a + 1.0;
    let am = a - 1.0;
    let v3 = ap - cos_w * am;
    let v12 = ap + cos_w * am;
    let v7 = am - cos_w * ap;
    let den = v3 + alpha * t_sa;
    let mut f = BiquadFilter {
        order: 2,
        scale: 1.0,
        b0: a * (v12 + alpha * t_sa) / den,
        b1: -2.0 * a * (am + cos_w * ap) / den,
        b2: a * (v12 - alpha * t_sa) / den,
        a0: 1.0,
        a1: (v7 + v7) / den,
        a2: (v3 - alpha * t_sa) / den,
    };
    normalize_numerator(&mut f);
    f
}

/// Type 3: `LowPassFilter` order 2 (includes observed linear gain clamp `[-12.0, 6.0]`).
pub fn low_pass_filter(g: f64, freq: f64, fs: f64) -> BiquadFilter {
    let fc = freq.clamp(20.0, 20000.0);
    let gc = g.clamp(-12.0, 6.0);
    let t = (PI * fc / fs).tan();
    let d = t.mul_add(t, SQRT_2.mul_add(t, 1.0));
    let b0 = gc * t * t / d;
    let mut f = BiquadFilter {
        order: 2,
        scale: 1.0,
        b0,
        b1: 2.0 * b0,
        b2: b0,
        a0: 1.0,
        a1: -2.0 * (1.0 - t * t) / d,
        a2: (1.0 - SQRT_2 * t + t * t) / d,
    };
    normalize_numerator(&mut f);
    f
}

/// Type 4: `HighPassFilter` order 2 (no linear gain clamp).
pub fn high_pass_filter(g: f64, freq: f64, fs: f64) -> BiquadFilter {
    let fc = freq.clamp(20.0, 20000.0);
    let t = (PI * fc / fs).tan();
    let d = t.mul_add(t, SQRT_2.mul_add(t, 1.0));
    let mut f = BiquadFilter {
        order: 2,
        scale: 1.0,
        b0: g / d,
        b1: -2.0 * g / d,
        b2: g / d,
        a0: 1.0,
        a1: -2.0 * (1.0 - t * t) / d,
        a2: (1.0 - SQRT_2 * t + t * t) / d,
    };
    normalize_numerator(&mut f);
    f
}

/// Type 5: `PeakFilterCookBook` (standard RBJ peaking EQ).
pub fn peak_filter_cookbook(g: f64, freq: f64, q: f64, fs: f64) -> BiquadFilter {
    let a = g.sqrt();
    let w0 = 2.0 * PI * freq / fs;
    let cos_w = w0.cos();
    let alpha = w0.sin() / (2.0 * q);
    let den = 1.0 + alpha / a;
    let b1 = (-2.0 * cos_w) / den;
    let mut f = BiquadFilter {
        order: 2,
        scale: 1.0,
        b0: (1.0 + alpha * a) / den,
        b1,
        b2: (1.0 - alpha * a) / den,
        a0: 1.0,
        a1: b1,
        a2: (1.0 - alpha / a) / den,
    };
    normalize_numerator(&mut f);
    f
}

/// Type 6: `BandPassFilter` (constant-0-dB-peak BPF scaled by linear G).
pub fn band_pass_filter(g: f64, freq: f64, q: f64, fs: f64) -> BiquadFilter {
    let t = (PI * freq / fs).tan();
    let den = t + q * t * t + q;
    let mut f = BiquadFilter {
        order: 2,
        scale: 1.0,
        b0: (t / den) * g,
        b1: 0.0,
        b2: (-t / den) * g,
        a0: 1.0,
        a1: 2.0 * q * (t * t - 1.0) / den,
        a2: (t * t * q - t + q) / den,
    };
    normalize_numerator(&mut f);
    f
}

/// Type 7: `BandRejectFilter` (notch scaled by linear G).
pub fn band_reject_filter(g: f64, freq: f64, q: f64, fs: f64) -> BiquadFilter {
    let t = (PI * freq / fs).tan();
    let den = t + q * t * t + q;
    let a1 = 2.0 * q * (t * t - 1.0) / den;
    let a2 = (t * t * q - t + q) / den;
    let b0 = (q * (t * t + 1.0) / den) * g;
    let mut f = BiquadFilter {
        order: 2,
        scale: 1.0,
        b0,
        b1: a1 * g,
        b2: b0,
        a0: 1.0,
        a1,
        a2,
    };
    normalize_numerator(&mut f);
    f
}

/// Type 8: `AllPassFilter` order 2 (reproduces observed stored `a2 = 1.0` quirk).
pub fn all_pass_filter(g: f64, freq: f64, q: f64, fs: f64) -> BiquadFilter {
    let t = (PI * freq / fs).tan();
    let den = t + q * t * t + q;
    let a1 = 2.0 * q * (t * t - 1.0) / den;
    let a2c = (t * t * q - t + q) / den;
    let mut f = BiquadFilter {
        order: 2,
        scale: 1.0,
        b0: g * a2c,
        b1: g * a1,
        b2: g,
        a0: 1.0,
        a1,
        a2: 1.0, // Observed quirk in libDspConfig.so (both arm64 & armv7)
    };
    normalize_numerator(&mut f);
    f
}

/// `FilterCoefFix` — rounds `a1, b1, a2, b2` (not `b0`) to multiples of `2^-frac` (`frac = 30`).
pub fn filter_coef_fix(f: &mut BiquadFilter, frac: i32) {
    let scale = (2.0_f64).powi(frac);
    if f.order >= 1 {
        f.a1 = (f.a1 * scale).round() / scale;
        f.b1 = (f.b1 * scale).round() / scale;
    }
    if f.order >= 2 {
        f.a2 = (f.a2 * scale).round() / scale;
        f.b2 = (f.b2 * scale).round() / scale;
    }
}

/// Supported JNI sample rates for `AssembleModuleData`.
pub fn jni_module_index(sample_rate: f64) -> Option<u32> {
    if sample_rate == 16000.0 {
        Some(6)
    } else if sample_rate == 44100.0 {
        Some(7)
    } else if sample_rate == 48000.0 {
        Some(8)
    } else if sample_rate == 96000.0 {
        Some(9)
    } else if sample_rate == 192000.0 {
        Some(10)
    } else {
        None
    }
}

/// Exact port of `DspConfig.calculateEq` + `AssembleModuleData`.
pub fn calculate_eq(
    sample_rate: f64,
    global_gain_db: f64,
    gains_db: &[f64],
    freqs_hz: &[f64],
    qs: &[f64],
    biquad_types: &[i32],
) -> Result<CalculatedEqResult, String> {
    let stage_num = gains_db.len();
    if stage_num == 0 || stage_num > 10 {
        return Err(format!("stage_num must be 1..=10, got {stage_num}"));
    }
    if freqs_hz.len() < stage_num || qs.len() < stage_num || biquad_types.len() < stage_num {
        return Err("input arrays shorter than stage_num".into());
    }
    if jni_module_index(sample_rate).is_none() {
        return Err(format!("unsupported JNI sample rate: {sample_rate}"));
    }

    let mut global_linear = db_to_linear(global_gain_db);
    let mut stages = Vec::with_capacity(stage_num);

    for i in 0..stage_num {
        let g = db_to_linear(gains_db[i]);
        let mut flt = match biquad_types[i] {
            1 => shelving_lp_filter(g, freqs_hz[i], qs[i], sample_rate),
            2 => shelving_hp_filter(g, freqs_hz[i], qs[i], sample_rate),
            3 => low_pass_filter(g, freqs_hz[i], sample_rate),
            4 => high_pass_filter(g, freqs_hz[i], sample_rate),
            5 => peak_filter_cookbook(g, freqs_hz[i], qs[i], sample_rate),
            6 => band_pass_filter(g, freqs_hz[i], qs[i], sample_rate),
            7 => band_reject_filter(g, freqs_hz[i], qs[i], sample_rate),
            8 => all_pass_filter(g, freqs_hz[i], qs[i], sample_rate),
            _ => peak_filter(g, freqs_hz[i], qs[i], sample_rate),
        };
        filter_coef_fix(&mut flt, 30);
        global_linear *= flt.scale;

        stages.push(QuantizedStageQ30 {
            b0: signed_quant(flt.b0, 32, 30),
            b1: signed_quant(flt.b1, 32, 30),
            b2: signed_quant(flt.b2, 32, 30),
            a1: signed_quant(flt.a1, 32, 30),
            a2: signed_quant(flt.a2, 32, 30),
        });
    }

    let q_gain = signed_quant(global_linear, 24, 12);
    let header_word = ((stage_num as u32) & 0x0f) | (((q_gain as u32) << 8) & 0xffff_ff00) | 0x40;

    let len_b = (8 + 20 * stage_num) as u16;
    let payload_len = (len_b as usize) + 4; // lenA(2) + lenB(2) + lenB bytes
    let word_count = ((payload_len + 3) >> 2) as u16;

    let mut packet = Vec::with_capacity(4 + payload_len);
    packet.extend_from_slice(&0x1002_u16.to_le_bytes());
    packet.extend_from_slice(&(word_count & 0x3fff).to_le_bytes());
    packet.extend_from_slice(&0u16.to_le_bytes()); // lenA = 0
    packet.extend_from_slice(&len_b.to_le_bytes());
    packet.extend_from_slice(&0u32.to_le_bytes()); // entry +0x6c zero bytes
    packet.extend_from_slice(&header_word.to_le_bytes());
    for st in &stages {
        packet.extend_from_slice(&st.b0.to_le_bytes());
        packet.extend_from_slice(&st.b1.to_le_bytes());
        packet.extend_from_slice(&st.b2.to_le_bytes());
        packet.extend_from_slice(&st.a1.to_le_bytes());
        packet.extend_from_slice(&st.a2.to_le_bytes());
    }

    Ok(CalculatedEqResult {
        header_word,
        stages,
        packed_packet: packet,
    })
}

/// Evaluate single filter response (dB) at frequency `freq_hz` (`GetFltResp`).
pub fn filter_response_db(flt: &BiquadFilter, freq_hz: f64, fs: f64) -> f64 {
    let w = 2.0 * PI * freq_hz / fs;
    let cos1 = w.cos();
    let sin1 = w.sin();
    let cos2 = (2.0 * w).cos();
    let sin2 = (2.0 * w).sin();
    let n_re = flt.b0 + flt.b1 * cos1 + flt.b2 * cos2;
    let n_im = -(flt.b1 * sin1 + flt.b2 * sin2);
    let d_re = 1.0 + flt.a1 * cos1 + flt.a2 * cos2;
    let d_im = -(flt.a1 * sin1 + flt.a2 * sin2);
    let num = n_re * n_re + n_im * n_im;
    let den = d_re * d_re + d_im * d_im;
    10.0 * (flt.scale * flt.scale * (num / den) + 1e-10).log10()
}

/// Exact port of `BiquadCorrect` (101 iterative correction passes using `PeakFilter` type 0).
pub fn correct_gains(
    fs: f64,
    gains_db: &[f64],
    freqs_hz: &[f64],
    qs: &[f64],
) -> Result<BiquadCorrectResult, String> {
    let n = gains_db.len();
    if n == 0 || n > 10 {
        return Err(format!("n must be 1..=10, got {n}"));
    }
    let mut gains_out = gains_db.to_vec();
    let mut resp = vec![vec![0.0_f64; n]; n];

    for i in 0..n {
        let flt = peak_filter(db_to_linear(gains_db[i]), freqs_hz[i], qs[i], fs);
        for j in 0..n {
            resp[i][j] = filter_response_db(&flt, freqs_hz[j], fs);
        }
    }

    let mut initial_resp = vec![0.0_f64; n];
    for j in 0..n {
        let mut s = 0.0;
        for row in &resp {
            s += row[j];
        }
        initial_resp[j] = s;
    }

    for _pass in 0..101 {
        let mut worst_j = 0usize;
        let mut worst_err = -1.0_f64;
        let mut worst_sum = 0.0_f64;
        for j in 0..n {
            let mut s = 0.0;
            for row in &resp {
                s += row[j];
            }
            let err = (s - gains_db[j]).abs();
            if err > worst_err {
                worst_err = err;
                worst_j = j;
                worst_sum = s;
            }
        }
        let delta = (gains_db[worst_j] - worst_sum).clamp(-1.0, 1.0);
        gains_out[worst_j] = (gains_out[worst_j] + delta).clamp(-24.0, 24.0);
        let flt = peak_filter(
            db_to_linear(gains_out[worst_j]),
            freqs_hz[worst_j],
            qs[worst_j],
            fs,
        );
        for k in 0..n {
            resp[worst_j][k] = filter_response_db(&flt, freqs_hz[k], fs);
        }
    }

    let mut final_resp = vec![0.0_f64; n];
    for j in 0..n {
        let mut s = 0.0;
        for row in &resp {
            s += row[j];
        }
        final_resp[j] = s;
    }

    Ok(BiquadCorrectResult {
        corrected_gains: gains_out,
        initial_response_db: initial_resp,
        final_response_db: final_resp,
    })
}

/// Exact port of `ReverseCalEqCoef` / `parseEq` on `EqWrapper.eqData` (header + 20*n stage bytes).
pub fn parse_eq_data(eq_data: &[u8], sample_rate: i32) -> Result<ParsedEq, String> {
    if eq_data.len() < 4 {
        return Err("eq_data shorter than 4 bytes".into());
    }
    let header = u32::from_le_bytes(eq_data[0..4].try_into().unwrap());
    let stage_num = ((header & 0x0f) as usize).min(10);
    if eq_data.len() < 4 + stage_num * 20 {
        return Err("eq_data truncated for stage count".into());
    }

    let g24 = ((header as i32) >> 8) as f32;
    let linear_global = if stage_num == 0 {
        1.0_f64
    } else {
        (g24 * 2.0_f32.powi(-12)) as f64
    };
    let global_gain_db = round_gain(linear_global.ln() * 20.0 / LN_10) as f64;

    let mut freqs = [0.0; 10];
    let mut gains = [0.0; 10];
    let mut qs = [1.0; 10];
    let biquad_types = [0; 10];
    let fs = sample_rate as f64;

    for i in 0..stage_num {
        let base = 4 + i * 20;
        let q_b0 = i32::from_le_bytes(eq_data[base..base + 4].try_into().unwrap());
        let q_a1 = i32::from_le_bytes(eq_data[base + 12..base + 16].try_into().unwrap());
        let q_a2 = i32::from_le_bytes(eq_data[base + 16..base + 20].try_into().unwrap());

        let scale_q30 = 2.0_f32.powi(-30);
        let b0 = ((q_b0 as f32) * scale_q30) as f64;
        let a1 = ((q_a1 as f32) * scale_q30) as f64;
        let a2 = ((q_a2 as f32) * scale_q30) as f64;

        let d = -a2 * 0.5;
        let cosw = ((-a1 * 0.5) / (0.5 - d)).clamp(-1.0, 1.0);
        let freq_i = round_to_int(cosw.acos() * fs / (2.0 * PI));
        let g_rec = (b0 * 0.5 - 0.5) / (d * 0.5 + 0.25) + 1.0;
        let gain_i = round_gain(g_rec.ln() * 20.0 / LN_10) as f64;
        let alpha_r = (0.5 + d) / (0.5 - d);
        let m = if g_rec < 1.0 { g_rec } else { 1.0 };
        let omega_f = (freq_i as f32) * 6.2831855_f32 / (sample_rate as f32);
        let q_i = round_gain((omega_f as f64) / ((alpha_r + alpha_r) * m)) as f64;

        freqs[i] = freq_i as f64;
        gains[i] = gain_i;
        qs[i] = q_i;
    }

    Ok(ParsedEq {
        stage_num,
        global_gain_db,
        sample_rate,
        accuracy: 0x4000,
        freqs,
        gains,
        qs,
        biquad_types,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct VectorsFile {
        vectors: Vec<TestVector>,
    }

    #[derive(Deserialize)]
    struct TestVector {
        id: String,
        input: VecInput,
        output: VecOutput,
    }

    #[derive(Deserialize)]
    struct VecInput {
        #[serde(rename = "sampleRate")]
        sample_rate: f64,
        #[serde(rename = "globalGainDb")]
        global_gain_db: f64,
        #[serde(rename = "gainsDb")]
        gains_db: Vec<f64>,
        #[serde(rename = "freqHz")]
        freq_hz: Vec<f64>,
        q: Vec<f64>,
        #[serde(rename = "biquadType")]
        biquad_type: Vec<i32>,
    }

    #[derive(Deserialize)]
    struct VecOutput {
        #[serde(rename = "headerWordU32")]
        header_word_u32: u32,
        #[serde(rename = "packedBytesHex")]
        packed_bytes_hex: String,
        #[serde(rename = "quantizedStagesQ30")]
        quantized_stages: Vec<VecStage>,
        #[serde(rename = "correctGains")]
        correct_gains: Vec<f64>,
        #[serde(rename = "correctGainsInitialResponseDb")]
        initial_resp: Vec<f64>,
        #[serde(rename = "correctGainsFinalResponseDb")]
        final_resp: Vec<f64>,
    }

    #[derive(Deserialize)]
    struct VecStage {
        b0: i32,
        b1: i32,
        b2: i32,
        a1: i32,
        a2: i32,
    }

    fn hex_lower(bytes: &[u8]) -> String {
        let mut s = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            s.push_str(&format!("{b:02x}"));
        }
        s
    }

    #[test]
    fn verify_all_21_dsp_test_vectors_exact() {
        let raw = include_str!("../../assets/data/dsp_test_vectors.json");
        let parsed: VectorsFile = serde_json::from_str(raw).expect("valid dsp_test_vectors.json");
        assert_eq!(parsed.vectors.len(), 21);

        for v in &parsed.vectors {
            let res = calculate_eq(
                v.input.sample_rate,
                v.input.global_gain_db,
                &v.input.gains_db,
                &v.input.freq_hz,
                &v.input.q,
                &v.input.biquad_type,
            )
            .unwrap_or_else(|e| panic!("vector {} failed: {e}", v.id));

            assert_eq!(
                res.header_word, v.output.header_word_u32,
                "header mismatch on {}",
                v.id
            );
            assert_eq!(
                res.stages.len(),
                v.output.quantized_stages.len(),
                "stage len mismatch on {}",
                v.id
            );
            for (idx, (got, exp)) in res
                .stages
                .iter()
                .zip(v.output.quantized_stages.iter())
                .enumerate()
            {
                assert_eq!(got.b0, exp.b0, "b0 mismatch on {} stage {idx}", v.id);
                assert_eq!(got.b1, exp.b1, "b1 mismatch on {} stage {idx}", v.id);
                assert_eq!(got.b2, exp.b2, "b2 mismatch on {} stage {idx}", v.id);
                assert_eq!(got.a1, exp.a1, "a1 mismatch on {} stage {idx}", v.id);
                assert_eq!(got.a2, exp.a2, "a2 mismatch on {} stage {idx}", v.id);
            }
            assert_eq!(
                hex_lower(&res.packed_packet),
                v.output.packed_bytes_hex,
                "packed bytes mismatch on {}",
                v.id
            );

            let cg = correct_gains(
                v.input.sample_rate,
                &v.input.gains_db,
                &v.input.freq_hz,
                &v.input.q,
            )
            .unwrap_or_else(|e| panic!("correct_gains {} failed: {e}", v.id));

            for (i, (&got, &exp)) in cg
                .corrected_gains
                .iter()
                .zip(v.output.correct_gains.iter())
                .enumerate()
            {
                assert!(
                    (got - exp).abs() < 1e-9,
                    "correctGains[{i}] mismatch on {}: got={got} exp={exp}",
                    v.id
                );
            }
            for (i, (&got, &exp)) in cg
                .initial_response_db
                .iter()
                .zip(v.output.initial_resp.iter())
                .enumerate()
            {
                assert!(
                    (got - exp).abs() < 1e-9,
                    "initialResp[{i}] mismatch on {}: got={got} exp={exp}",
                    v.id
                );
            }
            for (i, (&got, &exp)) in cg
                .final_response_db
                .iter()
                .zip(v.output.final_resp.iter())
                .enumerate()
            {
                assert!(
                    (got - exp).abs() < 1e-9,
                    "finalResp[{i}] mismatch on {}: got={got} exp={exp}",
                    v.id
                );
            }
        }
    }

    #[test]
    fn roundtrip_type0_parse_eq() {
        let res = calculate_eq(48000.0, 0.0, &[6.0], &[1000.0], &[2.0], &[0]).unwrap();
        let parsed = parse_eq_data(&res.packed_packet[12..], 48000).unwrap();
        assert_eq!(parsed.stage_num, 1);
        assert_eq!(parsed.freqs[0], 1000.0);
        assert!((parsed.gains[0] - 6.0).abs() < 0.11);
        assert!((parsed.qs[0] - 2.0).abs() < 0.11);
    }
}
