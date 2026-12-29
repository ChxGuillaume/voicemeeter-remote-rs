use std::ops::RangeInclusive;

use crate::error::{Error, Result};
use crate::remote::{LevelKind, Remote};

pub const GAIN_RANGE: RangeInclusive<f32> = -60.0..=12.0;

const HARDWARE_CHANNELS: usize = 2;
const VIRTUAL_CHANNELS: usize = 8;
const BUS_CHANNELS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum Kind {
    Standard,
    Banana,
    Potato,
}

impl Kind {
    pub(crate) fn from_code(code: i32) -> Result<Self> {
        match code {
            1 | 4 => Ok(Self::Standard),
            2 | 5 => Ok(Self::Banana),
            3 | 6 => Ok(Self::Potato),
            code => Err(Error::Unexpected(code)),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Standard => "Voicemeeter",
            Self::Banana => "Voicemeeter Banana",
            Self::Potato => "Voicemeeter Potato",
        }
    }

    pub fn hardware_strips(self) -> usize {
        match self {
            Self::Standard => 2,
            Self::Banana => 3,
            Self::Potato => 5,
        }
    }

    pub fn virtual_strips(self) -> usize {
        match self {
            Self::Standard => 1,
            Self::Banana => 2,
            Self::Potato => 3,
        }
    }

    pub fn strips(self) -> usize {
        self.hardware_strips() + self.virtual_strips()
    }

    pub fn physical_buses(self) -> usize {
        match self {
            Self::Standard => 1,
            Self::Banana => 3,
            Self::Potato => 5,
        }
    }

    pub fn buses(self) -> usize {
        self.physical_buses() + self.virtual_strips()
    }

