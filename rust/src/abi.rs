#![allow(non_camel_case_types)]
#![allow(dead_code)]

use core::ffi::{c_char, c_void};

pub const EFFECT_CONTROL_API_VERSION: u32 = (2 << 16) | 0;
pub const EFFECT_LIBRARY_API_VERSION: u32 = (3 << 16) | 0;

pub const EFFECT_CMD_INIT: u32 = 0;
pub const EFFECT_CMD_SET_CONFIG: u32 = 1;
pub const EFFECT_CMD_RESET: u32 = 2;
pub const EFFECT_CMD_ENABLE: u32 = 3;
pub const EFFECT_CMD_DISABLE: u32 = 4;
pub const EFFECT_CMD_SET_PARAM: u32 = 5;
pub const EFFECT_CMD_GET_PARAM: u32 = 8;
pub const EFFECT_CMD_SET_DEVICE: u32 = 9;
pub const EFFECT_CMD_SET_VOLUME: u32 = 10;
pub const EFFECT_CMD_SET_AUDIO_MODE: u32 = 11;
pub const EFFECT_CMD_GET_CONFIG: u32 = 14;
pub const EFFECT_CMD_SET_AUDIO_SOURCE: u32 = 19;

pub const EFFECT_FLAG_TYPE_INSERT: u32 = 0;
pub const EFFECT_FLAG_INSERT_ANY: u32 = 0;
pub const EFFECT_FLAG_INSERT_LAST: u32 = 16;
pub const EFFECT_FLAG_VOLUME_IND: u32 = 128;
pub const EFFECT_FLAG_DEVICE_IND: u32 = 512;

pub const EFFECT_CONFIG_BUFFER: u16 = 0x01;
pub const EFFECT_CONFIG_SMP_RATE: u16 = 0x02;
pub const EFFECT_CONFIG_CHANNELS: u16 = 0x04;
pub const EFFECT_CONFIG_FORMAT: u16 = 0x08;
pub const EFFECT_CONFIG_ALL: u16 = 0x1f;

pub const EFFECT_BUFFER_ACCESS_WRITE: u8 = 0;
pub const EFFECT_BUFFER_ACCESS_ACCUMULATE: u8 = 2;

pub const AUDIO_FORMAT_PCM_16_BIT: u32 = 0x0000_0001;
pub const AUDIO_FORMAT_PCM_FLOAT: u32 = 0x0000_0005;
pub const AUDIO_FORMAT_MASK: u32 = 0x00ff_ffff;

pub const ENODATA: i32 = 61;
pub const EINVAL: i32 = 22;
pub const ENODEV: i32 = 19;
pub const ENOENT: i32 = 2;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct EffectUuid {
    pub time_low: u32,
    pub time_mid: u16,
    pub time_hi_and_version: u16,
    pub clock_seq: u16,
    pub node: [u8; 6],
}

pub const NULL_UUID: EffectUuid = EffectUuid {
    time_low: 0xec71_78ec,
    time_mid: 0xe5e1,
    time_hi_and_version: 0x4432,
    clock_seq: 0xa3f4,
    node: [0x46, 0x57, 0xe6, 0x79, 0x52, 0x10],
};

pub const TYPE_UUID: EffectUuid = EffectUuid {
    time_low: 0xc8e7_0ecd,
    time_mid: 0x48ca,
    time_hi_and_version: 0x456e,
    clock_seq: 0x8caa,
    node: [0x00, 0x02, 0xa5, 0xd5, 0xc5, 0x1b],
};

pub const IMPL_UUID: EffectUuid = EffectUuid {
    time_low: 0x6c7a_1e2f,
    time_mid: 0x3b4d,
    time_hi_and_version: 0x4a9c,
    clock_seq: 0x9f21,
    node: [0x8e, 0x5d, 0x7c, 0x0a, 0x1b, 0x34],
};

pub const STRING_LEN_MAX: usize = 64;

#[repr(C)]
pub struct EffectDescriptor {
    pub type_: EffectUuid,
    pub uuid: EffectUuid,
    pub api_version: u32,
    pub flags: u32,
    pub cpu_load: u16,
    pub memory_usage: u16,
    pub name: [c_char; STRING_LEN_MAX],
    pub implementor: [c_char; STRING_LEN_MAX],
}

#[repr(C)]
pub struct AudioBuffer {
    pub frame_count: usize,
    pub raw: *mut c_void,
}

pub type BufferFunction = extern "C" fn(cookie: *mut c_void, buffer: *mut AudioBuffer) -> i32;

