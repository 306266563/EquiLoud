use crate::iso226;

pub const SECTIONS: usize = 16;
pub const MAX_CHANNELS: usize = 8;

pub const CENTERS: [f32; SECTIONS] = [
    20.0, 31.5, 50.0, 80.0, 125.0, 200.0, 315.0, 500.0, 800.0, 1250.0, 2000.0, 3150.0, 5000.0,
    8000.0, 12500.0, 16000.0,
];

const Q: f32 = 1.5;
const RIDGE: f32 = 0.08;
const PASSES: usize = 3;
const PROBE_DB: f32 = 0.25;
pub const DESIGN_MAX_HZ: f64 = 16000.0;
pub const DESIGN_FLOOR_HZ: f64 = 20.0;

pub const REFERENCE_PHON: f64 = 90.0;
pub const MIN_PHON: f64 = 30.0;
pub const PHON_SLOPE: f64 = 1.5;
pub const MAX_BOOST_DB: f64 = 18.0;
pub const ISO_MAX_BOOST_DB: f64 = 15.0;
pub const DEFAULT_STRENGTH: u8 = 100;

/// 内置音色档位。`Speaker` 是 v0.2.1 的 Harman 外放行为，`Iso` 是 v0.1.1 的
/// 纯等响行为，`Headphone` 是 v0.3 新增的 low shelf + air 耳机草案曲线。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Speaker,
    Iso,
    Headphone,
}

impl Mode {
    pub const fn name(self) -> &'static str {
        match self {
            Mode::Speaker => "speaker",
            Mode::Iso => "iso",
            Mode::Headphone => "headphone",
        }
    }

    pub const fn max_boost_db(self) -> f64 {
        match self {
            Mode::Iso => ISO_MAX_BOOST_DB,
            Mode::Speaker | Mode::Headphone => MAX_BOOST_DB,
        }
    }

    const fn phon_slope(self) -> f64 {
        match self {
            Mode::Iso => 1.0,
            Mode::Speaker | Mode::Headphone => PHON_SLOPE,
        }
    }

    pub fn signature_bands(self) -> &'static [SignatureBand] {
        match self {
            Mode::Speaker => &SIGNATURE,
            Mode::Headphone => &HEADPHONE_SIGNATURE,
            Mode::Iso => &NO_SIGNATURE,
        }
    }
}

/// 音量数字衰减（dB，<= 0）映射到等响模型使用的 phon。
/// 斜率 1.5 让 15 dB 衰减对应 22.5 phon 的听感落差，低音量补偿更明显。
pub fn phon_for_volume(mode: Mode, volume_db: f32) -> f64 {
    (REFERENCE_PHON + mode.phon_slope() * volume_db as f64).clamp(MIN_PHON, REFERENCE_PHON)
}

/// 音色层的音量权重：满音量给 35%，衰减 15 dB 及以上给满 100%。`iso` 无音色层。
pub fn signature_weight(mode: Mode, volume_db: f32) -> f32 {
    if mode.signature_bands().is_empty() {
        return 0.0;
    }
    const FLOOR: f32 = 0.35;
    const FULL_DB: f32 = 15.0;
    (FLOOR + (1.0 - FLOOR) * (volume_db.abs() / FULL_DB).min(1.0)).clamp(FLOOR, 1.0)
}

/// 外放版 Harman 风味：低频味放在手机喇叭真正能推出来的 150–500 Hz，
/// 3 kHz 提人声，9 kHz 高架提通透。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BandKind {
    Peaking,
    LowShelf,
    HighShelf,
}

#[derive(Clone, Copy)]
pub struct SignatureBand {
    pub freq: f32,
    pub q: f32,
    pub gain_db: f32,
    pub kind: BandKind,
}

pub const SIG_SECTIONS: usize = 4;
pub const SIGNATURE: [SignatureBand; SIG_SECTIONS] = [
    // warmth / body / presence / air
    SignatureBand { freq: 180.0, q: 0.8, gain_db: 5.0, kind: BandKind::Peaking },
    SignatureBand { freq: 450.0, q: 1.0, gain_db: 1.5, kind: BandKind::Peaking },
    SignatureBand { freq: 3000.0, q: 1.0, gain_db: 2.0, kind: BandKind::Peaking },
    SignatureBand { freq: 9000.0, q: 0.707, gain_db: 2.5, kind: BandKind::HighShelf },
];

