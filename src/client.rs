use std::fmt;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::oneshot;

use crate::error::{Error, Result};
use crate::library::VoicemeeterLibrary;
use crate::mixer::{self, bus_name, strip_name, Levels, Mixer, GAIN_RANGE};
use crate::parameter::{self, Parameter, Section};
use crate::remote::Remote;

const POLL_EVERY: Duration = Duration::from_millis(20);
const FIRST_READ: Duration = Duration::from_secs(1);
const MISSED_AFTER: usize = 256;

static SHARED: tokio::sync::Mutex<Weak<Inner>> = tokio::sync::Mutex::const_new(Weak::new());
static LOGGED_IN: Mutex<()> = Mutex::new(());

type Job = Box<dyn FnOnce(&dyn Remote) + Send>;

#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Event {
    Changed(Mixer),
    OtherChanged,
    Stopped,
    Missed(u64),
}

#[derive(Debug)]
pub struct Events(broadcast::Receiver<Event>);

impl Events {
    pub async fn next(&mut self) -> Option<Event> {
        match self.0.recv().await {
            Ok(event) => Some(event),
            Err(RecvError::Lagged(count)) => Some(Event::Missed(count)),
            Err(RecvError::Closed) => None,
        }
    }
}

struct Inner {
    jobs: Option<mpsc::Sender<Job>>,
    events: broadcast::WeakSender<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Inner {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Clone)]
pub struct Client(Arc<Inner>);

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client").finish_non_exhaustive()
    }
}

impl Client {
    pub async fn connect() -> Result<Self> {
        let mut shared = SHARED.lock().await;
        if let Some(inner) = shared.upgrade() {
            if inner
                .thread
                .as_ref()
                .is_some_and(|thread| !thread.is_finished())
            {
                return Ok(Self(inner));
            }
        }
        let client = Self::open(|| {
            VoicemeeterLibrary::installed().map(|library| Box::new(library) as Box<dyn Remote>)
        })
        .await?;
        *shared = Arc::downgrade(&client.0);
        Ok(client)
    }

    pub(crate) async fn open(
        load: impl FnOnce() -> Result<Box<dyn Remote>> + Send + 'static,
    ) -> Result<Self> {
        let (jobs, inbox) = mpsc::channel();
        let (events, _) = broadcast::channel(MISSED_AFTER);
        let (ready, opened) = oneshot::channel();
        let weak = events.downgrade();
        let thread = thread::Builder::new()
            .name("voicemeeter-remote".into())
            .spawn(move || work(load, ready, &inbox, &events))
            .map_err(|_| Error::Closed)?;
        opened.await.map_err(|_| Error::Closed)??;
        Ok(Self(Arc::new(Inner {
            jobs: Some(jobs),
            events: weak,
            thread: Some(thread),
        })))
    }

    pub fn events(&self) -> Events {
        Events(match self.0.events.upgrade() {
            Some(events) => events.subscribe(),
            None => broadcast::channel(1).1,
        })
    }

