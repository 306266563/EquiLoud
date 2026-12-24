#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use crate::filter::{Mode, DEFAULT_STRENGTH};

pub const PROP_MODE: &str = "persist.equiloud.mode";
pub const PROP_STRENGTH: &str = "persist.equiloud.strength";

/// Candidate config files, in priority order. `/data/misc/audioserver` is the
/// audioserver's own 0700 data directory (present on xaga / Android 14,
/// SELinux type `audioserver_data_file`); `/data/misc/audio` is kept as the
/// v0.2-era candidate for devices where that directory is the one present.
pub const FILE_PATHS: [&str; 2] = [
    "/data/misc/audioserver/equiloud.conf",
    "/data/misc/audio/equiloud.conf",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Config {
    pub mode: Mode,
    pub strength: u8,
}

impl Config {
    pub const DEFAULT: Config = Config {
        mode: Mode::Speaker,
        strength: DEFAULT_STRENGTH,
    };

    pub fn parse_mode(raw: &str) -> Result<Mode, ConfigError> {
        match raw.trim() {
            "speaker" => Ok(Mode::Speaker),
            "iso" => Ok(Mode::Iso),
            "headphone" => Ok(Mode::Headphone),
            _ => Err(ConfigError::Mode),
        }
    }

    pub fn parse_strength(raw: &str) -> Result<u8, ConfigError> {
        let s = raw.trim();
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return Err(ConfigError::Strength);
        }
        let value = s.parse::<u32>().map_err(|_| ConfigError::Strength)?;
        if value > 100 {
            return Err(ConfigError::Strength);
        }
        Ok(value as u8)
    }

    /// Parse one property pair. A missing property means that field keeps its
    /// default; a present but invalid value rejects the whole configuration.
    pub fn parse_properties(mode: Option<&str>, strength: Option<&str>) -> Result<Config, ConfigError> {
        let mode = match mode {
            Some(s) => Self::parse_mode(s)?,
            None => Config::DEFAULT.mode,
        };
        let strength = match strength {
            Some(s) => Self::parse_strength(s)?,
            None => Config::DEFAULT.strength,
        };
        Ok(Config { mode, strength })
    }

    /// Parse the `key=value` file written by equiloud-ctl.sh. Blank lines and
    /// `#` comments are ignored, unknown keys and malformed lines are errors,
    /// and a missing field keeps its default.
    pub fn parse_file(text: &str) -> Result<Config, ConfigError> {
        let mut cfg = Config::DEFAULT;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line.split_once('=').ok_or(ConfigError::Syntax)?;
            match key.trim() {
                "mode" => cfg.mode = Self::parse_mode(value)?,
                "strength" => cfg.strength = Self::parse_strength(value)?,
                _ => return Err(ConfigError::Key),
            }
        }
        Ok(cfg)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConfigError {
    Mode,
    Strength,
    Syntax,
    Key,
}

impl ConfigError {
    #[allow(dead_code)] // human-readable detail for diagnostics; engine logs the generic invalid flag
    pub const fn message(self) -> &'static str {
        match self {
            ConfigError::Mode => "mode must be speaker, iso or headphone",
            ConfigError::Strength => "strength must be an integer from 0 to 100",
            ConfigError::Syntax => "configuration line is not key=value",
            ConfigError::Key => "unknown configuration key (expected mode / strength)",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Default,
    Prop,
    File,
    Denied,
}

impl Source {
    pub const fn name(self) -> &'static str {
        match self {
            Source::Default => "default",
            Source::Prop => "prop",
            Source::File => "file",
            Source::Denied => "denied",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Loaded {
    pub config: Config,
    pub invalid: bool,
    pub source: Source,
}

impl Default for Loaded {
    fn default() -> Self {
        Loaded {
            config: Config::DEFAULT,
            invalid: false,
            source: Source::Default,
        }
    }
}

/// Pure precedence rule for the two properties: `None, None` falls through to
/// the file; any present property selects the property pair, and an invalid
/// value there falls back to speaker/100 with `invalid = true` (never to a
/// half-applied configuration).
pub fn resolve_properties(mode: Option<&str>, strength: Option<&str>) -> Option<Loaded> {
    if mode.is_none() && strength.is_none() {
        return None;
    }
    Some(match Config::parse_properties(mode, strength) {
        Ok(config) => Loaded {
            config,
            invalid: false,
            source: Source::Prop,
        },
        Err(_) => Loaded {
            config: Config::DEFAULT,
            invalid: true,
            source: Source::Prop,
        },
    })
}

pub fn resolve_file(text: &str) -> Loaded {
    match Config::parse_file(text) {
        Ok(config) => Loaded {
            config,
            invalid: false,
            source: Source::File,
        },
        Err(_) => Loaded {
            config: Config::DEFAULT,
            invalid: true,
            source: Source::File,
        },
    }
}

#[cfg(target_os = "android")]
fn property(name: &str) -> Option<String> {
    use core::ffi::c_char;
    extern "C" {
        fn __system_property_get(name: *const c_char, value: *mut c_char) -> i32;
    }
    let cname = std::ffi::CString::new(name).ok()?;
    let mut buf = [0u8; 256];
    let len = unsafe { __system_property_get(cname.as_ptr(), buf.as_mut_ptr() as *mut c_char) };
    if len <= 0 {
        return None;
    }
    let n = (len as usize).min(buf.len() - 1);
    Some(String::from_utf8_lossy(&buf[..n]).into_owned())
}

/// Read the runtime configuration. Called only from non-realtime effect
/// commands, never from process(). Properties win when either is non-empty;
/// otherwise the first readable candidate file is used. A missing file is the
/// default, not an error; an unreadable existing file reports `source=denied`.
pub fn load() -> Loaded {
    #[cfg(target_os = "android")]
    {
        let p_mode = property(PROP_MODE);
        let p_strength = property(PROP_STRENGTH);
        if let Some(loaded) = resolve_properties(p_mode.as_deref(), p_strength.as_deref()) {
            return loaded;
        }
        let mut denied = false;
        for path in FILE_PATHS {
            match std::fs::read_to_string(path) {
                Ok(text) => return resolve_file(&text),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => {
                    denied = true;
                    continue;
                }
            }
        }
        if denied {
            return Loaded {
                config: Config::DEFAULT,
                invalid: false,
                source: Source::Denied,
            };
        }
        Loaded::default()
    }
    #[cfg(not(target_os = "android"))]
    {
        Loaded::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_boundaries() {
        assert_eq!(Config::parse_properties(None, None), Ok(Config::DEFAULT));
        assert_eq!(Config::parse_strength("0"), Ok(0));
        assert_eq!(Config::parse_strength("100"), Ok(100));
        assert_eq!(Config::parse_strength(" 007 "), Ok(7));
        assert_eq!(Config::parse_mode(" speaker "), Ok(Mode::Speaker));
        assert_eq!(Config::parse_mode("iso"), Ok(Mode::Iso));
        assert_eq!(Config::parse_mode("headphone"), Ok(Mode::Headphone));
    }

    #[test]
    fn invalid_atom_is_rejected() {
        for bad in ["", "101", "-1", "+2", "1.0", "abc", "5 0", "10a"] {
            assert!(Config::parse_strength(bad).is_err(), "accepted strength {bad:?}");
        }
        for bad in ["", "Speaker", "earbud", "head phones"] {
            assert!(Config::parse_mode(bad).is_err(), "accepted mode {bad:?}");
        }
    }

    #[test]
    fn properties_pair_priority_and_whole_file_fallback() {
        assert_eq!(resolve_properties(None, None), None);
        assert_eq!(
            Config::parse_properties(Some("iso"), None),
            Ok(Config { mode: Mode::Iso, strength: 100 })
        );
        assert_eq!(Config::parse_properties(None, Some("42")), Ok(Config { mode: Mode::Speaker, strength: 42 }));
        let good = resolve_properties(Some("headphone"), Some("25")).unwrap();
        assert_eq!(good, Loaded { config: Config { mode: Mode::Headphone, strength: 25 }, invalid: false, source: Source::Prop });
        let bad = resolve_properties(Some("iso"), Some("101")).unwrap();
        assert_eq!(bad, Loaded { config: Config::DEFAULT, invalid: true, source: Source::Prop });
    }

    #[test]
    fn file_parser_comments_crlf_duplicates_and_errors() {
        let text = "# comment\r\n\r\n mode=headphone \r\nstrength=025\nstrength=37\n";
        assert_eq!(Config::parse_file(text), Ok(Config { mode: Mode::Headphone, strength: 37 }));
        assert_eq!(Config::parse_file("mode=iso\n"), Ok(Config { mode: Mode::Iso, strength: 100 }));
        assert_eq!(Config::parse_file("strength=60"), Ok(Config { mode: Mode::Speaker, strength: 60 }));
        assert!(matches!(Config::parse_file("mode iso\n"), Err(ConfigError::Syntax)));
        assert!(matches!(Config::parse_file("mode=iso\nbass=6\n"), Err(ConfigError::Key)));
        assert!(matches!(Config::parse_file("mode=iso\nstrength=101\n"), Err(ConfigError::Strength)));
        assert!(matches!(Config::parse_file("mode=iso\nstrength=+5\n"), Err(ConfigError::Strength)));
    }

    #[test]
    fn file_source_valid_and_invalid() {
        assert_eq!(
            resolve_file("mode=iso\nstrength=50\n"),
            Loaded { config: Config { mode: Mode::Iso, strength: 50 }, invalid: false, source: Source::File }
        );
        assert_eq!(
            resolve_file("mode=iso\nstrength=1000\n"),
            Loaded { config: Config::DEFAULT, invalid: true, source: Source::File }
        );
        assert_eq!(
            resolve_file("# only comments\n\n"),
            Loaded { config: Config::DEFAULT, invalid: false, source: Source::File }
        );
        assert_eq!(Source::Default.name(), "default");
        assert_eq!(Source::Prop.name(), "prop");
        assert_eq!(Source::File.name(), "file");
        assert_eq!(Source::Denied.name(), "denied");
    }
}
