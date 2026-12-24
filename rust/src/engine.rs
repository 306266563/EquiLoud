use crate::abi::*;
use crate::config;
use crate::filter::{self, Coeffs, Design, State, MAX_CHANNELS, SECTIONS, SIG_SECTIONS};
use core::ffi::c_void;

const MIN_CUT_DB: f64 = 0.0;
const REDESIGN_THRESHOLD_DB: f32 = 0.35;
const DIAG_PATH: &str = "/data/local/tmp/equiloud_fx.log";

#[cfg(target_os = "android")]
#[link(name = "log")]
extern "C" {
    fn __android_log_write(prio: i32, tag: *const core::ffi::c_char, text: *const core::ffi::c_char) -> i32;
}

#[inline]
fn channel_count(mask: u32) -> usize {
    let n = (mask & 0x000f_ffff).count_ones() as usize;
    if n == 0 || n > MAX_CHANNELS {
        2
    } else {
        n
    }
}

#[inline]
fn gain_to_db(v: f32) -> f32 {
    if v <= 1.0e-6 {
        -120.0
    } else {
        20.0 * v.log10()
    }
}

#[repr(C)]
pub struct Engine {
    itfe: *const EffectInterface,
    config: EffectConfig,
    sample_rate: f32,
    channels: usize,
    format: u32,
    volume_db: f32,
    last_log_db: f32,
    mode: filter::Mode,
    strength: u8,
    config_invalid: bool,
    config_source: config::Source,
    active_phon: f64,
    active_weight: f32,
    design: Design,
    states: [[State; SECTIONS]; MAX_CHANNELS],
    sig_states: [[State; SIG_SECTIONS]; MAX_CHANNELS],
    enabled: bool,
}

impl Engine {
    fn new() -> Self {
        let mode = filter::Mode::Speaker;
        let strength = filter::DEFAULT_STRENGTH;
        let weight = filter::signature_weight(mode, 0.0);
        let design = filter::design(
            mode,
            strength,
            48000.0,
            filter::REFERENCE_PHON,
            filter::REFERENCE_PHON,
            MIN_CUT_DB,
            weight,
        );
        Engine {
            itfe: &INTERFACE,
            config: EffectConfig {
                input_cfg: EMPTY_BUFFER_CONFIG.clone(),
                output_cfg: EMPTY_BUFFER_CONFIG.clone(),
            },
            sample_rate: 48000.0,
            channels: 2,
            format: AUDIO_FORMAT_PCM_16_BIT,
            volume_db: 0.0,
            last_log_db: 0.0,
            mode,
            strength,
            config_invalid: false,
            config_source: config::Source::Default,
            active_phon: filter::REFERENCE_PHON,
            active_weight: weight,
            design,
            states: [[State::default(); SECTIONS]; MAX_CHANNELS],
            sig_states: [[State::default(); SIG_SECTIONS]; MAX_CHANNELS],
            enabled: false,
        }
    }

    fn reset_state(&mut self) {
        self.states = [[State::default(); SECTIONS]; MAX_CHANNELS];
        self.sig_states = [[State::default(); SIG_SECTIONS]; MAX_CHANNELS];
    }

    /// 诊断：最近一次收到的音量与据此算出的 phon/权重。
    /// 先尝试追加到 /data/local/tmp/equiloud_fx.log（audioserver 可能被 SELinux 拒绝），
    /// 同时写 logcat（tag=EquiLoud），Action 状态卡两处都会找。
    fn diag_log(&self, note: &str) {
        use std::io::Write;
        let phon = filter::phon_for_volume(self.mode, self.volume_db);
        let weight = filter::signature_weight(self.mode, self.volume_db);
        let line = format!(
            "vol={:+.1} dB phon={:.1} weight={:.2} boost={:+.1} dB mode={} strength={} source={}{} {}",
            self.volume_db,
            phon,
            weight,
            self.design.peak_boost_db,
            self.mode.name(),
            self.strength,
            self.config_source.name(),
            if self.config_invalid { " invalid=1 invalid config" } else { "" },
            note
        );
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(DIAG_PATH) {
            let _ = writeln!(f, "{}", line);
        }
        #[cfg(target_os = "android")]
        unsafe {
            if let Ok(text) = std::ffi::CString::new(line) {
                __android_log_write(4, b"EquiLoud\0".as_ptr() as *const core::ffi::c_char, text.as_ptr());
            }
        }
    }

    /// Non-realtime configuration load. Returns true when anything the engine
    /// reports or uses changed, including invalid/source metadata.
    fn poll_config(&mut self) -> bool {
        let loaded = config::load();
        let changed = loaded.config.mode != self.mode
            || loaded.config.strength != self.strength
            || loaded.invalid != self.config_invalid
            || loaded.source != self.config_source;
        if changed {
            self.mode = loaded.config.mode;
            self.strength = loaded.config.strength;
            self.config_invalid = loaded.invalid;
            self.config_source = loaded.source;
        }
        changed
    }

