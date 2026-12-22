const FREQ: [f64; 31] = [
    20.0, 25.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0,
    500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0,
    8000.0, 10000.0, 12500.0, 16000.0, 20000.0,
];

const ALPHA_F: [f64; 31] = [
    0.532, 0.506, 0.480, 0.455, 0.432, 0.409, 0.387, 0.367, 0.349, 0.330, 0.315, 0.301, 0.288,
    0.276, 0.267, 0.259, 0.253, 0.250, 0.246, 0.244, 0.243, 0.243, 0.243, 0.242, 0.242, 0.242,
    0.245, 0.254, 0.271, 0.301, 0.323,
];

const THRESHOLD_F: [f64; 31] = [
    78.5, 68.7, 59.5, 51.1, 44.0, 37.5, 31.5, 26.5, 22.1, 17.9, 14.4, 11.4, 8.6, 6.2, 4.4, 3.0,
    2.2, 2.4, 3.5, 1.7, -1.3, -4.2, -6.0, -5.4, -1.5, 6.0, 12.6, 13.9, 12.3, 18.4, 40.2,
];

const EAR_TRANSFER: [f64; 31] = [
    -31.6, -27.2, -23.0, -19.1, -15.9, -13.0, -10.3, -8.1, -6.2, -4.5, -3.1, -2.0, -1.1, -0.4,
    0.0, 0.3, 0.5, 0.0, -2.7, -4.1, -1.0, 1.7, 2.5, 1.2, -2.1, -7.1, -11.2, -10.7, -9.0, -7.8,
    -4.8,
];

const ALPHA_R: f64 = 0.25;
const THRESHOLD_R: f64 = 2.4;
const REFERENCE_PRESSURE_SQ: f64 = 4.0e-10;

pub const ANCHOR_COUNT: usize = 31;

pub fn anchor_frequency(i: usize) -> f64 {
    FREQ[i]
}

/// 直接按锚点下标求声压级，selftest 逐锚点对表时用；库内走频率版
/// `spl_for_phon_at`，所以 cdylib 编译里没有调用方。
#[allow(dead_code)]
pub fn spl_for_phon_at_index(i: usize, phon: f64) -> f64 {
    spl_from(ALPHA_F[i], THRESHOLD_F[i], EAR_TRANSFER[i], phon)
}

/// 在相邻两个锚点频率之间定位，返回 (下锚点, 上锚点, 对数频率插值系数)。
///
/// 做法参考 stoatworks-labs/contourtonist 的 EqualLoudness.cpp：等响曲线只
/// 在表列频率上给出 αf、Tf、Lu，锚点之间应当插值的是曲线本身（声压级），
/// 而不是把三个系数各自插值后再代入公式——后者在 8k→10k→12.5k 这种
/// 系数剧烈变化的区段会被非线性放大成偏离标准曲线的误差。
fn locate(f: f64) -> (usize, usize, f64) {
    if f <= FREQ[0] {
        return (0, 0, 0.0);
    }
    if f >= FREQ[30] {
        return (30, 30, 0.0);
    }
    let mut lo = 0usize;
    while lo + 1 < 31 && FREQ[lo + 1] < f {
        lo += 1;
    }
    let t = (f.ln() - FREQ[lo].ln()) / (FREQ[lo + 1].ln() - FREQ[lo].ln());
    (lo, lo + 1, t)
}

#[inline]
fn spl_from(af: f64, lf: f64, lu: f64, phon: f64) -> f64 {
    let loud = 10f64.powf(ALPHA_R * (phon + lu) / 10.0);
    let floor = 10f64.powf(ALPHA_R * (THRESHOLD_R + lu) / 10.0);
    let scale = REFERENCE_PRESSURE_SQ.powf(ALPHA_R - af);
    let correction = 10f64.powf(af * (lf + lu) / 10.0);
    let inner = scale * (loud - floor) + correction;
    if inner <= 0.0 {
        return f64::NAN;
    }
    (10.0 / af) * inner.log10() - lu
}

pub fn spl_for_phon_at(f: f64, phon: f64) -> f64 {
    let (lo, hi, t) = locate(f);
    if lo == hi {
        return spl_from(ALPHA_F[lo], THRESHOLD_F[lo], EAR_TRANSFER[lo], phon);
    }
    let a = spl_from(ALPHA_F[lo], THRESHOLD_F[lo], EAR_TRANSFER[lo], phon);
    let b = spl_from(ALPHA_F[hi], THRESHOLD_F[hi], EAR_TRANSFER[hi], phon);
    a + t * (b - a)
}

pub fn compensation_db(f: f64, reference_phon: f64, current_phon: f64) -> f64 {
    let at_reference = spl_for_phon_at(f, reference_phon);
    let at_current = spl_for_phon_at(f, current_phon);
    let delta = at_current - at_reference + (reference_phon - current_phon);
    if delta.is_finite() {
        delta
    } else {
        0.0
    }
}

#[allow(dead_code)]
pub fn a_weighting_db(f: f64) -> f64 {
    let f2 = f * f;
    let num = 12194.0f64.powi(2) * f2 * f2;
    let den = (f2 + 20.6f64.powi(2))
        * ((f2 + 107.7f64.powi(2)) * (f2 + 737.9f64.powi(2))).sqrt()
        * (f2 + 12194.0f64.powi(2));
    if den == 0.0 {
        return 0.0;
    }
    20.0 * (num / den).log10() + 2.0
}
