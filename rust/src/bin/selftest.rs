#[allow(dead_code)]
#[path = "../filter.rs"]
mod filter;
#[path = "../iso226.rs"]
mod iso226;

fn main() {
    println!("[1] ISO 226 曲线与 A-weighting 交叉校验 (phon=40)");
    println!("    A-weighting 由 40-phon 曲线导出，故 40-phon 声压级应约等于 40 - A(f)");
    let probes: [f64; 12] = [
        20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 10000.0, 12500.0, 20000.0,
    ];
    for f in probes {
        let got = iso226::spl_for_phon_at(f, 40.0);
        let want = 40.0 - iso226::a_weighting_db(f);
        println!(
            "  {:>8.0} Hz  spl {:>7.2}  a-ref {:>7.2}  d={:+.2}",
            f,
            got,
            want,
            got - want
        );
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

    println!();
    println!("[4] 滤波器拟合误差 (48 kHz, 90->40 phon, 上限 15 dB)");
    let sr = 48000.0f32;
    let d = filter::design(sr, 90.0, 40.0, 15.0, 0.0);
    let nyq = (sr as f64) * 0.44;
    let mut worst = 0.0f32;
    let mut worst_f = 0.0f32;
    for a in 0..iso226::ANCHOR_COUNT {
        let f = iso226::anchor_frequency(a) as f32;
        let want = filter::target_curve_db(f as f64, 90.0, 40.0, 15.0, 0.0, nyq);
        let mut got = 0.0f32;
        for i in 0..filter::SECTIONS {
            let m = d.coeffs[i].mag_at(f, sr).max(1.0e-9);
            got += 20.0 * m.log10();
        }
        let err = (got - want).abs();
        if err > worst {
            worst = err;
            worst_f = f;
        }
        if a % 3 == 0 || err > 1.0 {
            println!(
                "  {:>8.0} Hz  want {:>6.2}  got {:>6.2}  err {:>5.2}",
                f, want, got, err
            );
        }
    }
    println!(
        "  最差误差 {:.2} dB @ {:.0} Hz | preamp {:.2} dB | 单段最大提升 {:.2} dB",
        worst, worst_f, d.preamp_db, d.peak_boost_db
    );

    println!();
    println!("[5] 低音量档位下的补偿量");
    for v in [-60.0f64, -50.0, -40.0, -30.0, -20.0, -10.0, 0.0] {
        let phon = (90.0 + v).clamp(30.0, 90.0);
        let lf = iso226::compensation_db(50.0, 90.0, phon);
        let hf = iso226::compensation_db(2000.0, 90.0, phon);
        println!(
            "  音量 {:>5.1} dB -> {:>4.1} phon | 50Hz {:>+6.2} | 2kHz {:>+6.2}",
            v, phon, lf, hf
        );
    }

    println!();
    println!("[6] 真实链路峰值：输入满幅正弦，音量线性增益先乘，再过补偿与限幅");
    for v_db in [0.0f32, -6.0, -12.0, -20.0, -30.0, -40.0] {
        let phon = (90.0 + v_db as f64).clamp(30.0, 90.0);
        let d = filter::design(sr, 90.0, phon, 15.0, 0.0);
        let vol = 10f32.powf(v_db / 20.0);
        let gain = vol * 10f32.powf(d.preamp_db / 20.0);
        let mut coeffs = [filter::Coeffs::BYPASS; filter::SECTIONS];
        coeffs.copy_from_slice(&d.coeffs);
        let mut st = [filter::State::default(); filter::SECTIONS];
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
            "  音量 {:>5.1} dB | 限幅前峰值 {:>5.2} | 输出峰值 {:>5.2} | 限幅占比 {:>4.1}%",
            v_db,
            peak_raw,
            peak_out,
            100.0 * engaged as f32 / total as f32
        );
    }

    println!();
    println!("[7] 采样率兼容性：各档采样率下的最差拟合误差 (90->40 phon)");
    for sr_hz in [44100.0f32, 48000.0, 96000.0, 192000.0] {
        let dd = filter::design(sr_hz, 90.0, 40.0, 15.0, 0.0);
        let ny = (sr_hz as f64) * 0.44;
        let mut w = 0.0f32;
        let mut wf = 0.0f32;
        for a in 0..iso226::ANCHOR_COUNT {
            let f = iso226::anchor_frequency(a) as f32;
            let want = filter::target_curve_db(f as f64, 90.0, 40.0, 15.0, 0.0, ny);
            let mut got = 0.0f32;
            for i in 0..filter::SECTIONS {
                got += 20.0 * dd.coeffs[i].mag_at(f, sr_hz).max(1.0e-9).log10();
            }
            let e = (got - want).abs();
            if e > w {
                w = e;
                wf = f;
            }
        }
        println!(
            "  {:>6.0} Hz | 拟合误差 {:.2} dB @ {:.0} Hz | 前级 {:.2} dB",
            sr_hz, w, wf, dd.preamp_db
        );
    }

    println!();
    println!("[8] 稳定性：长时间满幅运行后状态量是否发散");
    let dd = filter::design(sr, 90.0, 40.0, 15.0, 0.0);
    let mut coeffs = [filter::Coeffs::BYPASS; filter::SECTIONS];
    coeffs.copy_from_slice(&dd.coeffs);
    let mut st = [filter::State::default(); filter::SECTIONS];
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
    }
    println!("  5 秒后最大状态量 {:.4} (有限即稳定)", max_state);
}
