use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::time::{interval, sleep, MissedTickBehavior};
use voicemeeter_remote::{Client, Error, Event, Mixer, Section};

const ADDRESS: &str = "127.0.0.1:4885";
const RETRY_EVERY: Duration = Duration::from_secs(2);
const LEVELS_EVERY: Duration = Duration::from_millis(50);

#[derive(Debug, Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
enum Command {
    MuteStrip { index: usize, muted: bool },
    StripGain { index: usize, gain: f32 },
    MuteBus { index: usize, muted: bool },
    BusGain { index: usize, gain: f32 },
    Parameters { section: Section },
    Number { name: String },
    Text { name: String },
    SetNumber { name: String, value: f32 },
    SetText { name: String, value: String },
    Script { script: String },
    Meters { enabled: bool },
    Check,
}

#[derive(Debug, Deserialize)]
struct Ask {
    ask: u64,
    #[serde(flatten)]
    command: Command,
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let app = Router::new()
        .route("/", get(async || Html(include_str!("index.html"))))
        .route("/ws", get(open));
    let listener = tokio::net::TcpListener::bind(ADDRESS).await?;
    println!("Voicemeeter test page: http://{ADDRESS}");
    axum::serve(listener, app).await
}

fn from_this_page(headers: &HeaderMap) -> bool {
    let origin = headers
        .get(header::ORIGIN)
        .and_then(|origin| origin.to_str().ok());
    origin
        .and_then(|origin| origin.strip_prefix("http://"))
        .is_some_and(|host| host == ADDRESS || host == ADDRESS.replace("127.0.0.1", "localhost"))
}

async fn open(headers: HeaderMap, upgrade: WebSocketUpgrade) -> Response {
    if !from_this_page(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    upgrade.on_upgrade(async |mut page| while follow(&mut page).await.is_some() {})
}

async fn send(page: &mut WebSocket, message: Value) -> Option<()> {
    page.send(Message::text(message.to_string())).await.ok()
}

async fn show(page: &mut WebSocket, mixer: Result<Mixer, Error>, event: bool) -> Option<()> {
    let message = match mixer {
        Ok(mixer) => {
            json!({ "type": "state", "name": mixer.kind.name(), "state": mixer, "event": event })
        }
        Err(error) => json!({ "type": "disconnected", "error": error.to_string(), "event": event }),
    };
    send(page, message).await
}

async fn follow(page: &mut WebSocket) -> Option<()> {
    let client = match Client::connect().await {
        Ok(client) => client,
        Err(error) => {
            show(page, Err(error), false).await?;
            sleep(RETRY_EVERY).await;
            return Some(());
        }
    };
    let mut events = client.events();
    let mut state = client.mixer().await.ok();
    show(page, state.clone().ok_or(Error::NotRunning), false).await?;

    let mut meters = false;
    let mut tick = interval(LEVELS_EVERY);
    tick.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            event = events.next() => {
                let event = event?;
                if event == Event::OtherChanged {
                    send(page, json!({ "type": "other" })).await?;
                    continue;
                }
                state = match event {
                    Event::Changed(mixer) => Some(mixer),
                    Event::Stopped => None,
                    _ => client.mixer().await.ok()
                };
                show(page, state.clone().ok_or(Error::NotRunning), true).await?;
            }
            _ = tick.tick(), if meters && state.is_some() => {
                if let Ok(levels) = client.levels().await {
                    send(page, json!({ "type": "levels", "levels": levels })).await?;
                }
            }
            message = page.recv() => {
                let text = match message {
                    Some(Ok(Message::Text(text))) => text,
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return None,
                    Some(Ok(_)) => continue
                };
                let answer = match serde_json::from_str::<Ask>(text.as_str()) {
                    Ok(Ask { ask, command }) => match run(&client, state.as_ref(), &mut meters, command).await {
                        Ok(result) => json!({ "type": "answer", "ask": ask, "result": result }),
                        Err(error) => json!({ "type": "answer", "ask": ask, "error": error.to_string() })
                    },
                    Err(error) => json!({ "type": "answer", "ask": null, "error": error.to_string() })
                };
                send(page, answer).await?;
            }
        }
    }
}

async fn run(
    client: &Client,
    state: Option<&Mixer>,
    meters: &mut bool,
    command: Command,
) -> voicemeeter_remote::Result<Value> {
    match command {
        Command::MuteStrip { index, muted } => client.mute_strip(index, muted).await?,
        Command::StripGain { index, gain } => client.set_strip_gain(index, gain).await?,
        Command::MuteBus { index, muted } => client.mute_bus(index, muted).await?,
        Command::BusGain { index, gain } => client.set_bus_gain(index, gain).await?,
        Command::Parameters { section } => return Ok(json!(client.parameters(section).await?)),
        Command::Number { name } => return client.number(&name).await.map(Value::from),
        Command::Text { name } => return client.text(&name).await.map(Value::from),
        Command::SetNumber { name, value } => client.set_number(&name, value).await?,
        Command::SetText { name, value } => client.set_text(&name, &value).await?,
        Command::Script { script } => client.run_script(&script).await?,
        Command::Meters { enabled } => *meters = enabled,
        Command::Check => return Ok(json!({ "same": state == Some(&client.mixer().await?) })),
    }
    Ok(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_page_itself_may_connect() {
        let from = |origin: &'static str| {
            from_this_page(&HeaderMap::from_iter([(
                header::ORIGIN,
                origin.parse().unwrap(),
            )]))
        };
        assert!(from("http://127.0.0.1:4885") && from("http://localhost:4885"));
        assert!(
            !from("https://example.com")
                && !from("http://127.0.0.1:3000")
                && !from("http://127.0.0.1:4885.example.com")
                && !from("null")
        );
        assert!(!from_this_page(&HeaderMap::new()));
    }

    #[test]
    fn reads_what_the_page_sends() {
        let ask: Ask = serde_json::from_value(
            json!({ "ask": 3, "do": "muteStrip", "index": 1, "muted": true }),
        )
        .unwrap();
        assert_eq!(ask.ask, 3);
        assert!(matches!(
            ask.command,
            Command::MuteStrip {
                index: 1,
                muted: true
            }
        ));
    }
}
