use voicemeeter_remote::{Client, Error, Event, Mixer};

fn show(mixer: &Mixer) {
    println!("{} {}", mixer.kind.name(), mixer.version);
    for strip in mixer.strips.iter().filter(|strip| strip.hardware) {
        println!(
            "  {} {} [{}]: {}",
            strip.index,
            strip.label,
            strip.device.as_deref().unwrap_or("no device"),
            if strip.muted { "muted" } else { "on" }
        );
    }
}

#[tokio::main]
async fn main() -> voicemeeter_remote::Result<()> {
    let client = Client::connect().await?;
    let mut events = client.events();
    match client.mixer().await {
        Ok(mixer) => show(&mixer),
        Err(Error::NotRunning) => println!("Start Voicemeeter"),
        Err(error) => return Err(error),
    }

    println!("Mute or unmute something in Voicemeeter. Ctrl+C stops.");
    while let Some(event) = events.next().await {
        match event {
            Event::Changed(mixer) => show(&mixer),
            Event::Stopped => println!("Voicemeeter closed"),
            _ => {}
        }
    }
    Ok(())
}