    /// Poll in a non-volume command (ENABLE / SET_DEVICE). A configuration
    /// change is applied immediately and logged as `config`, independent of
    /// how much the volume moved since the last log line.
    fn refresh_for_command(&mut self, note: &str) -> bool {
        if self.poll_config() {
            self.reset_state();
            self.redesign(true);
            self.last_log_db = self.volume_db;
            self.diag_log(note);
            true
        } else {
            false
        }
    }

    fn apply_config(&mut self, cfg: &EffectConfig) {
        let out = &cfg.output_cfg;
        if out.mask & EFFECT_CONFIG_SMP_RATE != 0 && out.sampling_rate >= 8000 {
            self.sample_rate = out.sampling_rate as f32;
        }
        if out.mask & EFFECT_CONFIG_CHANNELS != 0 {
            self.channels = channel_count(out.channels);
        }
        if out.mask & EFFECT_CONFIG_FORMAT != 0 {
            self.format = (out.format as u32) & AUDIO_FORMAT_MASK;
        }
        self.config = cfg.clone();
        let changed = self.poll_config();
        self.redesign(true);
        if changed {
            self.last_log_db = self.volume_db;
            self.diag_log("config");
        }
    }

    fn set_volume(&mut self, data: *mut c_void, size: u32) {
        let count = (size / 4) as usize;
        if data.is_null() || count == 0 {
            return;
        }
        let words = unsafe { core::slice::from_raw_parts(data as *const u32, count.min(MAX_CHANNELS)) };
        let mut loudest: u32 = 0;
        for &w in words {
            if w > loudest {
                loudest = w;
            }
        }
        let linear = loudest as f32 / 16_777_216.0;
        let db = gain_to_db(linear);
        let volume_changed = (db - self.volume_db).abs() > 0.05;
        if volume_changed {
            self.volume_db = db;
        }
        let config_changed = self.poll_config();
        if config_changed {
            self.reset_state();
            self.redesign(true);
            self.last_log_db = self.volume_db;
            self.diag_log("config");
            return;
        }
        if volume_changed {
            self.redesign(false);
        }
        if (db - self.last_log_db).abs() > 0.5 {
            self.last_log_db = db;
            self.diag_log("volume");
        }
    }

    fn redesign(&mut self, force: bool) {
        let mode = self.mode;
        let phon = filter::phon_for_volume(mode, self.volume_db);
        let weight = filter::signature_weight(mode, self.volume_db);
        if !force
            && (phon - self.active_phon).abs() < REDESIGN_THRESHOLD_DB as f64
            && (weight - self.active_weight).abs() < 0.01
        {
            return;
        }
        self.active_phon = phon;
        self.active_weight = weight;
        self.design = filter::design(
            mode,
            self.strength,
            self.sample_rate,
            filter::REFERENCE_PHON,
            phon,
            MIN_CUT_DB,
            weight,
        );
    }

    #[inline]
    fn preamp(&self) -> f32 {
        10f32.powf(self.design.preamp_db / 20.0)
    }

    unsafe fn process(
        &mut self,
        in_buffer: *mut AudioBuffer,
        out_buffer: *mut AudioBuffer,
    ) -> i32 {
        // strength=0 is a true bypass: return before touching any buffer,
        // exactly like a disabled effect. The limiter is not run either.
        if !self.enabled || self.strength == 0 {
            return ENODATA;
        }

        let (src, dst) = if !in_buffer.is_null() && !out_buffer.is_null() {
            ((*in_buffer).raw, (*out_buffer).raw)
        } else if !in_buffer.is_null() {
            ((*in_buffer).raw, (*in_buffer).raw)
        } else if !out_buffer.is_null() {
            ((*out_buffer).raw, (*out_buffer).raw)
        } else {
            let raw = self.config.output_cfg.buffer.raw;
            (raw, raw)
        };

        if src.is_null() || dst.is_null() {
            return EINVAL;
        }

        let frames = if !in_buffer.is_null() {
            (*in_buffer).frame_count
        } else if !out_buffer.is_null() {
            (*out_buffer).frame_count
        } else {
            self.config.output_cfg.buffer.frame_count
        };

        if frames == 0 {
            return 0;
        }

        let total = frames.saturating_mul(self.channels);
        let pre = self.preamp();
        let coeffs: [Coeffs; SECTIONS] = self.design.coeffs;
        let sig: [Coeffs; SIG_SECTIONS] = self.design.sig;

        match self.format {
            AUDIO_FORMAT_PCM_FLOAT => {
                let s = core::slice::from_raw_parts_mut(src as *mut f32, total);
                let d = core::slice::from_raw_parts_mut(dst as *mut f32, total);
                self.run_f32(s, d, pre, &coeffs, &sig, frames);
            }
            AUDIO_FORMAT_PCM_16_BIT => {
                let s = core::slice::from_raw_parts_mut(src as *mut i16, total);
                let d = core::slice::from_raw_parts_mut(dst as *mut i16, total);
                self.run_i16(s, d, pre, &coeffs, &sig, frames);
            }
            other => {
                if (other & 0x0000_001f) == 0x0000_0014 {
                    let s = core::slice::from_raw_parts_mut(src as *mut i32, total);
                    let d = core::slice::from_raw_parts_mut(dst as *mut i32, total);
                    self.run_i32(s, d, pre, &coeffs, &sig, frames);
                } else {
                    core::ptr::copy_nonoverlapping(
                        src as *const u8,
                        dst as *mut u8,
                        total * 2,
                    );
                }
            }
        }
        0
    }

