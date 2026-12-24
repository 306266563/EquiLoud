mod abi;
mod config;
mod engine;
mod filter;
mod iso226;

use crate::abi::*;
use core::ffi::{c_char, c_void};

static LIBRARY_NAME: &[u8] = b"equiloud\0";
static LIBRARY_IMPLEMENTOR: &[u8] = b"equiloud\0";

unsafe extern "C" fn create_effect(
    uuid: *const EffectUuid,
    _session_id: i32,
    _io_id: i32,
    handle: *mut EffectHandle,
) -> i32 {
    engine::create(uuid, handle)
}

unsafe extern "C" fn create_effect_3_1(
    uuid: *const EffectUuid,
    _session_id: i32,
    _io_id: i32,
    _device_id: i32,
    handle: *mut EffectHandle,
) -> i32 {
    engine::create(uuid, handle)
}

unsafe extern "C" fn release_effect(handle: EffectHandle) -> i32 {
    engine::release(handle)
}

unsafe extern "C" fn get_descriptor(
    uuid: *const EffectUuid,
    descriptor: *mut EffectDescriptor,
) -> i32 {
    engine::descriptor_for(uuid, descriptor)
}

#[no_mangle]
pub static AELI: EffectLibrary = EffectLibrary {
    tag: LIBRARY_TAG,
    version: EFFECT_LIBRARY_API_VERSION,
    name: LIBRARY_NAME.as_ptr() as *const c_char,
    implementor: LIBRARY_IMPLEMENTOR.as_ptr() as *const c_char,
    create_effect,
    release_effect,
    get_descriptor,
    create_effect_3_1,
};

#[no_mangle]
pub extern "C" fn equiloud_abi_probe() -> u32 {
    core::mem::size_of::<EffectConfig>() as u32
        | ((core::mem::size_of::<EffectDescriptor>() as u32) << 16)
}

#[no_mangle]
pub extern "C" fn equiloud_compensation_db(freq_hz: f32, volume_db: f32) -> f32 {
    let mode = crate::filter::Mode::Speaker;
    let phon = crate::filter::phon_for_volume(mode, volume_db);
    let weight = crate::filter::signature_weight(mode, volume_db);
    // 诊断辅助函数：签名层按 48 kHz 名义采样率计算，实时引擎用实际采样率。
    let iso = crate::iso226::compensation_db(freq_hz as f64, crate::filter::REFERENCE_PHON, phon);
    let sig = crate::filter::signature_response_db(mode, freq_hz, 48_000.0, weight) as f64;
    (iso + sig) as f32
}

#[no_mangle]
pub extern "C" fn equiloud_design_gains(
    sample_rate: f32,
    volume_db: f32,
    out: *mut f32,
    count: u32,
) -> f32 {
    if out.is_null() {
        return 0.0;
    }
    let mode = crate::filter::Mode::Speaker;
    let phon = crate::filter::phon_for_volume(mode, volume_db);
    let weight = crate::filter::signature_weight(mode, volume_db);
    let d = crate::filter::design(
        mode,
        crate::filter::DEFAULT_STRENGTH,
        sample_rate,
        crate::filter::REFERENCE_PHON,
        phon,
        0.0,
        weight,
    );
    let n = (count as usize).min(crate::filter::SECTIONS);
    unsafe {
        for i in 0..n {
            *out.add(i) = 20.0 * d.coeffs[i].mag_at(crate::filter::CENTERS[i], sample_rate).max(1.0e-9).log10();
        }
    }
    d.preamp_db
}

#[no_mangle]
pub extern "C" fn equiloud_void_probe() -> *mut c_void {
    core::ptr::null_mut()
}
