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
    if gain_db.abs() < 1.0e-4 {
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

#[allow(dead_code)]
pub struct Design {
    pub coeffs: [Coeffs; SECTIONS],
    pub preamp_db: f32,
    pub peak_boost_db: f32,
    pub peak_total_db: f32,
    pub fit_error_db: f32,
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

fn cascade_db(coeffs: &[Coeffs; SECTIONS], freq: f32, sample_rate: f32) -> f32 {
    let mut sum = 0.0f32;
    for c in coeffs.iter() {
        sum += 20.0 * c.mag_at(freq, sample_rate).max(1.0e-9).log10();
    }
    sum
}

pub fn design(
    sample_rate: f32,
    reference_phon: f64,
    current_phon: f64,
    max_boost_db: f64,
    max_cut_db: f64,
) -> Design {
    let nyquist = (sample_rate as f64) * 0.44;
    let lo = max_cut_db as f32;
    let hi = max_boost_db as f32;

    let target_db = |f: f64| -> f32 {
        target_curve_db(f, reference_phon, current_phon, max_boost_db, max_cut_db, nyquist)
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

    let mut peak_total = 0.0f32;
    let mut worst = 0.0f32;
    for a in 0..iso226::ANCHOR_COUNT {
        let f = anchors[a];
        let got = cascade_db(&coeffs, f, sample_rate);
        if got > peak_total {
            peak_total = got;
        }
        let err = (got - wanted[a]).abs();
        if err > worst {
            worst = err;
        }
    }
    for i in 0..64 {
        let f = 20.0f32 * (1000.0f32 / 20.0).powf(i as f32 / 63.0);
        if f as f64 > nyquist {
            break;
        }
        let got = cascade_db(&coeffs, f, sample_rate);
        if got > peak_total {
            peak_total = got;
        }
    }

    let mut peak_boost = 0.0f32;
    for i in 0..SECTIONS {
        if gains[i] > peak_boost {
            peak_boost = gains[i];
        }
    }
    let _ = peak_total;

    // 不做整体前级衰减。补偿量随音量的下降而增大，而输入信号已被音量线性
    // 增益压低，两者正好互补：满音量下补偿为零，不需要余量；低音量下提升
    // 量远小于被压低的分贝数，也不会溢出。极少数低频过重的素材交给 limit()
    // 做逐样本软限幅，正常节目不会触发。
    Design {
        coeffs,
        preamp_db: 0.0,
        peak_boost_db: peak_boost,
        peak_total_db: peak_total,
        fit_error_db: worst,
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