    async fn call<T: Send + 'static>(
        &self,
        job: impl FnOnce(&dyn Remote) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let (answer, answered) = oneshot::channel();
        let job: Job = Box::new(move |remote| {
            let _ = answer.send(job(remote));
        });
        let jobs = self.0.jobs.as_ref().ok_or(Error::Closed)?;
        jobs.send(job).map_err(|_| Error::Closed)?;
        answered.await.map_err(|_| Error::Closed)?
    }

    pub async fn mixer(&self) -> Result<Mixer> {
        self.call(mixer::read).await
    }

    pub async fn levels(&self) -> Result<Levels> {
        self.call(mixer::levels).await
    }

    pub async fn mute_strip(&self, index: usize, muted: bool) -> Result<()> {
        self.call(move |remote| {
            remote.set_number(&strip_name(remote, index, "Mute")?, muted.into())
        })
        .await
    }

    pub async fn set_strip_gain(&self, index: usize, gain: f32) -> Result<()> {
        check_gain(gain)?;
        self.call(move |remote| remote.set_number(&strip_name(remote, index, "Gain")?, gain))
            .await
    }

    pub async fn mute_bus(&self, index: usize, muted: bool) -> Result<()> {
        self.call(move |remote| remote.set_number(&bus_name(remote, index, "Mute")?, muted.into()))
            .await
    }

    pub async fn set_bus_gain(&self, index: usize, gain: f32) -> Result<()> {
        check_gain(gain)?;
        self.call(move |remote| remote.set_number(&bus_name(remote, index, "Gain")?, gain))
            .await
    }

    pub async fn parameters(&self, section: Section) -> Result<Vec<Parameter>> {
        self.call(move |remote| parameter::read(remote, section))
            .await
    }

    pub async fn number(&self, parameter: &str) -> Result<f32> {
        let parameter = parameter.to_owned();
        self.call(move |remote| remote.number(&parameter)).await
    }

    pub async fn text(&self, parameter: &str) -> Result<String> {
        let parameter = parameter.to_owned();
        self.call(move |remote| remote.text(&parameter)).await
    }

    pub async fn set_number(&self, parameter: &str, value: f32) -> Result<()> {
        let parameter = parameter.to_owned();
        self.call(move |remote| remote.set_number(&parameter, value))
            .await
    }

    pub async fn set_text(&self, parameter: &str, value: &str) -> Result<()> {
        let (parameter, value) = (parameter.to_owned(), value.to_owned());
        self.call(move |remote| remote.set_text(&parameter, &value))
            .await
    }

    pub async fn run_script(&self, script: &str) -> Result<()> {
        let script = script.to_owned();
        self.call(move |remote| remote.script(&script)).await
    }
}

fn check_gain(gain: f32) -> Result<()> {
    if GAIN_RANGE.contains(&gain) {
        Ok(())
    } else {
        Err(Error::InvalidGain(gain))
    }
}

struct Session(Box<dyn Remote>);

impl Drop for Session {
    fn drop(&mut self) {
        self.0.logout();
    }
}

