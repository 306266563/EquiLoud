#[allow(dead_code)]
#[path = "../filter.rs"]
mod filter;
#[allow(dead_code)]
#[path = "../config.rs"]
mod config;
#[path = "../iso226.rs"]
mod iso226;

const SR: f32 = 48000.0;

fn cascade_db(coeffs: &[filter::Coeffs], f: f32, sr: f32) -> f32 {
    let mut db = 0.0f32;
    for c in coeffs {
        db += 20.0 * c.mag_at(f, sr).max(1.0e-9).log10();
    }
    db
}

fn total_curve_db(d: &filter::Design, f: f32, sr: f32) -> f32 {
    cascade_db(&d.coeffs, f, sr) + cascade_db(&d.sig, f, sr)
}

fn all_bypass(coeffs: &[filter::Coeffs]) -> bool {
    coeffs.iter().all(|c| {
        c.b0 == 1.0 && c.b1 == 0.0 && c.b2 == 0.0 && c.a1 == 0.0 && c.a2 == 0.0
    })
}

fn coeffs_finite(coeffs: &[filter::Coeffs]) -> bool {
    coeffs
        .iter()
        .all(|c| c.b0.is_finite() && c.b1.is_finite() && c.b2.is_finite() && c.a1.is_finite() && c.a2.is_finite())
}

/// Target = target_curve * s + signature_biquad(weight * s), matching design().
fn wanted_at(mode: filter::Mode, strength: u8, f: f32, sr: f32, phon: f64, weight: f32) -> f32 {
    let scale = strength.min(100) as f32 / 100.0;
    let nyq = (sr as f64) * 0.44;
    let cap = mode.max_boost_db();
    filter::target_curve_db(f as f64, filter::REFERENCE_PHON, phon, cap, 0.0, nyq) * scale
        + filter::signature_response_db(mode, f, sr, weight * scale)
}

fn worst_fit(mode: filter::Mode, strength: u8, sr: f32, phon: f64, weight: f32) -> (f32, f32) {
    let d = filter::design(mode, strength, sr, filter::REFERENCE_PHON, phon, 0.0, weight);
    let mut worst = 0.0f32;
    let mut worst_f = 0.0f32;
    for a in 0..iso226::ANCHOR_COUNT {
        let f = iso226::anchor_frequency(a) as f32;
        let want = wanted_at(mode, strength, f, sr, phon, weight);
        let got = total_curve_db(&d, f, sr);
        let err = (got - want).abs();
        if err > worst {
            worst = err;
            worst_f = f;
        }
    }
    (worst, worst_f)
}

fn check(name: &str, ok: bool, failures: &mut u32, passed: &mut u32) {
    if ok {
        *passed += 1;
    } else {
        *failures += 1;
        println!("  FAIL {}", name);
    }
}