/// 耳机草案曲线（v0.2 PRD 的初始值，不是具体型号的实测校准）。两段之外的
/// `SIG_SECTIONS` 槽位保持旁路，这样 16 + 4 段的实时链路无需按档位改形状。
pub const HEADPHONE_SIGNATURE: [SignatureBand; 2] = [
    SignatureBand { freq: 100.0, q: 0.707, gain_db: 6.0, kind: BandKind::LowShelf },
    SignatureBand { freq: 10000.0, q: 0.707, gain_db: 3.0, kind: BandKind::HighShelf },
];
const NO_SIGNATURE: [SignatureBand; 0] = [];

/// 目标补偿曲线。测试与实现共用同一份，避免两处各写一遍导致验证失真。
///
/// 补偿带限定在 20 Hz..16 kHz：以上频段锚点不可靠，硬提只会在近奈奎斯特处
/// 堆积增益并放大噪声，所以 16k..20k 线性退到 0。
pub fn target_curve_db(
    f: f64,
    reference_phon: f64,
    current_phon: f64,
    max_boost_db: f64,
    max_cut_db: f64,
    nyquist: f64,
) -> f32 {
    if f > nyquist || f < DESIGN_FLOOR_HZ {
        return 0.0;
    }
    let raw = iso226::compensation_db(f, reference_phon, current_phon);
    if !raw.is_finite() {
        return 0.0;
    }
    let taper = if f <= DESIGN_MAX_HZ {
        1.0
    } else {
        1.0 - ((f - DESIGN_MAX_HZ) / (20000.0 - DESIGN_MAX_HZ)).clamp(0.0, 1.0)
    };
    (raw * taper).clamp(max_cut_db, max_boost_db) as f32
}

