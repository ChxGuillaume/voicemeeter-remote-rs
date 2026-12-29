use crate::error::{Error, Result};
use crate::mixer::{bus_name, kind, strip_name, Kind};
use crate::remote::Remote;

pub const EQ_BANDS: usize = 6;

const EVERY: &[Kind] = &[Kind::Standard, Kind::Banana, Kind::Potato];
const ADVANCED: &[Kind] = &[Kind::Banana, Kind::Potato];
const POTATO: &[Kind] = &[Kind::Potato];
const STANDARD: &[Kind] = &[Kind::Standard];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "type", rename_all = "camelCase")
)]
#[non_exhaustive]
pub enum Section {
    Strip { index: usize },
    StripEq { index: usize, channel: usize },
    Bus { index: usize },
    BusEq { index: usize, channel: usize },
    Effects,
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize),
    serde(tag = "type", rename_all = "camelCase")
)]
#[non_exhaustive]
pub enum Control {
    Switch,
    Slider { min: f32, max: f32, step: f32 },
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[non_exhaustive]
pub struct Parameter {
    pub name: String,
    pub group: &'static str,
    pub label: String,
    pub control: Control,
    pub value: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum On {
    Any,
    Hardware,
    Virtual,
}

type Row = (
    &'static str,
    &'static str,
    &'static str,
    Control,
    On,
    &'static [Kind],
);

const fn slider(min: f32, max: f32, step: f32) -> Control {
    Control::Slider { min, max, step }
}

const KNOB: Control = slider(0.0, 10.0, 0.1);
const SWITCH: Control = Control::Switch;

#[rustfmt::skip]
const STRIP: &[Row] = &[
    ("Mono", "Strip", "Mono", SWITCH, On::Hardware, EVERY),
    ("MC", "Strip", "Mute center", SWITCH, On::Virtual, EVERY),
    ("Solo", "Strip", "Solo", SWITCH, On::Any, EVERY),
    ("Limit", "Strip", "Limiter (dB)", slider(-40.0, 12.0, 1.0), On::Any, ADVANCED),
    ("Karaoke", "Strip", "Karaoke", slider(0.0, 4.0, 1.0), On::Virtual, ADVANCED),
    ("Audibility", "Dynamics", "Audibility", KNOB, On::Hardware, STANDARD),
    ("Gate", "Dynamics", "Gate", KNOB, On::Hardware, ADVANCED),
    ("Comp", "Dynamics", "Compressor", KNOB, On::Hardware, ADVANCED),
    ("Denoiser", "Dynamics", "Denoiser", KNOB, On::Hardware, POTATO),
    ("Reverb", "Effects", "Reverb", KNOB, On::Any, POTATO),
    ("Delay", "Effects", "Delay", KNOB, On::Any, POTATO),
    ("Fx1", "Effects", "Fx1", KNOB, On::Any, POTATO),
    ("Fx2", "Effects", "Fx2", KNOB, On::Any, POTATO),
    ("PostReverb", "Effects", "Reverb after the fader", SWITCH, On::Any, POTATO),
    ("PostDelay", "Effects", "Delay after the fader", SWITCH, On::Any, POTATO),
    ("PostFx1", "Effects", "Fx1 after the fader", SWITCH, On::Any, POTATO),
    ("PostFx2", "Effects", "Fx2 after the fader", SWITCH, On::Any, POTATO),
    ("EQGain1", "Simple EQ", "Bass (dB)", slider(-12.0, 12.0, 0.1), On::Virtual, EVERY),
    ("EQGain2", "Simple EQ", "Mid (dB)", slider(-12.0, 12.0, 0.1), On::Virtual, EVERY),
    ("EQGain3", "Simple EQ", "Treble (dB)", slider(-12.0, 12.0, 0.1), On::Virtual, EVERY),
    ("Pan_x", "Position", "Pan left / right", slider(-0.5, 0.5, 0.01), On::Any, EVERY),
    ("Pan_y", "Position", "Pan front / back", slider(0.0, 1.0, 0.01), On::Hardware, EVERY),
    ("Pan_y", "Position", "Pan front / back", slider(-0.5, 0.5, 0.01), On::Virtual, EVERY),
    ("Color_x", "Position", "Color left / right", slider(-0.5, 0.5, 0.01), On::Hardware, EVERY),
    ("Color_y", "Position", "Color up / down", slider(0.0, 1.0, 0.01), On::Hardware, EVERY),
    ("fx_x", "Position", "Modulation left / right", slider(-0.5, 0.5, 0.01), On::Hardware, ADVANCED),
    ("fx_y", "Position", "Modulation up / down", slider(0.0, 1.0, 0.01), On::Hardware, ADVANCED),
    ("Gate.Threshold", "Gate details", "Threshold (dB)", slider(-60.0, -10.0, 0.1), On::Hardware, POTATO),
    ("Gate.Damping", "Gate details", "Damping (dB)", slider(-60.0, -10.0, 0.1), On::Hardware, POTATO),
    ("Gate.BPSidechain", "Gate details", "Sidechain (Hz)", slider(100.0, 4000.0, 1.0), On::Hardware, POTATO),
    ("Gate.Attack", "Gate details", "Attack (ms)", slider(0.0, 1000.0, 1.0), On::Hardware, POTATO),
    ("Gate.Hold", "Gate details", "Hold (ms)", slider(0.0, 5000.0, 1.0), On::Hardware, POTATO),
    ("Gate.Release", "Gate details", "Release (ms)", slider(0.0, 5000.0, 1.0), On::Hardware, POTATO),
    ("Comp.GainIn", "Compressor details", "Gain in (dB)", slider(-24.0, 24.0, 0.1), On::Hardware, POTATO),
    ("Comp.Ratio", "Compressor details", "Ratio", slider(1.0, 8.0, 0.1), On::Hardware, POTATO),
    ("Comp.Threshold", "Compressor details", "Threshold (dB)", slider(-40.0, -3.0, 0.1), On::Hardware, POTATO),
    ("Comp.Attack", "Compressor details", "Attack (ms)", slider(0.0, 200.0, 1.0), On::Hardware, POTATO),
    ("Comp.Release", "Compressor details", "Release (ms)", slider(0.0, 5000.0, 1.0), On::Hardware, POTATO),
    ("Comp.Knee", "Compressor details", "Knee", slider(0.0, 1.0, 0.01), On::Hardware, POTATO),
    ("Comp.GainOut", "Compressor details", "Gain out (dB)", slider(-24.0, 24.0, 0.1), On::Hardware, POTATO),
    ("Comp.MakeUp", "Compressor details", "Make up", SWITCH, On::Hardware, POTATO),
];

#[rustfmt::skip]
const STRIP_EQ: &[Row] = &[
    ("EQ.on", "EQ", "EQ", SWITCH, On::Hardware, POTATO),
    ("EQ.AB", "EQ", "Memory B", SWITCH, On::Hardware, POTATO),
];

#[rustfmt::skip]
const BUS: &[Row] = &[
    ("Mono", "Bus", "Mono", slider(0.0, 2.0, 1.0), On::Any, EVERY),
    ("Sel", "Bus", "Selected", SWITCH, On::Any, POTATO),
    ("Monitor", "Bus", "Monitor", SWITCH, On::Any, POTATO),
    ("ReturnReverb", "Effects", "Reverb return", KNOB, On::Any, POTATO),
    ("ReturnDelay", "Effects", "Delay return", KNOB, On::Any, POTATO),
    ("ReturnFx1", "Effects", "Fx1 return", KNOB, On::Any, POTATO),
    ("ReturnFx2", "Effects", "Fx2 return", KNOB, On::Any, POTATO),
];

#[rustfmt::skip]
const BUS_EQ: &[Row] = &[
    ("EQ.on", "EQ", "EQ", SWITCH, On::Any, ADVANCED),
    ("EQ.AB", "EQ", "Memory B", SWITCH, On::Any, ADVANCED),
];

#[rustfmt::skip]
const EFFECTS: &[Row] = &[
    ("Fx.Reverb.On", "Effects", "Reverb", SWITCH, On::Any, POTATO),
    ("Fx.Reverb.AB", "Effects", "Reverb memory B", SWITCH, On::Any, POTATO),
    ("Fx.Delay.On", "Effects", "Delay", SWITCH, On::Any, POTATO),
    ("Fx.Delay.AB", "Effects", "Delay memory B", SWITCH, On::Any, POTATO),
];

const BAND: [(&str, &str, Control); 5] = [
    ("on", "On", SWITCH),
    ("type", "Type", slider(0.0, 6.0, 1.0)),
    ("f", "Frequency (Hz)", slider(20.0, 20_000.0, 1.0)),
    ("gain", "Gain (dB)", slider(-36.0, 18.0, 0.1)),
    ("q", "Q", slider(0.3, 100.0, 0.1)),
];
const BANDS: [&str; EQ_BANDS] = ["Band 1", "Band 2", "Band 3", "Band 4", "Band 5", "Band 6"];

struct Reader<'a> {
    remote: &'a dyn Remote,
    kind: Kind,
    found: Vec<Parameter>,
}

impl Reader<'_> {
    fn add(
        &mut self,
        name: String,
        group: &'static str,
        label: String,
        control: Control,
    ) -> Result<()> {
        match self.remote.number(&name) {
            Ok(value) => {
                self.found.push(Parameter {
                    name,
                    group,
                    label,
                    control,
                    value,
                });
                Ok(())
            }
            Err(Error::UnknownParameter(_)) => Ok(()),
            Err(error) => Err(error),
        }
    }