    #[inline]
    fn run_f32(
        &mut self,
        s: &mut [f32],
        d: &mut [f32],
        pre: f32,
        coeffs: &[Coeffs; SECTIONS],
        sig: &[Coeffs; SIG_SECTIONS],
        frames: usize,
    ) {
        let ch = self.channels;
        for f in 0..frames {
            for c in 0..ch {
                let idx = f * ch + c;
                let mut x = s[idx] * pre;
                let st = &mut self.states[c];
                for k in 0..SECTIONS {
                    x = st[k].process(&coeffs[k], x);
                }
                let sst = &mut self.sig_states[c];
                for k in 0..SIG_SECTIONS {
                    x = sst[k].process(&sig[k], x);
                }
                d[idx] = filter::limit(x);
            }
        }
    }

    #[inline]
    fn run_i16(
        &mut self,
        s: &mut [i16],
        d: &mut [i16],
        pre: f32,
        coeffs: &[Coeffs; SECTIONS],
        sig: &[Coeffs; SIG_SECTIONS],
        frames: usize,
    ) {
        let ch = self.channels;
        let scale = 1.0 / 32768.0;
        for f in 0..frames {
            for c in 0..ch {
                let idx = f * ch + c;
                let mut x = s[idx] as f32 * scale * pre;
                let st = &mut self.states[c];
                for k in 0..SECTIONS {
                    x = st[k].process(&coeffs[k], x);
                }
                let sst = &mut self.sig_states[c];
                for k in 0..SIG_SECTIONS {
                    x = sst[k].process(&sig[k], x);
                }
                let y = filter::limit(x) * 32768.0;
                d[idx] = y.clamp(-32768.0, 32767.0) as i16;
            }
        }
    }

    #[inline]
    fn run_i32(
        &mut self,
        s: &mut [i32],
        d: &mut [i32],
        pre: f32,
        coeffs: &[Coeffs; SECTIONS],
        sig: &[Coeffs; SIG_SECTIONS],
        frames: usize,
    ) {
        let ch = self.channels;
        let scale = 1.0 / 2_147_483_648.0;
        for f in 0..frames {
            for c in 0..ch {
                let idx = f * ch + c;
                let mut x = s[idx] as f32 * scale * pre;
                let st = &mut self.states[c];
                for k in 0..SECTIONS {
                    x = st[k].process(&coeffs[k], x);
                }
                let sst = &mut self.sig_states[c];
                for k in 0..SIG_SECTIONS {
                    x = sst[k].process(&sig[k], x);
                }
                let y = filter::limit(x) * 2_147_483_648.0;
                d[idx] = y.clamp(-2_147_483_648.0, 2_147_483_647.0) as i32;
            }
        }
    }