fn main() {
    let mut failures = 0u32;
    let mut passed = 0u32;

    println!("[1] ISO 226 曲线与 A-weighting 交叉校验 (phon=40)");
    println!("    A-weighting 由 40-phon 曲线导出，故 40-phon 声压级应约等于 40 - A(f)");
    let probes: [f64; 12] = [
        20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 10000.0, 12500.0, 20000.0,
    ];
    for f in probes {
        let got = iso226::spl_for_phon_at(f, 40.0);
        let want = 40.0 - iso226::a_weighting_db(f);
        println!("  {:>8.0} Hz  spl {:>7.2}  a-ref {:>7.2}  d={:+.2}", f, got, want, got - want);
    }

    println!();
    println!("[2] 曲线形状：20..200 Hz 单调下降，5k..16k 单调上升");
    let mut bad = 0;
    let mut prev = f64::INFINITY;
    for i in 0..10 {
        let v = iso226::spl_for_phon_at_index(i, 40.0);
        if v > prev + 0.6 {
            bad += 1;
            println!("  {:>8.0} Hz  {:>7.2}  低段回升", iso226::anchor_frequency(i), v);
        }
        prev = v;
    }
    let mut prev2 = 0.0f64;
    for i in 24..iso226::ANCHOR_COUNT {
        let f = iso226::anchor_frequency(i);
        if f > 16000.0 {
            break;
        }
        let v = iso226::spl_for_phon_at_index(i, 40.0);
        if v < prev2 - 0.6 {
            bad += 1;
            println!("  {:>8.0} Hz  {:>7.2}  高段回落", f, v);
        }
        prev2 = v;
    }
    println!("  形状违例 {} 处", bad);
    check("ISO226 shape", bad == 0, &mut failures, &mut passed);

    println!();
    println!("[3] 补偿曲线：参考 90 phon，当前 40 phon");
    for f in [20.0f64, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0] {
        let c = iso226::compensation_db(f, 90.0, 40.0);
        println!("  {:>8.0} Hz  {:>+7.2} dB", f, c);
    }
    println!(
        "  1kHz 必须为 0: {:+.4} dB | 90->90 全零: 100Hz {:+.4}",
        iso226::compensation_db(1000.0, 90.0, 40.0),
        iso226::compensation_db(100.0, 90.0, 90.0)
    );

    let sr = SR;
    let nyq = (sr as f64) * 0.44;
    let mode = filter::Mode::Speaker;
    let cap = mode.max_boost_db();
    let v_test = -15.0f32;
    let phon_test = filter::phon_for_volume(mode, v_test);
    let w_test = filter::signature_weight(mode, v_test);

    println!();
    println!(
        "[4] 总曲线拟合误差 (48 kHz, speaker s=100, 音量 {:.0} dB -> {:.1} phon, w={:.2}, 上限 {:.0} dB)",
        v_test, phon_test, w_test, cap
    );
    let d = filter::design(mode, 100, sr, filter::REFERENCE_PHON, phon_test, 0.0, w_test);
    let mut worst = 0.0f32;
    let mut worst_f = 0.0f32;
    for a in 0..iso226::ANCHOR_COUNT {
        let f = iso226::anchor_frequency(a) as f32;
        let want = wanted_at(mode, 100, f, sr, phon_test, w_test);
        let got = total_curve_db(&d, f, sr);
        let err = (got - want).abs();
        if err > worst {
            worst = err;
            worst_f = f;
        }
        if a % 3 == 0 || err > 1.0 {
            println!("  {:>8.0} Hz  want {:>6.2}  got {:>6.2}  err {:>5.2}", f, want, got, err);
        }
    }
    println!(
        "  最差总误差 {:.2} dB @ {:.0} Hz | preamp {:.2} dB | 单段最大提升 {:.2} dB",
        worst, worst_f, d.preamp_db, d.peak_boost_db
    );
    check("speaker s=100 fit <= 0.55 dB", worst <= 0.55, &mut failures, &mut passed);

    println!();
    println!("[5] 各音量档位的补偿量（speaker：等响 iso + Harman 签名，48 kHz）");
    println!("  音量      phon   w   | 50Hz iso/总   | 100Hz iso/总  | 180Hz 总 | 200Hz 总 | 2kHz iso | 3kHz 总 | 9kHz 总");
    for v in [0.0f32, -3.0, -6.0, -9.0, -12.0, -15.0, -20.0, -30.0] {
        let phon = filter::phon_for_volume(mode, v);
        let w = filter::signature_weight(mode, v);
        let iso = |f: f32| filter::target_curve_db(f as f64, filter::REFERENCE_PHON, phon, cap, 0.0, nyq);
        let sig = |f: f32| filter::signature_response_db(mode, f, sr, w);
        println!(
            "  {:+6.1} dB {:>5.1} {:.2} | {:>+5.1}/{:>+5.1} | {:>+5.1}/{:>+5.1} | {:>+8.1} | {:>+8.1} | {:>+8.1} | {:>+7.1} | {:>+7.1}",
            v,
            phon,
            w,
            iso(50.0),
            iso(50.0) + sig(50.0),
            iso(100.0),
            iso(100.0) + sig(100.0),
            iso(180.0) + sig(180.0),
            iso(200.0) + sig(200.0),
            iso(2000.0),
            iso(3000.0) + sig(3000.0),
            iso(9000.0) + sig(9000.0),
        );
    }

    println!();
    println!("[6] 最坏情况（speaker s=100）：满幅 50 Hz 正弦先乘音量增益，再走 16+4 段与软限幅");
    for v_db in [0.0f32, -6.0, -12.0, -15.0, -20.0, -30.0, -40.0] {
        let phon = filter::phon_for_volume(mode, v_db);
        let w = filter::signature_weight(mode, v_db);
        let dd = filter::design(mode, 100, sr, filter::REFERENCE_PHON, phon, 0.0, w);
        let vol = 10f32.powf(v_db / 20.0);
        let gain = vol * 10f32.powf(dd.preamp_db / 20.0);
        let mut coeffs = [filter::Coeffs::BYPASS; filter::SECTIONS];
        coeffs.copy_from_slice(&dd.coeffs);
        let mut sig = [filter::Coeffs::BYPASS; filter::SIG_SECTIONS];
        sig.copy_from_slice(&dd.sig);
        let mut st = [filter::State::default(); filter::SECTIONS];
        let mut sg = [filter::State::default(); filter::SIG_SECTIONS];
        let mut peak_raw = 0.0f32;
        let mut peak_out = 0.0f32;
        let mut engaged = 0usize;
        let mut total = 0usize;
        let n = (sr as usize) / 20;
        let mut phase = 0.0f32;
        let step = core::f32::consts::TAU * 50.0 / sr;
        for _ in 0..n {
            phase += step;
            let mut x = phase.sin() * gain;
            for k in 0..filter::SECTIONS {
                x = st[k].process(&coeffs[k], x);
            }
            for k in 0..filter::SIG_SECTIONS {
                x = sg[k].process(&sig[k], x);
            }
            if x.abs() > peak_raw {
                peak_raw = x.abs();
            }
            let y = filter::limit(x);
            if (y - x).abs() > 1.0e-4 {
                engaged += 1;
            }
            if y.abs() > peak_out {
                peak_out = y.abs();
            }
            total += 1;
        }
        println!(
            "  音量 {:+5.1} dB | phon {:>4.1} w {:.2} | 限幅前峰值 {:>5.3} | 输出峰值 {:>5.3} | 限幅占比 {:>4.1}%",
            v_db,
            phon,
            w,
            peak_raw,
            peak_out,
            100.0 * engaged as f32 / total as f32
        );
    }

    println!();
    println!(
        "[7] 采样率兼容性：speaker s=100 各档采样率下总曲线最差拟合误差 ({:.0} dB, {:.1} phon, w={:.2})",
        v_test, phon_test, w_test
    );
    for sr_hz in [44100.0f32, 48000.0, 96000.0, 192000.0] {
        let dd = filter::design(mode, 100, sr_hz, filter::REFERENCE_PHON, phon_test, 0.0, w_test);
        let mut w = 0.0f32;
        let mut wf = 0.0f32;
        for a in 0..iso226::ANCHOR_COUNT {
            let f = iso226::anchor_frequency(a) as f32;
            let want = wanted_at(mode, 100, f, sr_hz, phon_test, w_test);
            let got = total_curve_db(&dd, f, sr_hz);
            let e = (got - want).abs();
            if e > w {
                w = e;
                wf = f;
            }
        }
        println!("  {:>6.0} Hz | 最差误差 {:.2} dB @ {:.0} Hz | 前级 {:.2} dB", sr_hz, w, wf, dd.preamp_db);
    }

    println!();
    println!("[8] 稳定性：speaker s=100，40 Hz 满幅正弦跑 5 秒，16+4 段状态量不发散");
    let dd = filter::design(mode, 100, sr, filter::REFERENCE_PHON, phon_test, 0.0, w_test);
    let mut coeffs = [filter::Coeffs::BYPASS; filter::SECTIONS];
    coeffs.copy_from_slice(&dd.coeffs);
    let mut sig = [filter::Coeffs::BYPASS; filter::SIG_SECTIONS];
    sig.copy_from_slice(&dd.sig);
    let mut st = [filter::State::default(); filter::SECTIONS];
    let mut sg = [filter::State::default(); filter::SIG_SECTIONS];
    let mut max_state = 0.0f32;
    let mut phase = 0.0f32;
    let step = core::f32::consts::TAU * 40.0 / sr;
    for _ in 0..((sr as usize) * 5) {
        phase += step;
        if phase > core::f32::consts::TAU {
            phase -= core::f32::consts::TAU;
        }
        let mut x = phase.sin();
        for k in 0..filter::SECTIONS {
            x = st[k].process(&coeffs[k], x);
            let m = st[k].z1.abs().max(st[k].z2.abs());
            if m > max_state {
                max_state = m;
            }
        }
        for k in 0..filter::SIG_SECTIONS {
            x = sg[k].process(&sig[k], x);
            let m = sg[k].z1.abs().max(sg[k].z2.abs());
            if m > max_state {
                max_state = m;
            }
        }
    }
    println!("  5 秒后最大状态量 {:.4} (有限即稳定)", max_state);
    check("40Hz 5s speaker s=100 bounded", max_state.is_finite() && max_state < 1.0e4, &mut failures, &mut passed);

    println!();
    println!("[9] v0.2.1 验收表（speaker s=100）：总响应，dB，与旧版逐格列比对");
    let pts = [50.0f32, 100.0, 180.0, 200.0, 500.0, 1000.0, 2000.0, 3000.0, 9000.0, 10000.0];
    let vols = [0.0f32, -6.0, -12.0, -15.0];
    let expected = [
        [0.22f32, 0.91, 1.85, 1.83, 0.89, 0.30, 0.46, 0.73, 0.51, 0.61],
        [4.32, 4.38, 5.20, 5.07, 2.16, 0.63, 0.83, 1.29, 1.10, 1.37],
        [8.44, 7.83, 8.53, 8.29, 3.41, 0.97, 1.20, 1.86, 1.69, 2.14],
        [10.36, 9.54, 10.19, 9.89, 4.04, 1.14, 1.38, 2.14, 1.99, 2.54],
    ];
    let header: Vec<String> = pts.iter().map(|f| format!("{:>8.0}", f)).collect();
    println!("  音量   phon    w | {}", header.join(" "));
    let mut worst_err = 0.0f32;
    let mut k_iso = 0.0f32;
    let mut k_total = 0.0f32;
    let mut at180 = 0.0f32;
    let mut v02_mismatch = 0u32;
    for (vi, v) in vols.iter().enumerate() {
        let v = *v;
        let phon = filter::phon_for_volume(mode, v);
        let w = filter::signature_weight(mode, v);
        let d = filter::design(mode, 100, sr, filter::REFERENCE_PHON, phon, 0.0, w);
        print!("  {:+5.1} {:>5.1} {:.2} |", v, phon, w);
        for (pi, &f) in pts.iter().enumerate() {
            let want = wanted_at(mode, 100, f, sr, phon, w);
            let got = total_curve_db(&d, f, sr);
            print!(" {:>+8.2}", got);
            let e = (got - want).abs();
            if e > worst_err {
                worst_err = e;
            }
            if format!("{:.2}", got) != format!("{:.2}", expected[vi][pi]) {
                v02_mismatch += 1;
                println!("\n    MISMATCH row {} {}Hz got {:.4} expected {:.2}", vi, f, got, expected[vi][pi]);
            }
            if (f - 1000.0).abs() < 1.0 {
                let iso_k = cascade_db(&d.coeffs, 1000.0, sr);
                if iso_k.abs() > k_iso {
                    k_iso = iso_k.abs();
                }
                if got.abs() > k_total {
                    k_total = got.abs();
                }
            }
            if (f - 180.0).abs() < 1.0 && (v + 15.0).abs() < 0.01 {
                at180 = got;
            }
        }
        println!();
    }
    println!(
        "  锚点最大差 {:.2} dB（31 个 ISO 锚点拟合；表内 10 个验收点逐格与旧版 %.2f 比对，差异 {} 格）",
        worst_err, v02_mismatch
    );
    println!(
        "  1 kHz：等响部分最大 |响应| {:.2} dB（要求 <=0.50）| 含 Harman 裙边的总响应最大 {:.2} dB | -15 dB @ 180 Hz 总提升 {:+.2} dB",
        k_iso, k_total, at180
    );
    let p9a = k_iso <= 0.5;
    let p9b = at180 >= 8.0 && at180 <= 11.5;
    check("v0.2.1 table 1k iso <= 0.50", p9a, &mut failures, &mut passed);
    check("v0.2.1 table -15dB@180 in 8.0..11.5", p9b, &mut failures, &mut passed);
    check("v0.2.1 40 table cells identical", v02_mismatch == 0, &mut failures, &mut passed);

    println!();
    println!("[10] 节目型合成信号（6 分量，峰值 0.5）的限幅统计（speaker s=100）");
    let freqs = [60.0f32, 120.0, 250.0, 1000.0, 3000.0, 8000.0];
    let amps = [1.0f32, 0.6, 0.5, 0.4, 0.25, 0.15];
    let sum_a: f32 = amps.iter().sum();
    let norm = 0.5 / sum_a;
    let mut program_engaged = 0usize;
    for v_db in vols {
        let phon = filter::phon_for_volume(mode, v_db);
        let w = filter::signature_weight(mode, v_db);
        let d = filter::design(mode, 100, sr, filter::REFERENCE_PHON, phon, 0.0, w);
        let vol = 10f32.powf(v_db / 20.0);
        let gain = vol * 10f32.powf(d.preamp_db / 20.0);
        let mut coeffs = [filter::Coeffs::BYPASS; filter::SECTIONS];
        coeffs.copy_from_slice(&d.coeffs);
        let mut sig = [filter::Coeffs::BYPASS; filter::SIG_SECTIONS];
        sig.copy_from_slice(&d.sig);
        let mut st = [filter::State::default(); filter::SECTIONS];
        let mut sg = [filter::State::default(); filter::SIG_SECTIONS];
        let mut peak_raw = 0.0f32;
        let mut peak_out = 0.0f32;
        let mut engaged = 0usize;
        let total = sr as usize;
        for i in 0..total {
            let t = i as f32 / sr;
            let mut x = 0.0f32;
            for j in 0..freqs.len() {
                x += amps[j] * (core::f32::consts::TAU * freqs[j] * t).sin();
            }
            x *= norm * gain;
            for k in 0..filter::SECTIONS {
                x = st[k].process(&coeffs[k], x);
            }
            for k in 0..filter::SIG_SECTIONS {
                x = sg[k].process(&sig[k], x);
            }
            if x.abs() > peak_raw {
                peak_raw = x.abs();
            }
            let y = filter::limit(x);
            if (y - x).abs() > 1.0e-4 {
                engaged += 1;
            }
            if y.abs() > peak_out {
                peak_out = y.abs();
            }
        }
        program_engaged += engaged;
        println!(
            "  音量 {:+5.1} dB | 限幅前峰值 {:.3} | 输出峰值 {:.3} | 限幅占比 {:.2}%",
            v_db,
            peak_raw,
            peak_out,
            100.0 * engaged as f32 / total as f32
        );
    }
    check("speaker s=100 0.5-peak programme limiter 0.00%", program_engaged == 0, &mut failures, &mut passed);

    println!();
    println!("[11] 配置纯解析与优先级（不依赖 Android 属性服务）");
    let mut c_passed = 0u32;
    let mut c_failed = 0u32;
    {
        let c = &mut c_passed;
        let f = &mut c_failed;
        check("defaults = speaker/100", config::Config::parse_properties(None, None) == Ok(config::Config::DEFAULT), f, c);
        check("none/none defers to file", config::resolve_properties(None, None).is_none(), f, c);
        check("mode-only iso keeps strength 100", config::Config::parse_properties(Some("iso"), None) == Ok(config::Config { mode: filter::Mode::Iso, strength: 100 }), f, c);
        check("strength-only 50 keeps speaker", config::Config::parse_properties(None, Some("50")) == Ok(config::Config { mode: filter::Mode::Speaker, strength: 50 }), f, c);
        check("all modes parse", config::Config::parse_properties(Some("speaker"), Some("0")) == Ok(config::Config { mode: filter::Mode::Speaker, strength: 0 })
            && config::Config::parse_properties(Some("iso"), Some("1")) == Ok(config::Config { mode: filter::Mode::Iso, strength: 1 })
            && config::Config::parse_properties(Some("headphone"), Some("100")) == Ok(config::Config { mode: filter::Mode::Headphone, strength: 100 }), f, c);
        check("whitespace and leading zeros accepted", config::Config::parse_properties(Some("  headphone "), Some(" 025 ")) == Ok(config::Config { mode: filter::Mode::Headphone, strength: 25 }), f, c);
        check("bad mode rejected", matches!(config::Config::parse_mode("loud"), Err(config::ConfigError::Mode)), f, c);
        check("mode is case-sensitive", matches!(config::Config::parse_mode("Speaker"), Err(config::ConfigError::Mode)), f, c);
        check("empty mode rejected", matches!(config::Config::parse_mode(""), Err(config::ConfigError::Mode)), f, c);
        for bad in ["101", "-1", "+5", "1.0", "abc", "", "  ", "999999999999999", "5 0"] {
            check(&format!("bad strength {:?} rejected", bad), matches!(config::Config::parse_strength(bad), Err(config::ConfigError::Strength)), f, c);
        }
        check("strength boundaries 0/100 accepted", config::Config::parse_strength("0") == Ok(0) && config::Config::parse_strength("100") == Ok(100), f, c);
        let lp = config::resolve_properties(Some("iso"), Some("25"));
        check("properties resolve source=prop", lp == Some(config::Loaded { config: config::Config { mode: filter::Mode::Iso, strength: 25 }, invalid: false, source: config::Source::Prop }), f, c);
        let lpi = config::resolve_properties(Some("iso"), Some("101"));
        check("invalid strength rejects whole prop pair", lpi == Some(config::Loaded { config: config::Config::DEFAULT, invalid: true, source: config::Source::Prop }), f, c);
        let lpm = config::resolve_properties(Some("bad"), Some("25"));
        check("invalid mode rejects whole prop pair", lpm == Some(config::Loaded { config: config::Config::DEFAULT, invalid: true, source: config::Source::Prop }), f, c);
        check("empty property counts as present when explicitly Some", matches!(config::resolve_properties(Some(""), Some("25")), Some(l) if l.invalid && l.config == config::Config::DEFAULT), f, c);
        check("file comments/blank/multiline", config::Config::parse_file("# eq\n\n mode=headphone \r\n strength=37\n") == Ok(config::Config { mode: filter::Mode::Headphone, strength: 37 }), f, c);
        check("file missing keys default", config::Config::parse_file("mode=iso\n") == Ok(config::Config { mode: filter::Mode::Iso, strength: 100 })
            && config::Config::parse_file("strength=60\n") == Ok(config::Config { mode: filter::Mode::Speaker, strength: 60 }), f, c);
        check("file last duplicate wins", config::Config::parse_file("mode=iso\nmode=speaker\nstrength=10\nstrength=20\n") == Ok(config::Config { mode: filter::Mode::Speaker, strength: 20 }), f, c);
        check("file unknown key rejected", matches!(config::Config::parse_file("mode=iso\nbass=5\n"), Err(config::ConfigError::Key)), f, c);
        check("file malformed line rejected", matches!(config::Config::parse_file("mode iso\n"), Err(config::ConfigError::Syntax)), f, c);
        let lf = config::resolve_file("mode=headphone\nstrength=55\n");
        check("file resolve source=file", lf == config::Loaded { config: config::Config { mode: filter::Mode::Headphone, strength: 55 }, invalid: false, source: config::Source::File }, f, c);
        let lfi = config::resolve_file("mode=iso\nstrength=101\n");
        check("invalid file rejects whole file to default", lfi == config::Loaded { config: config::Config::DEFAULT, invalid: true, source: config::Source::File }, f, c);
        let lfem = config::resolve_file("# nothing configured\n");
        check("comment-only file is valid defaults source=file", lfem == config::Loaded { config: config::Config::DEFAULT, invalid: false, source: config::Source::File }, f, c);
        check("source names", config::Source::Default.name() == "default" && config::Source::Prop.name() == "prop" && config::Source::File.name() == "file" && config::Source::Denied.name() == "denied", f, c);
    }
    passed += c_passed;
    failures += c_failed;
    println!("  配置检查：{} PASS, {} FAIL", c_passed, c_failed);

    println!();
    println!("[12] 三档响应与 headphone low shelf / air shelf（48 kHz, s=100）");
    let phon_mode = filter::phon_for_volume(filter::Mode::Headphone, v_test);
    let w_mode = filter::signature_weight(filter::Mode::Headphone, v_test);
    check("headphone k=1.5 phon=67.5 @ -15dB", (phon_mode - 67.5).abs() < 1e-6, &mut failures, &mut passed);
    check("headphone weight=1.0 @ -15dB", (w_mode - 1.0).abs() < 1e-6, &mut failures, &mut passed);
    let iso_phon = filter::phon_for_volume(filter::Mode::Iso, v_test);
    let iso_w = filter::signature_weight(filter::Mode::Iso, v_test);
    check("iso k=1.0 phon=75 @ -15dB", (iso_phon - 75.0).abs() < 1e-6, &mut failures, &mut passed);
    check("iso weight=0", iso_w == 0.0, &mut failures, &mut passed);
    check("headphone cap=18 iso cap=15 speaker cap=18", filter::Mode::Headphone.max_boost_db() == 18.0 && filter::Mode::Iso.max_boost_db() == 15.0 && filter::Mode::Speaker.max_boost_db() == 18.0, &mut failures, &mut passed);

    let d_iso = filter::design(filter::Mode::Iso, 100, sr, filter::REFERENCE_PHON, iso_phon, 0.0, iso_w);
    let d_hp = filter::design(filter::Mode::Headphone, 100, sr, filter::REFERENCE_PHON, phon_mode, 0.0, w_mode);
    check("iso signature all BYPASS", all_bypass(&d_iso.sig), &mut failures, &mut passed);
    check("iso design peak <= cap 15", d_iso.peak_boost_db <= 15.0 + 1e-4, &mut failures, &mut passed);
    let hp_low_dc = cascade_db(&d_hp.sig, 0.0, sr);
    let hp_high_nyq = cascade_db(&d_hp.sig, sr * 0.5, sr);
    let hp_100 = cascade_db(&d_hp.sig, 100.0, sr);
    let hp_10k = cascade_db(&d_hp.sig, 10000.0, sr);
    println!(
        "  headphone sig (w=1): DC {:+.2} dB, 100 Hz {:+.2} dB, 10 kHz {:+.2} dB, Nyquist {:+.2} dB",
        hp_low_dc, hp_100, hp_10k, hp_high_nyq
    );
    check("headphone low shelf gain +6 dB at DC", (hp_low_dc - 6.0).abs() <= 0.08, &mut failures, &mut passed);
    check("headphone high shelf gain +3 dB at Nyquist", (hp_high_nyq - 3.0).abs() <= 0.08, &mut failures, &mut passed);
    check("headphone shelf midpoint ~half gain", (hp_100 - 3.0).abs() <= 0.25 && (hp_10k - 1.5).abs() <= 0.25, &mut failures, &mut passed);
    check("headphone design peak <= cap 18", d_hp.peak_boost_db <= 18.0 + 1e-4, &mut failures, &mut passed);

    let (w_iso, wf_iso) = worst_fit(filter::Mode::Iso, 100, sr, iso_phon, iso_w);
    let (w_sp, wf_sp) = worst_fit(filter::Mode::Speaker, 100, sr, phon_test, w_test);
    let (w_hp, wf_hp) = worst_fit(filter::Mode::Headphone, 100, sr, phon_mode, w_mode);
    println!("  worst 31-anchor fit: iso {:.2} dB @{:.0} Hz | speaker {:.2} @{:.0} | headphone {:.2} @{:.0}", w_iso, wf_iso, w_sp, wf_sp, w_hp, wf_hp);
    check("iso s=100 fit <= 0.55 dB", w_iso <= 0.55, &mut failures, &mut passed);
    check("headphone s=100 fit <= 0.55 dB", w_hp <= 0.55, &mut failures, &mut passed);

    println!();
    println!("[13] strength 表（48 kHz，音量 -12 dB；目标 = 档位目标整体乘 s，含签名层 weight*s）");
    println!("  档位      s   phon   w*scale |  最差拟合 @Hz |  50Hz got/want |  1kHz got/want |  9kHz got/want");
    let s_vol = -12.0f32;
    for mode_i in [filter::Mode::Speaker, filter::Mode::Iso, filter::Mode::Headphone] {
        let phon_s = filter::phon_for_volume(mode_i, s_vol);
        let w_s = filter::signature_weight(mode_i, s_vol);
        for s in [0u8, 25, 50, 75, 100] {
            let scale = s as f32 / 100.0;
            let d_s = filter::design(mode_i, s, sr, filter::REFERENCE_PHON, phon_s, 0.0, w_s);
            let mut worst_s = 0.0f32;
            let mut worst_fs = 0.0f32;
            for a in 0..iso226::ANCHOR_COUNT {
                let f = iso226::anchor_frequency(a) as f32;
                let want = wanted_at(mode_i, s, f, sr, phon_s, w_s);
                let err = (total_curve_db(&d_s, f, sr) - want).abs();
                if err > worst_s {
                    worst_s = err;
                    worst_fs = f;
                }
            }
            let at = |f: f32| -> (f32, f32) {
                (total_curve_db(&d_s, f, sr), wanted_at(mode_i, s, f, sr, phon_s, w_s))
            };
            let (g50, w50) = at(50.0);
            let (g1k, w1k) = at(1000.0);
            let (g9k, w9k) = at(9000.0);
            println!(
                "  {:<9} {:>3} {:>5.1} {:>7.2} | {:>6.2} @{:<6.0} | {:>+6.2}/{:>+6.2} | {:>+7.2}/{:>+7.2} | {:>+7.2}/{:>+7.2}",
                mode_i.name(), s, phon_s, w_s * scale, worst_s, worst_fs, g50, w50, g1k, w1k, g9k, w9k
            );
            if s == 0 {
                check(&format!("{} s=0 all 16+sig BYPASS", mode_i.name()), all_bypass(&d_s.coeffs) && all_bypass(&d_s.sig), &mut failures, &mut passed);
            } else if s < 100 {
                check(&format!("{} s={} fit <= 0.50 dB", mode_i.name(), s), worst_s <= 0.50, &mut failures, &mut passed);
            } else {
                check(&format!("{} s=100 fit <= 0.55 dB (strength table)", mode_i.name()), worst_s <= 0.55, &mut failures, &mut passed);
            }
        }
    }

    println!();
    println!("[14] 数值稳定矩阵：3 档 × 全 strength 0..=100 × 11 个采样率，检查系数/状态有限、输出不越限");
    let srs = [
        8000.0f32, 11025.0, 12000.0, 16000.0, 22050.0, 24000.0, 32000.0, 44100.0, 48000.0, 96000.0, 192000.0,
    ];
    let mut configs = 0u32;
    let mut stable_ok = 0u32;
    let mut worst_out = 0.0f32;
    let mut worst_state = 0.0f32;
    let mut worst_sub100_fit = 0.0f32;
    let mut worst_sub100_where = String::new();
    let mut fit_violations = 0u32;
    for mode_i in [filter::Mode::Speaker, filter::Mode::Iso, filter::Mode::Headphone] {
        for &sr_i in &srs {
            let phon_i = filter::phon_for_volume(mode_i, s_vol);
            let w_i = filter::signature_weight(mode_i, s_vol);
            for s in 0..=100u8 {
                configs += 1;
                let d_i = filter::design(mode_i, s, sr_i, filter::REFERENCE_PHON, phon_i, 0.0, w_i);
                // Fit acceptance is defined at 48 kHz (the tables' reference rate).
                // Higher-rate fit is reported by [7]; [14] covers their stability.
                if s > 0 && s < 100 && sr_i == 48000.0 {
                    let mut fit_i = 0.0f32;
                    for a in 0..iso226::ANCHOR_COUNT {
                        let f = iso226::anchor_frequency(a) as f32;
                        let want = wanted_at(mode_i, s, f, sr_i, phon_i, w_i);
                        fit_i = fit_i.max((total_curve_db(&d_i, f, sr_i) - want).abs());
                    }
                    if fit_i > worst_sub100_fit {
                        worst_sub100_fit = fit_i;
                        worst_sub100_where = format!("{} {} Hz s={}", mode_i.name(), sr_i, s);
                    }
                    if fit_i > 0.50 {
                        fit_violations += 1;
                    }
                }
                if s == 0 {
                    let ok0 = all_bypass(&d_i.coeffs) && all_bypass(&d_i.sig);
                    if ok0 {
                        stable_ok += 1;
                    } else {
                        println!("  FAIL {} {}Hz s=0 not bypass", mode_i.name(), sr_i);
                    }
                    continue;
                }
                let finite_coeffs = coeffs_finite(&d_i.coeffs) && coeffs_finite(&d_i.sig);
                let mut st_i = [filter::State::default(); filter::SECTIONS];
                let mut sg_i = [filter::State::default(); filter::SIG_SECTIONS];
                let mut ok = finite_coeffs;
                let n = ((sr_i as usize) / 20).clamp(512, 2048);
                for i in 0..n {
                    let t = i as f32 / sr_i;
                    let tau = core::f32::consts::TAU;
                    let mut x = 0.35 * (tau * 50.0 * t).sin()
                        + 0.25 * (tau * 440.0 * t).sin()
                        + 0.20 * (tau * 3000.0 * t).sin()
                        + 0.20 * (tau * 11000.0 * t).sin();
                    for k in 0..filter::SECTIONS {
                        x = st_i[k].process(&d_i.coeffs[k], x);
                    }
                    for k in 0..filter::SIG_SECTIONS {
                        x = sg_i[k].process(&d_i.sig[k], x);
                    }
                    let ms = st_i.iter().map(|q| q.z1.abs().max(q.z2.abs())).fold(0.0f32, f32::max)
                        .max(sg_i.iter().map(|q| q.z1.abs().max(q.z2.abs())).fold(0.0f32, f32::max));
                    if !ms.is_finite() || ms > 1.0e4 {
                        ok = false;
                        break;
                    }
                    if ms > worst_state {
                        worst_state = ms;
                    }
                    let y = filter::limit(x);
                    if !y.is_finite() || y.abs() > 0.999_000_1 {
                        ok = false;
                        break;
                    }
                    if y.abs() > worst_out {
                        worst_out = y.abs();
                    }
                }
                if ok {
                    stable_ok += 1;
                } else {
                    println!("  FAIL {} {}Hz s={} (coeff finite={})", mode_i.name(), sr_i, s, finite_coeffs);
                }
            }
        }
    }
    println!(
        "  稳定配置 {}/{} | 最大输出峰 {:.6} (上限 0.999) | 最大状态量 {:.3}",
        stable_ok, configs, worst_out, worst_state
    );
    check("all 3x101x11 numerical configs stable", stable_ok == configs, &mut failures, &mut passed);
    println!(
        "  s=1..99 全矩阵在 48 kHz 最差拟合 {:.3} dB @ {} | 超过 0.50 dB 的配置 {} 个",
        worst_sub100_fit, worst_sub100_where, fit_violations
    );
    check("all strengths 1..99 x 3 modes at 48 kHz fit <= 0.50 dB", fit_violations == 0, &mut failures, &mut passed);

    println!();
    println!("[15] f32 / i16 / i32 三条 PCM 路径一致性（48 kHz，6 个档位×强度，2048 样本）");
    const N: usize = 2048;
    let mut base = [0i16; N];
    for (i, q) in base.iter_mut().enumerate() {
        let t = i as f32 / sr;
        let tau = core::f32::consts::TAU;
        let x = 0.30 * (tau * 60.0 * t).sin()
            + 0.22 * (tau * 440.0 * t).sin()
            + 0.16 * (tau * 1000.0 * t).sin()
            + 0.12 * (tau * 3000.0 * t).sin()
            + 0.08 * (tau * 9000.0 * t).sin();
        *q = (x * 32767.0) as i16;
    }
    let mut pcm_passed = 0u32;
    let mut pcm_failed = 0u32;
    for mode_i in [filter::Mode::Speaker, filter::Mode::Iso, filter::Mode::Headphone] {
        let phon_i = filter::phon_for_volume(mode_i, s_vol);
        let w_i = filter::signature_weight(mode_i, s_vol);
        for s in [25u8, 100] {
            let d_i = filter::design(mode_i, s, sr, filter::REFERENCE_PHON, phon_i, 0.0, w_i);
            let pre = 10f32.powf(d_i.preamp_db / 20.0);
            // f32 path
            let mut o32 = [0f32; N];
            let mut st = [filter::State::default(); filter::SECTIONS];
            let mut sg = [filter::State::default(); filter::SIG_SECTIONS];
            for i in 0..N {
                let mut x = base[i] as f32 / 32768.0 * pre;
                for k in 0..filter::SECTIONS {
                    x = st[k].process(&d_i.coeffs[k], x);
                }
                for k in 0..filter::SIG_SECTIONS {
                    x = sg[k].process(&d_i.sig[k], x);
                }
                o32[i] = filter::limit(x);
            }
            // i16 path, identical arithmetic to Engine::run_i16
            let mut o16 = [0f32; N];
            let mut st = [filter::State::default(); filter::SECTIONS];
            let mut sg = [filter::State::default(); filter::SIG_SECTIONS];
            for i in 0..N {
                let mut x = base[i] as f32 * (1.0 / 32768.0) * pre;
                for k in 0..filter::SECTIONS {
                    x = st[k].process(&d_i.coeffs[k], x);
                }
                for k in 0..filter::SIG_SECTIONS {
                    x = sg[k].process(&d_i.sig[k], x);
                }
                let y = filter::limit(x) * 32768.0;
                let q = y.clamp(-32768.0, 32767.0) as i16;
                o16[i] = q as f32 / 32768.0;
            }
            // i32 path, identical arithmetic to Engine::run_i32
            let mut o32i = [0f32; N];
            let mut st = [filter::State::default(); filter::SECTIONS];
            let mut sg = [filter::State::default(); filter::SIG_SECTIONS];
            for i in 0..N {
                let input = (base[i] as i32) << 16;
                let mut x = input as f32 * (1.0 / 2_147_483_648.0) * pre;
                for k in 0..filter::SECTIONS {
                    x = st[k].process(&d_i.coeffs[k], x);
                }
                for k in 0..filter::SIG_SECTIONS {
                    x = sg[k].process(&d_i.sig[k], x);
                }
                let y = filter::limit(x) * 2_147_483_648.0;
                let q = y.clamp(-2_147_483_648.0, 2_147_483_647.0) as i32;
                o32i[i] = q as f32 / 2_147_483_648.0;
            }
            let mut d16 = 0.0f32;
            let mut d32 = 0.0f32;
            let mut finite = true;
            for i in 0..N {
                finite &= o32[i].is_finite() && o16[i].is_finite() && o32i[i].is_finite();
                d16 = d16.max((o32[i] - o16[i]).abs());
                d32 = d32.max((o32[i] - o32i[i]).abs());
            }
            let ok16 = finite && d16 <= 1.0 / 32768.0 + 1.0e-6;
            let ok32 = finite && d32 <= 1.0 / 2_147_483_648.0 + 1.0e-7;
            println!("  {:<9} s={:>3} | f32 vs i16 max diff {:.7} ({}) | f32 vs i32 max diff {:.10} ({})", mode_i.name(), s, d16, if ok16 { "PASS" } else { "FAIL" }, d32, if ok32 { "PASS" } else { "FAIL" });
            if ok16 && ok32 {
                pcm_passed += 1;
            } else {
                pcm_failed += 1;
            }
        }
    }
    passed += pcm_passed;
    failures += pcm_failed;
    println!("  PCM checks: {} PASS, {} FAIL", pcm_passed, pcm_failed);

    println!();
    println!("[16] headphone s=100 总响应表（48 kHz，16 段等响 + 2 段音色；dB）");
    let hp_pts = [50.0f32, 100.0, 180.0, 200.0, 500.0, 1000.0, 2000.0, 3000.0, 9000.0, 10000.0];
    let hp_header: Vec<String> = hp_pts.iter().map(|f| format!("{:>8.0}", f)).collect();
    println!("  音量   phon    w  target | {}", hp_header.join(" "));
    for v in vols {
        let phon_h = filter::phon_for_volume(filter::Mode::Headphone, v);
        let w_h = filter::signature_weight(filter::Mode::Headphone, v);
        let d_h = filter::design(filter::Mode::Headphone, 100, sr, filter::REFERENCE_PHON, phon_h, 0.0, w_h);
        print!("  {:+5.1} {:>5.1} {:.2}  actual |", v, phon_h, w_h);
        for &f in &hp_pts {
            print!(" {:>+8.2}", total_curve_db(&d_h, f, sr));
        }
        println!();
        print!("                     want   |");
        for &f in &hp_pts {
            print!(" {:>+8.2}", wanted_at(filter::Mode::Headphone, 100, f, sr, phon_h, w_h));
        }
        println!();
    }

    println!();
    if failures == 0 {
        println!("SELFTEST PASS: {} checks passed, 0 failed", passed);
    } else {
        println!("SELFTEST FAIL: {} passed, {} failed", passed, failures);
        std::process::exit(1);
    }
}