    fn rows(&mut self, prefix: &str, rows: &[Row], side: On) -> Result<()> {
        for &(field, group, label, control, on, kinds) in rows {
            if (on == On::Any || on == side) && kinds.contains(&self.kind) {
                self.add(format!("{prefix}{field}"), group, label.into(), control)?;
            }
        }
        Ok(())
    }

    fn routing(&mut self, prefix: &str) -> Result<()> {
        for name in self.kind.bus_names() {
            self.add(format!("{prefix}{name}"), "Goes to", name, SWITCH)?;
        }
        Ok(())
    }

    fn bands(&mut self, prefix: &str, channel: usize) -> Result<()> {
        for (band, group) in BANDS.into_iter().enumerate() {
            for (field, label, control) in BAND {
                let name = format!("{prefix}EQ.channel[{channel}].cell[{band}].{field}");
                self.add(name, group, label.into(), control)?;
            }
        }
        Ok(())
    }
}

pub(crate) fn read(remote: &dyn Remote, section: Section) -> Result<Vec<Parameter>> {
    let kind = kind(remote)?;
    let mut reader = Reader {
        remote,
        kind,
        found: Vec::new(),
    };
    let side = |index| {
        if index < kind.hardware_strips() {
            On::Hardware
        } else {
            On::Virtual
        }
    };
    match section {
        Section::Strip { index } => {
            let prefix = strip_name(remote, index, "")?;
            reader.rows(&prefix, STRIP, side(index))?;
            reader.routing(&prefix)?;
        }
        Section::StripEq { index, channel } => {
            let prefix = strip_name(remote, index, "")?;
            reader.rows(&prefix, STRIP_EQ, side(index))?;
            if !reader.found.is_empty() {
                reader.bands(&prefix, channel)?;
            }
        }
        Section::Bus { index } => reader.rows(&bus_name(remote, index, "")?, BUS, On::Any)?,
        Section::BusEq { index, channel } => {
            let prefix = bus_name(remote, index, "")?;
            reader.rows(&prefix, BUS_EQ, On::Any)?;
            if !reader.found.is_empty() {
                reader.bands(&prefix, channel)?;
            }
        }
        Section::Effects => reader.rows("", EFFECTS, On::Any)?,
    }
    Ok(reader.found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Fake;

    fn names(fake: &Fake, section: Section) -> Vec<String> {
        read(fake, section)
            .unwrap()
            .into_iter()
            .map(|parameter| parameter.name)
            .collect()
    }

    #[test]
    fn lists_only_what_this_strip_and_version_have() {
        let fake = Fake::running(2);
        for name in ["Gate", "Denoiser", "EQGain1", "B2", "B3"] {
            fake.put(&format!("Strip[0].{name}"), 1.0);
            fake.put(&format!("Strip[3].{name}"), 1.0);
        }
        assert_eq!(
            names(&fake, Section::Strip { index: 0 }),
            ["Strip[0].Gate", "Strip[0].B2"]
        );
        assert_eq!(
            names(&fake, Section::Strip { index: 3 }),
            ["Strip[3].EQGain1", "Strip[3].B2"]
        );
        assert!(matches!(
            read(&fake, Section::Strip { index: 5 }),
            Err(Error::NoStrip(5))
        ));
    }

    #[test]
    fn an_eq_has_its_bands_for_one_channel() {
        let fake = Fake::running(3);
        fake.put("Bus[1].EQ.on", 1.0);
        fake.put("Bus[1].EQ.channel[4].cell[5].gain", -3.0);
        fake.put("Bus[1].EQ.channel[0].cell[5].gain", 9.0);
        let found = read(
            &fake,
            Section::BusEq {
                index: 1,
                channel: 4,
            },
        )
        .unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!((found[1].group, found[1].value), ("Band 6", -3.0));
    }

    #[test]
    fn a_closed_voicemeeter_is_an_error_not_an_empty_list() {
        assert!(matches!(
            read(&Fake::stopped(), Section::Effects),
            Err(Error::NotRunning)
        ));
    }
}
