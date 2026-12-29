pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("Voicemeeter is not installed on this computer")]
    NotInstalled,
    #[error("could not load the Voicemeeter Remote library: {0}")]
    Library(#[from] libloading::Error),
    #[error("Voicemeeter refused the login ({0})")]
    Login(i32),
    #[error("Voicemeeter is not running")]
    NotRunning,
    #[error("this Voicemeeter has no strip {0}")]
    NoStrip(usize),
    #[error("this Voicemeeter has no bus {0}")]
    NoBus(usize),
    #[error("a gain must be between -60 and 12 dB, not {0}")]
    InvalidGain(f32),
    #[error("Voicemeeter doesn't know the parameter {0}")]
    UnknownParameter(String),
    #[error("text sent to Voicemeeter can't contain a null character")]
    InvalidText,
    #[error("line {0} of the script is wrong")]
    Script(i32),
    #[error("Voicemeeter answered with an unexpected value ({0})")]
    Unexpected(i32),
    #[error("the connection to Voicemeeter is closed")]
    Closed,
}
