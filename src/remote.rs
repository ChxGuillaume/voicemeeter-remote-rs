use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum LevelKind {
    AfterMute = 2,
    Output = 3,
}

pub(crate) trait Remote {
    fn login(&self) -> i32;
    fn logout(&self);
    fn dirty(&self) -> i32;
    fn kind(&self) -> Result<i32>;
    fn version(&self) -> Result<u32>;
    fn number(&self, name: &str) -> Result<f32>;
    fn text(&self, name: &str) -> Result<String>;
    fn set_number(&self, name: &str, value: f32) -> Result<()>;
    fn set_text(&self, name: &str, value: &str) -> Result<()>;
    fn script(&self, script: &str) -> Result<()>;
    fn level(&self, kind: LevelKind, channel: usize) -> Result<f32>;
}

pub(crate) fn check(code: i32) -> Result<()> {
    match code {
        0 => Ok(()),
        -2 => Err(Error::NotRunning),
        code => Err(Error::Unexpected(code)),
    }
}

pub(crate) fn check_parameter(code: i32, name: &str) -> Result<()> {
    match code {
        -3 | -5 => Err(Error::UnknownParameter(name.to_owned())),
        code => check(code),
    }
}