    pub(crate) fn bus_names(self) -> impl Iterator<Item = String> {
        let physical = (1..=self.physical_buses()).map(|number| format!("A{number}"));
        physical.chain((1..=self.virtual_strips()).map(|number| format!("B{number}")))
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct Mixer {
    pub kind: Kind,
    pub version: String,
    pub strips: Vec<Strip>,
    pub buses: Vec<Bus>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct Strip {
    pub index: usize,
    pub label: String,
    pub device: Option<String>,
    pub hardware: bool,
    pub muted: bool,
    pub gain: f32,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct Bus {
    pub index: usize,
    pub name: String,
    pub label: String,
    pub device: Option<String>,
    pub muted: bool,
    pub gain: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct Levels {
    pub strips: Vec<f32>,
    pub buses: Vec<f32>,
}

fn device(remote: &dyn Remote, side: &str) -> Result<Option<String>> {
    let name = remote.text(&format!("{side}.device.name"))?;
    Ok((!name.is_empty()).then_some(name))
}

pub(crate) fn kind(remote: &dyn Remote) -> Result<Kind> {
    Kind::from_code(remote.kind()?)
}

fn strip(remote: &dyn Remote, kind: Kind, index: usize) -> Result<Strip> {
    let side = format!("Strip[{index}]");
    let hardware = index < kind.hardware_strips();
    Ok(Strip {
        index,
        label: remote.text(&format!("{side}.Label"))?,
        device: if hardware {
            device(remote, &side)?
        } else {
            None
        },
        hardware,
        muted: remote.number(&format!("{side}.Mute"))? != 0.0,
        gain: remote.number(&format!("{side}.Gain"))?,
    })
}

fn bus(remote: &dyn Remote, kind: Kind, index: usize, name: String) -> Result<Bus> {
    let side = format!("Bus[{index}]");
    let physical = kind.physical_buses();
    Ok(Bus {
        index,
        name,
        label: remote.text(&format!("{side}.Label"))?,
        device: if index < physical {
            device(remote, &side)?
        } else {
            None
        },
        muted: remote.number(&format!("{side}.Mute"))? != 0.0,
        gain: remote.number(&format!("{side}.Gain"))?,
    })
}

pub(crate) fn read(remote: &dyn Remote) -> Result<Mixer> {
    let kind = kind(remote)?;
    let [a, b, c, d] = remote.version()?.to_be_bytes();
    Ok(Mixer {
        kind,
        version: format!("{a}.{b}.{c}.{d}"),
        strips: (0..kind.strips())
            .map(|index| strip(remote, kind, index))
            .collect::<Result<_>>()?,
        buses: kind
            .bus_names()
            .enumerate()
            .map(|(index, name)| bus(remote, kind, index, name))
            .collect::<Result<_>>()?,
    })
}

pub(crate) fn levels(remote: &dyn Remote) -> Result<Levels> {
    let kind = kind(remote)?;
    let loudest = |level, first: usize, count: usize| {
        (first..first + count).try_fold(0.0_f32, |loudest, channel| {
            Ok::<_, Error>(loudest.max(remote.level(level, channel)?))
        })
    };
    let hardware = kind.hardware_strips();
    let strips = (0..kind.strips()).map(|index| {
        if index < hardware {
            loudest(
                LevelKind::AfterMute,
                index * HARDWARE_CHANNELS,
                HARDWARE_CHANNELS,
            )
        } else {
            let first = hardware * HARDWARE_CHANNELS + (index - hardware) * VIRTUAL_CHANNELS;
            loudest(LevelKind::AfterMute, first, VIRTUAL_CHANNELS)
        }
    });
    let buses = (0..kind.buses())
        .map(|index| loudest(LevelKind::Output, index * BUS_CHANNELS, BUS_CHANNELS));
    Ok(Levels {
        strips: strips.collect::<Result<_>>()?,
        buses: buses.collect::<Result<_>>()?,
    })
}

pub(crate) fn strip_name(remote: &dyn Remote, index: usize, field: &str) -> Result<String> {
    if index >= kind(remote)?.strips() {
        return Err(Error::NoStrip(index));
    }
    Ok(format!("Strip[{index}].{field}"))
}

pub(crate) fn bus_name(remote: &dyn Remote, index: usize, field: &str) -> Result<String> {
    if index >= kind(remote)?.buses() {
        return Err(Error::NoBus(index));
    }
    Ok(format!("Bus[{index}].{field}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Fake;

    #[test]
    fn every_version_has_its_own_strips_and_buses() {
        for (code, strips, buses) in [
            (1, "HHV", "A1 B1"),
            (2, "HHHVV", "A1 A2 A3 B1 B2"),
            (3, "HHHHHVVV", "A1 A2 A3 A4 A5 B1 B2 B3"),
            (6, "HHHHHVVV", "A1 A2 A3 A4 A5 B1 B2 B3"),
        ] {
            let mixer = read(&Fake::running(code)).unwrap();
            let kinds: String = mixer
                .strips
                .iter()
                .map(|strip| if strip.hardware { 'H' } else { 'V' })
                .collect();
            let names: Vec<_> = mixer.buses.iter().map(|bus| bus.name.as_str()).collect();
            assert_eq!((kinds.as_str(), names.join(" ").as_str()), (strips, buses));
        }
    }

    #[test]
    fn reads_what_a_strip_says() {
        let fake = Fake::running(3);
        fake.say("Strip[1].Label", "Rod Mic");
        fake.say("Strip[1].device.name", "RODE NT-USB");
        fake.put("Strip[1].Mute", 1.0);
        fake.put("Strip[1].Gain", -6.5);
        let mixer = read(&fake).unwrap();
        assert_eq!(mixer.version, "3.0.2.8");
        assert_eq!(
            mixer.strips[1],
            Strip {
                index: 1,
                label: "Rod Mic".into(),
                device: Some("RODE NT-USB".into()),
                hardware: true,
                muted: true,
                gain: -6.5
            }
        );
        assert_eq!(mixer.strips[0].device, None);
    }

    #[test]
    fn levels_belong_to_the_right_strip_and_bus() {
        let fake = Fake::running(2);
        for (kind, channel, level) in [
            (LevelKind::AfterMute, 3, 0.2),
            (LevelKind::AfterMute, 6, 0.3),
            (LevelKind::AfterMute, 21, 0.4),
            (LevelKind::Output, 24, 0.5),
        ] {
            fake.play(kind, channel, level);
        }
        let levels = levels(&fake).unwrap();
        assert_eq!(levels.strips, [0.0, 0.2, 0.0, 0.3, 0.4]);
        assert_eq!(levels.buses, [0.0, 0.0, 0.0, 0.5, 0.0]);
    }

    #[test]
    fn strips_and_buses_of_other_versions_are_refused() {
        let fake = Fake::running(1);
        assert_eq!(strip_name(&fake, 2, "Mute").unwrap(), "Strip[2].Mute");
        assert!(matches!(
            strip_name(&fake, 3, "Mute"),
            Err(Error::NoStrip(3))
        ));
        assert_eq!(bus_name(&fake, 1, "Mute").unwrap(), "Bus[1].Mute");
        assert!(matches!(bus_name(&fake, 2, "Mute"), Err(Error::NoBus(2))));
    }
}