#[derive(Clone, Copy)]
pub struct Coeffs {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl Coeffs {
    pub const BYPASS: Coeffs = Coeffs {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    pub fn mag_at(&self, freq: f32, sample_rate: f32) -> f32 {
        let w = core::f32::consts::TAU * freq / sample_rate;
        let (s1, s2) = (w.sin(), (2.0 * w).sin());
        let (c1, c2) = (w.cos(), (2.0 * w).cos());
        let num_re = self.b0 + self.b1 * c1 + self.b2 * c2;
        let num_im = -(self.b1 * s1 + self.b2 * s2);
        let den_re = 1.0 + self.a1 * c1 + self.a2 * c2;
        let den_im = -(self.a1 * s1 + self.a2 * s2);
        let num = (num_re * num_re + num_im * num_im).sqrt();
        let den = (den_re * den_re + den_im * den_im).sqrt();
        if den == 0.0 {
            1.0
        } else {
            num / den
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct State {
    pub z1: f32,
    pub z2: f32,
}

impl State {
    #[inline]
    pub fn process(&mut self, c: &Coeffs, x: f32) -> f32 {
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }
}

pub fn peaking(sample_rate: f32, center: f32, q: f32, gain_db: f32) -> Coeffs {
    // Above 0.45*Fs a bell lands past Nyquist and the RBJ alpha changes sign,
    // which puts poles outside the unit circle. Bypass such sections, using
    // the same cutoff as signature_coeffs so low-rate configs stay stable.
    if gain_db.abs() < 1.0e-4 || center >= sample_rate * 0.45 {
        return Coeffs::BYPASS;
    }
    let a = 10f32.powf(gain_db / 40.0);
    let w0 = core::f32::consts::TAU * center / sample_rate;
    let (sin, cos) = (w0.sin(), w0.cos());
    let alpha = sin / (2.0 * q);
    let a0 = 1.0 + alpha / a;
    Coeffs {
        b0: (1.0 + alpha * a) / a0,
        b1: (-2.0 * cos) / a0,
        b2: (1.0 - alpha * a) / a0,
        a1: (-2.0 * cos) / a0,
        a2: (1.0 - alpha / a) / a0,
    }
}

/// RBJ Audio EQ Cookbook low shelf。weight=1 时低频/直流 +6 dB，100 Hz 转折点
/// 约 +3 dB，高频回到 0 dB；Q 越大，转折带越收窄。
pub fn low_shelf(sample_rate: f32, center: f32, q: f32, gain_db: f32) -> Coeffs {
    if gain_db.abs() < 1.0e-4 {
        return Coeffs::BYPASS;
    }
    let a = 10f32.powf(gain_db / 40.0);
    let w0 = core::f32::consts::TAU * center / sample_rate;
    let (sin, cos) = (w0.sin(), w0.cos());
    let alpha = sin / (2.0 * q);
    let beta = 2.0 * a.sqrt() * alpha;
    let a0 = (a + 1.0) + (a - 1.0) * cos + beta;
    Coeffs {
        b0: (a * ((a + 1.0) - (a - 1.0) * cos + beta)) / a0,
        b1: (2.0 * a * ((a - 1.0) - (a + 1.0) * cos)) / a0,
        b2: (a * ((a + 1.0) - (a - 1.0) * cos - beta)) / a0,
        a1: (-2.0 * ((a - 1.0) + (a + 1.0) * cos)) / a0,
        a2: ((a + 1.0) + (a - 1.0) * cos - beta) / a0,
    }
}

pub fn high_shelf(sample_rate: f32, center: f32, q: f32, gain_db: f32) -> Coeffs {
    if gain_db.abs() < 1.0e-4 {
        return Coeffs::BYPASS;
    }
    let a = 10f32.powf(gain_db / 40.0);
    let w0 = core::f32::consts::TAU * center / sample_rate;
    let (sin, cos) = (w0.sin(), w0.cos());
    let alpha = sin / (2.0 * q);
    let beta = 2.0 * a.sqrt() * alpha;
    let a0 = (a + 1.0) - (a - 1.0) * cos + beta;
    Coeffs {
        b0: (a * ((a + 1.0) + (a - 1.0) * cos + beta)) / a0,
        b1: (-2.0 * a * ((a - 1.0) + (a + 1.0) * cos)) / a0,
        b2: (a * ((a + 1.0) + (a - 1.0) * cos - beta)) / a0,
        a1: (2.0 * ((a - 1.0) - (a + 1.0) * cos)) / a0,
        a2: ((a + 1.0) - (a - 1.0) * cos - beta) / a0,
    }
}

/// 档位音色 biquad（最多 4 段），增益按 weight 缩放。采样率过低时对应频段旁路。
pub fn signature_coeffs(mode: Mode, sample_rate: f32, weight: f32) -> [Coeffs; SIG_SECTIONS] {
    let mut out = [Coeffs::BYPASS; SIG_SECTIONS];
    for (i, b) in mode.signature_bands().iter().take(SIG_SECTIONS).enumerate() {
        if b.freq >= sample_rate * 0.45 {
            continue;
        }
        let g = b.gain_db * weight;
        out[i] = match b.kind {
            BandKind::LowShelf => low_shelf(sample_rate, b.freq, b.q, g),
            BandKind::HighShelf => high_shelf(sample_rate, b.freq, b.q, g),
            BandKind::Peaking => peaking(sample_rate, b.freq, b.q, g),
        };
    }
    out
}

/// 签名层的实际幅频响应（dB），按引擎的 biquad 计算，不做近似。
pub fn signature_response_db(mode: Mode, f: f32, sample_rate: f32, weight: f32) -> f32 {
    let c = signature_coeffs(mode, sample_rate, weight);
    let mut db = 0.0f32;
    for i in 0..SIG_SECTIONS {
        db += 20.0 * c[i].mag_at(f, sample_rate).max(1.0e-9).log10();
    }
    db
}

pub struct Design {
    pub coeffs: [Coeffs; SECTIONS],
    pub sig: [Coeffs; SIG_SECTIONS],
    pub preamp_db: f32,
    /// 单段最大提升量，只被 selftest 读取用于报告。
    #[allow(dead_code)]
    pub peak_boost_db: f32,
}

fn solve_ridge(mut a: [[f32; SECTIONS]; SECTIONS], mut b: [f32; SECTIONS], ridge: f32) -> [f32; SECTIONS] {
    for i in 0..SECTIONS {
        a[i][i] += ridge;
    }
    for col in 0..SECTIONS {
        let mut pivot = col;
        let mut best = a[col][col].abs();
        for row in (col + 1)..SECTIONS {
            let v = a[row][col].abs();
            if v > best {
                best = v;
                pivot = row;
            }
        }
        if best < 1.0e-9 {
            continue;
        }
        if pivot != col {
            a.swap(pivot, col);
            b.swap(pivot, col);
        }
        let d = a[col][col];
        for row in (col + 1)..SECTIONS {
            let f = a[row][col] / d;
            if f == 0.0 {
                continue;
            }
            for k in col..SECTIONS {
                a[row][k] -= f * a[col][k];
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = [0f32; SECTIONS];
    for col in (0..SECTIONS).rev() {
        let d = a[col][col];
        if d.abs() < 1.0e-9 {
            x[col] = 0.0;
            continue;
        }
        let mut s = b[col];
        for k in (col + 1)..SECTIONS {
            s -= a[col][k] * x[k];
        }
        x[col] = s / d;
    }
    x
}

pub fn design(
    mode: Mode,
    strength: u8,
    sample_rate: f32,
    reference_phon: f64,
    current_phon: f64,
    max_cut_db: f64,
    sig_weight: f32,
) -> Design {
    let max_boost_db = mode.max_boost_db();
    // 强度只缩放总补偿目标：等响拟合目标与音色层权重同乘 s，档位自身的
    // phon 映射、音量权重曲线和上限不随强度改变。s=100 时乘以 1.0 是精确的。
    let scale = strength.min(100) as f32 / 100.0;
    let nyquist = (sample_rate as f64) * 0.44;
    let lo = max_cut_db as f32;
    let hi = max_boost_db as f32;

    let target_db = |f: f64| -> f32 {
        (target_curve_db(f, reference_phon, current_phon, max_boost_db, max_cut_db, nyquist) * scale)
            .clamp(lo, hi)
    };

    let mut anchors = [0f32; iso226::ANCHOR_COUNT];
    let mut wanted = [0f32; iso226::ANCHOR_COUNT];
    for a in 0..iso226::ANCHOR_COUNT {
        let f = iso226::anchor_frequency(a) as f32;
        anchors[a] = f;
        wanted[a] = target_db(f as f64);
    }

    let mut gains = [0f32; SECTIONS];
    for i in 0..SECTIONS {
        gains[i] = target_db(CENTERS[i] as f64).clamp(lo, hi);
    }

    let mut sens = [[0f32; SECTIONS]; iso226::ANCHOR_COUNT];
    let mut residual = [0f32; iso226::ANCHOR_COUNT];

    for _ in 0..PASSES {
        for a in 0..iso226::ANCHOR_COUNT {
            let f = anchors[a];
            let mut got = 0.0f32;
            for i in 0..SECTIONS {
                let c = peaking(sample_rate, CENTERS[i], Q, gains[i]);
                got += 20.0 * c.mag_at(f, sample_rate).max(1.0e-9).log10();
            }
            residual[a] = wanted[a] - got;

            for i in 0..SECTIONS {
                let up = peaking(sample_rate, CENTERS[i], Q, gains[i] + PROBE_DB);
                let dn = peaking(sample_rate, CENTERS[i], Q, gains[i] - PROBE_DB);
                let d_up = 20.0 * up.mag_at(f, sample_rate).max(1.0e-9).log10();
                let d_dn = 20.0 * dn.mag_at(f, sample_rate).max(1.0e-9).log10();
                sens[a][i] = (d_up - d_dn) / (2.0 * PROBE_DB);
            }
        }

        let mut ata = [[0f32; SECTIONS]; SECTIONS];
        let mut atb = [0f32; SECTIONS];
        for i in 0..SECTIONS {
            for j in 0..SECTIONS {
                let mut s = 0.0f32;
                for a in 0..iso226::ANCHOR_COUNT {
                    s += sens[a][i] * sens[a][j];
                }
                ata[i][j] = s;
            }
            let mut s = 0.0f32;
            for a in 0..iso226::ANCHOR_COUNT {
                s += sens[a][i] * residual[a];
            }
            atb[i] = s;
        }

        let delta = solve_ridge(ata, atb, RIDGE);
        let mut moved = 0.0f32;
        for i in 0..SECTIONS {
            let before = gains[i];
            gains[i] = (gains[i] + delta[i]).clamp(lo, hi);
            moved += (gains[i] - before).abs();
        }
        if moved < 0.02 {
            break;
        }
    }

    let mut coeffs = [Coeffs::BYPASS; SECTIONS];
    for i in 0..SECTIONS {
        coeffs[i] = peaking(sample_rate, CENTERS[i], Q, gains[i]);
    }

    // 只留单段最大提升量，供 selftest 报告；整链峰值与拟合残差曾作为诊断
    // 字段导出，但没有任何调用方读取，随 95 次 cascade_db 的空转一并删掉。
    let mut peak_boost = 0.0f32;
    for i in 0..SECTIONS {
        if gains[i] > peak_boost {
            peak_boost = gains[i];
        }
    }

    // 不做整体前级衰减。补偿量随音量的下降而增大，而输入信号已被音量线性
    // 增益压低，两者正好互补：满音量下补偿为零，不需要余量；低音量下提升
    // 量远小于被压低的分贝数，也不会溢出。极少数低频过重的素材交给 limit()
    // 做逐样本软限幅，正常节目不会触发。
    Design {
        coeffs,
        sig: signature_coeffs(mode, sample_rate, sig_weight * scale),
        preamp_db: 0.0,
        peak_boost_db: peak_boost,
    }
}

#[inline]
pub fn limit(x: f32) -> f32 {
    const THRESHOLD: f32 = 0.90;
    const CEILING: f32 = 0.999;
    let a = x.abs();
    if a <= THRESHOLD {
        return x;
    }
    let range = CEILING - THRESHOLD;
    let over = a - THRESHOLD;
    let shaped = THRESHOLD + range * (over / (over + range));
    if shaped > CEILING {
        CEILING.copysign(x)
    } else {
        shaped.copysign(x)
    }
}