    unsafe fn command(
        &mut self,
        cmd_code: u32,
        cmd_size: u32,
        cmd_data: *mut c_void,
        reply_size: *mut u32,
        reply_data: *mut c_void,
    ) -> i32 {
        match cmd_code {
            EFFECT_CMD_INIT => {
                self.volume_db = 0.0;
                self.last_log_db = 0.0;
                self.active_phon = filter::REFERENCE_PHON;
                self.active_weight = filter::signature_weight(filter::Mode::Speaker, 0.0);
                let _ = self.poll_config();
                self.reset_state();
                self.redesign(true);
                self.diag_log("init");
                write_status(reply_size, reply_data, 0)
            }
            EFFECT_CMD_SET_CONFIG => {
                if cmd_data.is_null() || cmd_size as usize != core::mem::size_of::<EffectConfig>() {
                    return EINVAL;
                }
                let cfg = unsafe { &*(cmd_data as *const EffectConfig) };
                self.apply_config(cfg);
                self.reset_state();
                write_status(reply_size, reply_data, 0)
            }
            EFFECT_CMD_RESET => {
                self.reset_state();
                0
            }
            EFFECT_CMD_ENABLE => {
                self.reset_state();
                self.enabled = true;
                self.refresh_for_command("config");
                write_status(reply_size, reply_data, 0)
            }
            EFFECT_CMD_DISABLE => {
                self.enabled = false;
                write_status(reply_size, reply_data, 0)
            }
            EFFECT_CMD_SET_VOLUME => {
                self.set_volume(cmd_data, cmd_size);
                0
            }
            EFFECT_CMD_SET_DEVICE => {
                self.refresh_for_command("config");
                0
            }
            EFFECT_CMD_SET_AUDIO_MODE | EFFECT_CMD_SET_AUDIO_SOURCE => 0,
            EFFECT_CMD_GET_CONFIG => {
                if reply_data.is_null() || reply_size.is_null() {
                    return EINVAL;
                }
                let need = core::mem::size_of::<EffectConfig>();
                if (unsafe { *reply_size } as usize) < need {
                    return EINVAL;
                }
                unsafe {
                    core::ptr::copy_nonoverlapping(
                        &self.config as *const EffectConfig,
                        reply_data as *mut EffectConfig,
                        1,
                    );
                    *reply_size = need as u32;
                }
                0
            }
            EFFECT_CMD_SET_PARAM | EFFECT_CMD_GET_PARAM => {
                write_status(reply_size, reply_data, EINVAL)
            }
            _ => EINVAL,
        }
    }
}

fn write_status(reply_size: *mut u32, reply_data: *mut c_void, status: i32) -> i32 {
    if !reply_size.is_null() {
        unsafe {
            if *reply_size >= 4 && !reply_data.is_null() {
                *(reply_data as *mut i32) = status;
            }
            *reply_size = if reply_data.is_null() { 0 } else { 4 };
        }
    }
    0
}

unsafe extern "C" fn process_entry(
    self_: EffectHandle,
    in_buffer: *mut AudioBuffer,
    out_buffer: *mut AudioBuffer,
) -> i32 {
    if self_.is_null() {
        return EINVAL;
    }
    let engine = &mut *(self_ as *mut Engine);
    engine.process(in_buffer, out_buffer)
}

unsafe extern "C" fn command_entry(
    self_: EffectHandle,
    cmd_code: u32,
    cmd_size: u32,
    cmd_data: *mut c_void,
    reply_size: *mut u32,
    reply_data: *mut c_void,
) -> i32 {
    if self_.is_null() {
        return EINVAL;
    }
    let engine = &mut *(self_ as *mut Engine);
    engine.command(cmd_code, cmd_size, cmd_data, reply_size, reply_data)
}

unsafe extern "C" fn get_descriptor_entry(
    self_: EffectHandle,
    descriptor: *mut EffectDescriptor,
) -> i32 {
    if self_.is_null() || descriptor.is_null() {
        return EINVAL;
    }
    unsafe {
        write_descriptor(&mut *descriptor);
    }
    0
}

fn write_descriptor(d: &mut EffectDescriptor) {
    d.type_ = TYPE_UUID;
    d.uuid = IMPL_UUID;
    d.api_version = EFFECT_CONTROL_API_VERSION;
    d.flags = EFFECT_FLAG_TYPE_INSERT
        | EFFECT_FLAG_INSERT_LAST
        | EFFECT_FLAG_VOLUME_IND
        | EFFECT_FLAG_DEVICE_IND;
    d.cpu_load = 90;
    d.memory_usage = 40;
    fill_string(&mut d.name, b"EquiLoud");
    fill_string(&mut d.implementor, b"EquiLoud");
}

pub static INTERFACE: EffectInterface = EffectInterface {
    process: process_entry,
    command: command_entry,
    get_descriptor: get_descriptor_entry,
    process_reverse: None,
};

pub unsafe fn create(uuid: *const EffectUuid, handle: *mut EffectHandle) -> i32 {
    if uuid.is_null() || handle.is_null() {
        return EINVAL;
    }
    let requested = unsafe { *uuid };
    if requested != IMPL_UUID && requested != TYPE_UUID && requested != NULL_UUID {
        return ENOENT;
    }
    let engine = Box::new(Engine::new());
    unsafe {
        *handle = Box::into_raw(engine) as EffectHandle;
    }
    0
}

pub unsafe fn release(handle: EffectHandle) -> i32 {
    if handle.is_null() {
        return EINVAL;
    }
    unsafe {
        drop(Box::from_raw(handle as *mut Engine));
    }
    0
}

pub unsafe fn descriptor_for(uuid: *const EffectUuid, out: *mut EffectDescriptor) -> i32 {
    if uuid.is_null() || out.is_null() {
        return EINVAL;
    }
    let requested = unsafe { *uuid };
    if requested != IMPL_UUID && requested != TYPE_UUID && requested != NULL_UUID {
        return ENOENT;
    }
    unsafe {
        write_descriptor(&mut *out);
    }
    0
}