#[repr(C)]
pub struct BufferProvider {
    pub get_buffer: Option<BufferFunction>,
    pub release_buffer: Option<BufferFunction>,
    pub cookie: *mut c_void,
}

#[repr(C)]
pub struct BufferConfig {
    pub buffer: AudioBuffer,
    pub sampling_rate: u32,
    pub channels: u32,
    pub buffer_provider: BufferProvider,
    pub format: u8,
    pub access_mode: u8,
    pub mask: u16,
}

impl Clone for BufferConfig {
    fn clone(&self) -> Self {
        BufferConfig {
            buffer: AudioBuffer {
                frame_count: self.buffer.frame_count,
                raw: self.buffer.raw,
            },
            sampling_rate: self.sampling_rate,
            channels: self.channels,
            buffer_provider: BufferProvider {
                get_buffer: self.buffer_provider.get_buffer,
                release_buffer: self.buffer_provider.release_buffer,
                cookie: self.buffer_provider.cookie,
            },
            format: self.format,
            access_mode: self.access_mode,
            mask: self.mask,
        }
    }
}

pub const EMPTY_BUFFER_CONFIG: BufferConfig = BufferConfig {
    buffer: AudioBuffer {
        frame_count: 0,
        raw: core::ptr::null_mut(),
    },
    sampling_rate: 48000,
    channels: 2,
    buffer_provider: BufferProvider {
        get_buffer: None,
        release_buffer: None,
        cookie: core::ptr::null_mut(),
    },
    format: 1,
    access_mode: EFFECT_BUFFER_ACCESS_WRITE,
    mask: 0,
};

#[repr(C)]
pub struct EffectConfig {
    pub input_cfg: BufferConfig,
    pub output_cfg: BufferConfig,
}

impl Clone for EffectConfig {
    fn clone(&self) -> Self {
        EffectConfig {
            input_cfg: self.input_cfg.clone(),
            output_cfg: self.output_cfg.clone(),
        }
    }
}

#[repr(C)]
pub struct EffectParam {
    pub status: i32,
    pub psize: u32,
    pub vsize: u32,
}

pub type EffectHandle = *mut *const EffectInterface;

#[repr(C)]
pub struct EffectInterface {
    pub process: unsafe extern "C" fn(
        self_: EffectHandle,
        in_buffer: *mut AudioBuffer,
        out_buffer: *mut AudioBuffer,
    ) -> i32,
    pub command: unsafe extern "C" fn(
        self_: EffectHandle,
        cmd_code: u32,
        cmd_size: u32,
        cmd_data: *mut c_void,
        reply_size: *mut u32,
        reply_data: *mut c_void,
    ) -> i32,
    pub get_descriptor: unsafe extern "C" fn(
        self_: EffectHandle,
        descriptor: *mut EffectDescriptor,
    ) -> i32,
    pub process_reverse: Option<
        unsafe extern "C" fn(
            self_: EffectHandle,
            in_buffer: *mut AudioBuffer,
            out_buffer: *mut AudioBuffer,
        ) -> i32,
    >,
}

#[repr(C)]
pub struct EffectLibrary {
    pub tag: u32,
    pub version: u32,
    pub name: *const c_char,
    pub implementor: *const c_char,
    pub create_effect: unsafe extern "C" fn(
        uuid: *const EffectUuid,
        session_id: i32,
        io_id: i32,
        handle: *mut EffectHandle,
    ) -> i32,
    pub release_effect: unsafe extern "C" fn(handle: EffectHandle) -> i32,
    pub get_descriptor: unsafe extern "C" fn(
        uuid: *const EffectUuid,
        descriptor: *mut EffectDescriptor,
    ) -> i32,
    pub create_effect_3_1: unsafe extern "C" fn(
        uuid: *const EffectUuid,
        session_id: i32,
        io_id: i32,
        device_id: i32,
        handle: *mut EffectHandle,
    ) -> i32,
}

unsafe impl Sync for EffectLibrary {}

pub const LIBRARY_TAG: u32 = (b'A' as u32) << 24 | (b'E' as u32) << 16 | (b'L' as u32) << 8 | b'T' as u32;

pub fn fill_string(dst: &mut [c_char; STRING_LEN_MAX], src: &[u8]) {
    let n = src.len().min(STRING_LEN_MAX - 1);
    for i in 0..n {
        dst[i] = src[i] as c_char;
    }
    dst[n] = 0;
}