fn work(
    load: impl FnOnce() -> Result<Box<dyn Remote>>,
    ready: oneshot::Sender<Result<()>>,
    inbox: &mpsc::Receiver<Job>,
    events: &broadcast::Sender<Event>,
) {
    let remote = match load() {
        Ok(remote) => remote,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let _logged_in = LOGGED_IN.lock().unwrap_or_else(PoisonError::into_inner);
    let code = remote.login();
    if code < 0 {
        let _ = ready.send(Err(Error::Login(code)));
        return;
    }
    let session = Session(remote);
    let remote = session.0.as_ref();
    let started = Instant::now();
    while remote.dirty() == 0 && started.elapsed() < FIRST_READ {
        thread::sleep(POLL_EVERY);
    }
    let mut last = mixer::read(remote).ok();
    if ready.send(Ok(())).is_err() {
        return;
    }
    loop {
        match inbox.recv_timeout(POLL_EVERY) {
            Ok(job) => job(remote),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if let Some(event) = look(remote, &mut last) {
            let _ = events.send(event);
        }
    }
}

fn look(remote: &dyn Remote, last: &mut Option<Mixer>) -> Option<Event> {
    let dirty = remote.dirty();
    if dirty == 0 && last.is_some() {
        return None;
    }
    let now = if dirty < 0 {
        Err(Error::NotRunning)
    } else {
        mixer::read(remote)
    };
    match now {
        Ok(mixer) if last.as_ref() == Some(&mixer) => Some(Event::OtherChanged),
        Ok(mixer) => {
            *last = Some(mixer.clone());
            Some(Event::Changed(mixer))
        }
        Err(_) => last.take().map(|_| Event::Stopped),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mixer::Kind;
    use crate::testing::Fake;

    async fn open(fake: &Fake) -> Client {
        let fake = fake.clone();
        Client::open(move || Ok(Box::new(fake))).await.unwrap()
    }

    async fn next(events: &mut Events) -> Event {
        tokio::time::timeout(Duration::from_secs(2), events.next())
            .await
            .expect("an event")
            .expect("still open")
    }

    #[tokio::test]
    async fn a_mute_comes_back_as_an_event() {
        let fake = Fake::running(3);
        let client = open(&fake).await;
        let mut events = client.events();
        client.mute_strip(4, true).await.unwrap();
        let Event::Changed(mixer) = next(&mut events).await else {
            panic!("not a change")
        };
        assert!(mixer.strips[4].muted && !mixer.strips[3].muted);
        assert_eq!(client.mixer().await.unwrap(), mixer);
        client.set_bus_gain(7, -12.0).await.unwrap();
        assert!(
            matches!(next(&mut events).await, Event::Changed(mixer) if mixer.buses[7].gain == -12.0)
        );
    }

    #[tokio::test]
    async fn a_change_outside_the_mixer_is_an_event_too() {
        let fake = Fake::running(3);
        fake.put("Strip[0].Gate", 0.0);
        let client = open(&fake).await;
        let mut events = client.events();
        client.set_number("Strip[0].Gate", 4.0).await.unwrap();
        assert_eq!(next(&mut events).await, Event::OtherChanged);
        let found = client
            .parameters(Section::Strip { index: 0 })
            .await
            .unwrap();
        assert_eq!((found.len(), found[0].value), (1, 4.0));
    }

    #[tokio::test]
    async fn one_client_follows_voicemeeter_from_one_version_to_another() {
        let fake = Fake::running(3);
        let client = open(&fake).await;
        let mut events = client.events();
        fake.stop();
        assert_eq!(next(&mut events).await, Event::Stopped);
        assert!(matches!(client.mixer().await, Err(Error::NotRunning)));
        assert!(matches!(
            client.mute_strip(0, true).await,
            Err(Error::NotRunning)
        ));
        fake.start(2);
        assert!(
            matches!(next(&mut events).await, Event::Changed(mixer) if mixer.kind == Kind::Banana && mixer.strips.len() == 5)
        );
    }

    #[tokio::test]
    async fn connects_before_voicemeeter_is_started() {
        let fake = Fake::stopped();
        let client = open(&fake).await;
        let mut events = client.events();
        assert!(matches!(client.mixer().await, Err(Error::NotRunning)));
        fake.start(1);
        assert!(
            matches!(next(&mut events).await, Event::Changed(mixer) if mixer.kind == Kind::Standard)
        );
    }

    #[tokio::test]
    async fn wrong_values_never_reach_voicemeeter() {
        let fake = Fake::running(1);
        let client = open(&fake).await;
        for gain in [12.5, -61.0, f32::NAN, f32::INFINITY] {
            assert!(matches!(
                client.set_strip_gain(0, gain).await,
                Err(Error::InvalidGain(_))
            ));
        }
        assert!(matches!(
            client.mute_strip(3, true).await,
            Err(Error::NoStrip(3))
        ));
        assert!(matches!(
            client.number("Strip[0].Nope").await,
            Err(Error::UnknownParameter(name)) if name == "Strip[0].Nope"
        ));
        assert_eq!(fake.writes(), 0);
    }

    #[tokio::test]
    async fn the_last_client_logs_out_and_ends_the_events() {
        let fake = Fake::running(1);
        let client = open(&fake).await;
        let mut events = client.events();
        let other = client.clone();
        drop(client);
        assert!(fake.logged_in() && other.mixer().await.is_ok());
        drop(other);
        assert!(!fake.logged_in());
        assert_eq!(events.next().await, None);
    }

    #[tokio::test]
    async fn a_refused_login_is_an_error() {
        let fake = Fake::running(1);
        fake.refuse(-1);
        let answer = Client::open(move || Ok(Box::new(fake))).await;
        assert!(matches!(answer, Err(Error::Login(-1))));
    }

    #[tokio::test]
    #[ignore = "needs Voicemeeter running"]
    async fn reads_the_real_voicemeeter() {
        let client = Client::connect().await.unwrap();
        let mixer = client.mixer().await.unwrap();
        println!("{mixer:#?}\n{:?}", client.levels().await.unwrap());
        assert_eq!(mixer.strips.len(), mixer.kind.strips());
        let same = Client::connect().await.unwrap();
        assert!(Arc::ptr_eq(&client.0, &same.0));
        drop((client, same));
        let again = Client::connect().await.unwrap();
        assert_eq!(again.mixer().await.unwrap().kind, mixer.kind);
    }
}
