# voicemeeter-remote

Control [Voicemeeter](https://voicemeeter.com), Banana and Potato from async Rust: mute strips and buses, set their gain,
read levels, and hear about every change as it happens.

This is an unofficial library. It isn't affiliated with or endorsed by VB-Audio. It uses the `VoicemeeterRemote` library
that Voicemeeter installs on your computer, and contains no part of it.

## Use it

```toml
[dependencies]
voicemeeter-remote = "0.1"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

Mute every hardware input, then follow what changes:

```rust,no_run
use voicemeeter_remote::{Client, Event};

#[tokio::main]
async fn main() -> voicemeeter_remote::Result<()> {
    let client = Client::connect().await?;
    let mut events = client.events();

    for strip in client.mixer().await?.strips {
        if strip.hardware {
            client.mute_strip(strip.index, true).await?;
        }
    }

    while let Some(event) = events.next().await {
        match event {
            Event::Changed(mixer) => println!("{}: {:?}", mixer.kind.name(), mixer.strips),
            Event::Stopped => println!("Voicemeeter closed"),
            _ => {}
        }
    }
    Ok(())
}
```

## What it does

| To | Use |
|---|---|
| Connect | `Client::connect()` |
| Read the version, strips and buses | `mixer` |
| Mute or set the gain of a strip | `mute_strip`, `set_strip_gain` |
| Mute or set the gain of a bus | `mute_bus`, `set_bus_gain` |
| List every setting of a strip, a bus or the effects, with its range | `parameters` |
| Follow changes | `events` |
| Read how loud each strip and bus is | `levels` |
| Read or set any other parameter | `number`, `text`, `set_number`, `set_text` |
| Set several parameters at once | `run_script` |

The `serde` feature makes `Mixer`, `Strip`, `Bus`, `Kind` and `Levels` serializable.

## Good to know

- **Voicemeeter can come and go.** `connect` works while Voicemeeter is closed, and the same client goes on when it's
  closed, started again, or replaced by another version. Until then, calls give `Error::NotRunning`.
- **Strips are places, not microphones.** Strip 1 can hold another device tomorrow, or in another version. Compare
  `strip.device` before you use a saved index. Voicemeeter may cut long device names short.
- **Hardware strips aren't always microphones.** A virtual cable is one too.
- **Changes take a moment.** Voicemeeter applies them after the call returns, usually within 20 ms. Wait for
  `Event::Changed` rather than reading again right away.
- **`parameters` lists what this version has**: gate, compressor, denoiser, effects, EQ, routing and more. Each comes with
  its name, range and value. Give the name to `set_number` to change it.
- **A setting another version has can read as 0.** Banana answers for the denoiser, which only Potato has. Use `parameters`
  to know what is really there.
- **An EQ has a set of bands for each channel**: 2 on a strip, 8 on a bus. Set every channel to keep them the same.
- **`Event::Changed` has the whole mixer**, and comes when something in `Mixer` is different. `Event::OtherChanged` means
  something else moved: call `parameters` again. If both change at once, only `Changed` comes.
- **`Event::Missed`** means you read too slowly and some events are gone. Call `mixer` again.
- **Gains go from -60 to 12 dB.** Anything else is refused with `Error::InvalidGain` before it's sent.
- **Levels are linear**, the loudest channel of each strip after its mute, and of each bus. 1 is 0 dB.
- **One login per program.** `connect` gives every caller the same connection. Dropping the last client logs out, and
  blocks for a moment while it does.

## Compatibility

| Voicemeeter on Windows | |
|---|---|
| Potato 3.0.2 | Tested |
| Banana 2.0.6 | Tested |
| Voicemeeter (standard) 1.0.8 | Tested |

It compiles on other systems, where `connect` gives `Error::NotInstalled`.

## Development

```sh
cargo test --workspace
cargo test -- --ignored
cargo run -p voicemeeter-remote-dev-ui
```

The first runs the unit tests against a stand-in. The second also reads the Voicemeeter on your computer, without changing
anything. The third opens a test page on <http://127.0.0.1:4885>; it's only in the repository, not in the crate.

## Thanks

To VB-Audio for Voicemeeter and its [documented API](https://github.com/vburel2018/Voicemeeter-SDK).

## License

[MIT](https://github.com/ChxGuillaume/voicemeeter-remote-rs/blob/main/LICENSE)
