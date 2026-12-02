# pd200x-driver

A terminal app for the **Maono PD200X / PD200XS** USB microphone on Linux, written in Rust.
It sets everything MAONO Link sets on Windows, right from your terminal.

![pd200x-driver: mic settings next to a drawing of the PD200X with its ring light](assets/mic.png)

| EQ profiles and bands | Ring light |
| --- | --- |
| ![EQ page](assets/eq.png) | ![Light page](assets/light.png) |

## Features

- **Mic:** gain, mute, headphone monitoring and volume, noise cancellation (40 levels), compressor, limiter
- **EQ:** the 8 MAONO profiles (Flat, Low cut, Mid boost, Bright, Natural, Classic, Deep, …) and the 7-band EQ
- **Light:** ring light on/off, brightness, 9 colours, light off while muted
- **Live level:** meter with peak hold and a scrolling voice wave
- **Mic drawing:** on wide terminals, the mic with its ring light in your current colour

It reads the settings from the microphone when it connects and reconnects when you replug it.
The microphone stores everything itself, so the app does not need to keep running.

## Setup

Let your user access the microphone, then replug it:

```sh
sudo cp 70-pd200x.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

## Install

```sh
cargo install --path .
cp pd200x.desktop ~/.local/share/applications/   # optional: show it in your app launcher
```

Then run `pd200x` from any terminal, or open **PD200X** from your app launcher.
Settings live on the microphone itself, so nothing has to keep running in the background.

| Key | Action |
| --- | --- |
| `Tab`, `1` `2` `3` | switch page (Mic, EQ, Light) |
| `↑` `↓` | select row |
| `←` `→` | change value (`Shift` for big steps); on EQ bands, pick a column |
| `+` `-`, `PgUp` `PgDn` | change value, small or big step |
| `Space` | toggle |
| `m` | mute / unmute |
| `r` | read settings again |
| `q` | quit |

## Credits

The USB protocol and the EQ profiles come from [advnpzn/pd200x](https://github.com/advnpzn/pd200x) (MIT).
