#[allow(dead_code)]
#[path = "../filter.rs"]
mod filter;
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

fn main() {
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
    let cap = filter::max_boost_db();
    let v_test = -15.0f32;
    let phon_test = filter::phon_for_volume(v_test);
    let w_test = filter::signature_weight(v_test);

    println!();
    println!(
        "[4] 总曲线拟合误差 (48 kHz, 音量 {:.0} dB -> {:.1} phon, Harman w={:.2}, 等响上限 {:.0} dB)",
        v_test, phon_test, w_test, cap
    );
    let d = filter::design(sr, filter::REFERENCE_PHON, phon_test, cap, 0.0, w_test);
    let mut worst = 0.0f32;
    let mut worst_f = 0.0f32;
    for a in 0..iso226::ANCHOR_COUNT {
        let f = iso226::anchor_frequency(a) as f32;
        let want = filter::target_curve_db(f as f64, filter::REFERENCE_PHON, phon_test, cap, 0.0, nyq)
            + w_test * filter::signature_response_db(f, sr, w_test);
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

    println!();
    println!("[5] 各音量档位的补偿量（等响 iso + Harman 签名，48 kHz，总 = 两者之和）");
    println!("  音量      phon   w   | 50Hz iso/总   | 100Hz iso/总  | 180Hz 总 | 200Hz 总 | 2kHz iso | 3kHz 总 | 9kHz 总");
    for v in [0.0f32, -3.0, -6.0, -9.0, -12.0, -15.0, -20.0, -30.0] {
        let phon = filter::phon_for_volume(v);
        let w = filter::signature_weight(v);
        let iso = |f: f32| filter::target_curve_db(f as f64, filter::REFERENCE_PHON, phon, cap, 0.0, nyq);
        let sig = |f: f32| w * filter::signature_response_db(f, sr, w);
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
    println!("[6] 最坏情况：满幅 50 Hz 正弦先乘音量增益，再走 16+4 段与软限幅（占比是上限，不是日常节目）");
    for v_db in [0.0f32, -6.0, -12.0, -15.0, -20.0, -30.0, -40.0] {
        let phon = filter::phon_for_volume(v_db);
        let w = filter::signature_weight(v_db);
        let dd = filter::design(sr, filter::REFERENCE_PHON, phon, cap, 0.0, w);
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
        "[7] 采样率兼容性：各档采样率下总曲线最差拟合误差 ({:.0} dB, {:.1} phon, w={:.2})",
        v_test, phon_test, w_test
    );
    for sr_hz in [44100.0f32, 48000.0, 96000.0, 192000.0] {
        let dd = filter::design(sr_hz, filter::REFERENCE_PHON, phon_test, cap, 0.0, w_test);
        let ny = (sr_hz as f64) * 0.44;
        let mut w = 0.0f32;
        let mut wf = 0.0f32;
        for a in 0..iso226::ANCHOR_COUNT {
            let f = iso226::anchor_frequency(a) as f32;
            let want = filter::target_curve_db(f as f64, filter::REFERENCE_PHON, phon_test, cap, 0.0, ny)
                + w_test * filter::signature_response_db(f, sr_hz, w_test);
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
    println!("[8] 稳定性：40 Hz 满幅正弦跑 5 秒，16 段等响 + 4 段 Harman 的状态量均不发散");
    let dd = filter::design(sr, filter::REFERENCE_PHON, phon_test, cap, 0.0, w_test);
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

    println!();
    println!("[9] v0.2 验收表：总响应（等响拟合 + Harman biquad），dB");
    let pts = [50.0f32, 100.0, 180.0, 200.0, 500.0, 1000.0, 2000.0, 3000.0, 9000.0, 10000.0];
    let vols = [0.0f32, -6.0, -12.0, -15.0];
    let header: Vec<String> = pts.iter().map(|f| format!("{:>8.0}", f)).collect();
    println!("  音量   phon    w | {}", header.join(" "));
    let mut worst_err = 0.0f32;
    let mut k_iso = 0.0f32;
    let mut k_total = 0.0f32;
    let mut at180 = 0.0f32;
    for v in vols {
        let phon = filter::phon_for_volume(v);
        let w = filter::signature_weight(v);
        let d = filter::design(sr, filter::REFERENCE_PHON, phon, cap, 0.0, w);
        print!("  {:+5.1} {:>5.1} {:.2} |", v, phon, w);
        for &f in &pts {
            let want = filter::target_curve_db(f as f64, filter::REFERENCE_PHON, phon, cap, 0.0, nyq)
                + w * filter::signature_response_db(f, sr, w);
            let got = total_curve_db(&d, f, sr);
            print!(" {:>+8.2}", got);
            let e = (got - want).abs();
            if e > worst_err {
                worst_err = e;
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
        "  采样点总响应与解析目标最大差 {:.2} dB（拟合是锚点上的最小二乘，非锚点不保证）",
        worst_err
    );
    println!(
        "  1 kHz：等响部分最大 |响应| {:.2} dB（目标 0，PRD 要求 <=0.50）| 含 Harman 裙边的总响应最大 {:.2} dB | -15 dB @ 180 Hz 总提升 {:+.2} dB",
        k_iso, k_total, at180
    );
    println!(
        "  [9] 判定: 1 kHz 等响偏差 <=0.50 dB {} | -15 dB @ 180 Hz 总提升在 +8.0..+11.5 {}",
        if k_iso <= 0.5 { "PASS" } else { "FAIL" },
        if at180 >= 8.0 && at180 <= 11.5 { "PASS" } else { "FAIL" }
    );

    println!();
    println!("[10] 节目型合成信号（6 分量，峰值 0.5）的限幅统计");
    let freqs = [60.0f32, 120.0, 250.0, 1000.0, 3000.0, 8000.0];
    let amps = [1.0f32, 0.6, 0.5, 0.4, 0.25, 0.15];
    let sum_a: f32 = amps.iter().sum();
    let norm = 0.5 / sum_a;
    for v_db in vols {
        let phon = filter::phon_for_volume(v_db);
        let w = filter::signature_weight(v_db);
        let d = filter::design(sr, filter::REFERENCE_PHON, phon, cap, 0.0, w);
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
        println!(
            "  音量 {:+5.1} dB | 限幅前峰值 {:.3} | 输出峰值 {:.3} | 限幅占比 {:.2}%",
            v_db,
            peak_raw,
            peak_out,
            100.0 * engaged as f32 / total as f32
        );
    }
}
