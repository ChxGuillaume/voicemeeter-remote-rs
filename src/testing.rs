use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::error::{Error, Result};
use crate::mixer::Kind;
use crate::remote::{LevelKind, Remote};

#[derive(Default)]
struct State {
    kind: Option<i32>,
    login: i32,
    logged_in: bool,
    dirty: bool,
    writes: usize,
    numbers: HashMap<String, f32>,
    texts: HashMap<String, String>,
    levels: HashMap<(i32, usize), f32>,
}

#[derive(Clone, Default)]
pub(crate) struct Fake(Arc<Mutex<State>>);

impl Fake {
    pub fn stopped() -> Self {
        Self::default()
    }

    pub fn running(kind: i32) -> Self {
        let fake = Self::stopped();
        fake.start(kind);
        fake
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    pub fn start(&self, code: i32) {
        let kind = Kind::from_code(code).unwrap();
        let mut state = self.state();
        state.kind = Some(code);
        state.dirty = true;
        state.numbers.clear();
        state.texts.clear();
        for (side, count) in [("Strip", kind.strips()), ("Bus", kind.buses())] {
            for index in 0..count {
                for field in ["Mute", "Gain"] {
                    state
                        .numbers
                        .insert(format!("{side}[{index}].{field}"), 0.0);
                }
                for field in ["Label", "device.name"] {
                    state
                        .texts
                        .insert(format!("{side}[{index}].{field}"), String::new());
                }
            }
        }
    }

    pub fn stop(&self) {
        self.state().kind = None;
    }

    pub fn refuse(&self, code: i32) {
        self.state().login = code;
    }

    pub fn put(&self, name: &str, value: f32) {
        self.state().numbers.insert(name.into(), value);
    }

    pub fn say(&self, name: &str, value: &str) {
        self.state().texts.insert(name.into(), value.into());
    }

    pub fn play(&self, kind: LevelKind, channel: usize, level: f32) {
        self.state().levels.insert((kind as i32, channel), level);
    }

    pub fn writes(&self) -> usize {
        self.state().writes
    }

    pub fn logged_in(&self) -> bool {
        self.state().logged_in
    }

    fn running_state(&self) -> Result<MutexGuard<'_, State>> {
        let state = self.state();
        if state.kind.is_none() {
            return Err(Error::NotRunning);
        }
        Ok(state)
    }
}

fn unknown(name: &str) -> Error {
    Error::UnknownParameter(name.to_owned())
}

impl Remote for Fake {
    fn login(&self) -> i32 {
        let mut state = self.state();
        state.logged_in = state.login >= 0;
        state.login
    }

    fn logout(&self) {
        self.state().logged_in = false;
    }

    fn dirty(&self) -> i32 {
        match self.running_state() {
            Ok(mut state) => std::mem::take(&mut state.dirty).into(),
            Err(_) => -2,
        }
    }

    fn kind(&self) -> Result<i32> {
        self.state().kind.ok_or(Error::NotRunning)
    }

    fn version(&self) -> Result<u32> {
        self.running_state().map(|_| 0x0300_0208)
    }

    fn number(&self, name: &str) -> Result<f32> {
        let state = self.running_state()?;
        state
            .numbers
            .get(name)
            .copied()
            .ok_or_else(|| unknown(name))
    }

    fn text(&self, name: &str) -> Result<String> {
        let state = self.running_state()?;
        state.texts.get(name).cloned().ok_or_else(|| unknown(name))
    }

    fn set_number(&self, name: &str, value: f32) -> Result<()> {
        let mut state = self.running_state()?;
        *state.numbers.get_mut(name).ok_or_else(|| unknown(name))? = value;
        state.dirty = true;
        state.writes += 1;
        Ok(())
    }

    fn set_text(&self, name: &str, value: &str) -> Result<()> {
        let mut state = self.running_state()?;
        *state.texts.get_mut(name).ok_or_else(|| unknown(name))? = value.to_owned();
        state.dirty = true;
        state.writes += 1;
        Ok(())
    }

    fn script(&self, _: &str) -> Result<()> {
        self.running_state().map(|_| ())
    }

    fn level(&self, kind: LevelKind, channel: usize) -> Result<f32> {
        let state = self.running_state()?;
        Ok(state
            .levels
            .get(&(kind as i32, channel))
            .copied()
            .unwrap_or_default())
    }
}
