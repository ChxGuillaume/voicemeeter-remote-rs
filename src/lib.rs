#![doc = include_str!("../README.md")]

mod client;
mod error;
mod library;
mod mixer;
mod parameter;
mod remote;
#[cfg(test)]
mod testing;

pub use client::{Client, Event, Events};
pub use error::{Error, Result};
pub use mixer::{Bus, Kind, Levels, Mixer, Strip, GAIN_RANGE};
pub use parameter::{Control, Parameter, Section, EQ_BANDS};
