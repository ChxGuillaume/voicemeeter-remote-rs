#![allow(unsafe_code)]

use std::ffi::{c_char, CString};
use std::path::{Path, PathBuf};

use libloading::Library;

use crate::error::{Error, Result};
use crate::remote::{check, check_parameter, LevelKind, Remote};

const FILE: &str = if cfg!(target_pointer_width = "64") {
    "VoicemeeterRemote64.dll"
} else {
    "VoicemeeterRemote.dll"
};
const TEXT_LENGTH: usize = 1024;

type NoArguments = unsafe extern "system" fn() -> i32;
type GetInteger = unsafe extern "system" fn(*mut i32) -> i32;
type GetNumber = unsafe extern "system" fn(*const c_char, *mut f32) -> i32;
type GetText = unsafe extern "system" fn(*const c_char, *mut u16) -> i32;
type SetNumber = unsafe extern "system" fn(*const c_char, f32) -> i32;
type SetText = unsafe extern "system" fn(*const c_char, *const u16) -> i32;
type RunScript = unsafe extern "system" fn(*const u16) -> i32;
type GetLevel = unsafe extern "system" fn(i32, i32, *mut f32) -> i32;

pub(crate) struct VoicemeeterLibrary {
    login: NoArguments,
    logout: NoArguments,
    dirty: NoArguments,
    kind: GetInteger,
    version: GetInteger,
    get_number: GetNumber,
    get_text: GetText,
    set_number: SetNumber,
    set_text: SetText,
    script: RunScript,
    level: GetLevel,
    _library: Library,
}

#[cfg(windows)]
fn folder() -> Option<PathBuf> {
    const ENTRY: &str =
        r"Microsoft\Windows\CurrentVersion\Uninstall\VB:Voicemeeter {17359A74-1236-5467}";
    [r"SOFTWARE\WOW6432Node", "SOFTWARE"]
        .into_iter()
        .find_map(|root| {
            let entry = windows_registry::LOCAL_MACHINE
                .open(format!(r"{root}\{ENTRY}"))
                .ok()?;
            let uninstaller = entry.get_string("UninstallString").ok()?;
            Some(
                Path::new(uninstaller.trim_matches('"'))
                    .parent()?
                    .to_owned(),
            )
        })
}

#[cfg(not(windows))]
fn folder() -> Option<PathBuf> {
    None
}

impl VoicemeeterLibrary {
    pub fn installed() -> Result<Self> {
        let path = folder()
            .map(|folder| folder.join(FILE))
            .filter(|path| path.is_absolute() && path.is_file())
            .ok_or(Error::NotInstalled)?;
        Self::load(&path)
    }

    fn load(path: &Path) -> Result<Self> {
        unsafe {
            let library = Library::new(path)?;
            Ok(Self {
                login: *library.get(b"VBVMR_Login\0")?,
                logout: *library.get(b"VBVMR_Logout\0")?,
                dirty: *library.get(b"VBVMR_IsParametersDirty\0")?,
                kind: *library.get(b"VBVMR_GetVoicemeeterType\0")?,
                version: *library.get(b"VBVMR_GetVoicemeeterVersion\0")?,
                get_number: *library.get(b"VBVMR_GetParameterFloat\0")?,
                get_text: *library.get(b"VBVMR_GetParameterStringW\0")?,
                set_number: *library.get(b"VBVMR_SetParameterFloat\0")?,
                set_text: *library.get(b"VBVMR_SetParameterStringW\0")?,
                script: *library.get(b"VBVMR_SetParametersW\0")?,
                level: *library.get(b"VBVMR_GetLevel\0")?,
                _library: library,
            })
        }
    }
}

fn narrow(text: &str) -> Result<CString> {
    CString::new(text).map_err(|_| Error::InvalidText)
}

fn wide(text: &str) -> Result<Vec<u16>> {
    if text.contains('\0') {
        return Err(Error::InvalidText);
    }
    Ok(text.encode_utf16().chain([0]).collect())
}

fn from_wide(text: &[u16]) -> String {
    let end = text
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

impl Remote for VoicemeeterLibrary {
    fn login(&self) -> i32 {
        unsafe { (self.login)() }
    }

    fn logout(&self) {
        unsafe { (self.logout)() };
    }

    fn dirty(&self) -> i32 {
        unsafe { (self.dirty)() }
    }

    fn kind(&self) -> Result<i32> {
        let mut kind = 0;
        check(unsafe { (self.kind)(&mut kind) })?;
        Ok(kind)
    }

    fn version(&self) -> Result<u32> {
        let mut version = 0;
        check(unsafe { (self.version)(&mut version) })?;
        Ok(version as u32)
    }

    fn number(&self, name: &str) -> Result<f32> {
        let mut value = 0.0;
        let code = unsafe { (self.get_number)(narrow(name)?.as_ptr(), &mut value) };
        check_parameter(code, name)?;
        Ok(value)
    }

    fn text(&self, name: &str) -> Result<String> {
        let mut value = [0; TEXT_LENGTH];
        let code = unsafe { (self.get_text)(narrow(name)?.as_ptr(), value.as_mut_ptr()) };
        check_parameter(code, name)?;
        Ok(from_wide(&value))
    }

    fn set_number(&self, name: &str, value: f32) -> Result<()> {
        let code = unsafe { (self.set_number)(narrow(name)?.as_ptr(), value) };
        check_parameter(code, name)
    }

    fn set_text(&self, name: &str, value: &str) -> Result<()> {
        let code = unsafe { (self.set_text)(narrow(name)?.as_ptr(), wide(value)?.as_ptr()) };
        check_parameter(code, name)
    }

    fn script(&self, script: &str) -> Result<()> {
        match unsafe { (self.script)(wide(script)?.as_ptr()) } {
            line if line > 0 => Err(Error::Script(line)),
            code => check(code),
        }
    }

    fn level(&self, kind: LevelKind, channel: usize) -> Result<f32> {
        let mut value = 0.0;
        match unsafe { (self.level)(kind as i32, channel as i32, &mut value) } {
            -3 => Ok(0.0),
            code => check(code).map(|()| value),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_survives_the_trip() {
        assert_eq!(from_wide(&wide("Micro été 🎤").unwrap()), "Micro été 🎤");
        assert_eq!(from_wide(&[97, 0, 98]), "a");
        assert!(matches!(wide("a\0b"), Err(Error::InvalidText)));
        assert!(matches!(narrow("a\0b"), Err(Error::InvalidText)));
    }
}
