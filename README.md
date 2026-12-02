# pd200x-driver

Terminal control panel for the Maono PD200X / PD200XS USB microphone (`352f:0104`) on Linux,
covering what MAONO Link sets on Windows: gain, mute, headphone monitoring, noise cancellation,
compressor, limiter, EQ presets and the 7-band EQ, and the ring light. It also shows the live level,
and on wide terminals a drawing of the microphone with its ring light in the current colour.

It talks to the microphone through `/dev/hidraw*`; no kernel module or libusb is needed.

## Setup

Allow your user to open the microphone's hidraw node, then replug it:

```sh
sudo cp 70-pd200x.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

## Run

```sh
cargo run --release
```

| Key | Action |
| --- | --- |
| `Tab` / `Shift+Tab`, `1`–`3` | switch page (Mic, EQ, Light) |
| `↑` `↓` / `k` `j` | select row |
| `←` `→` / `h` `l` | adjust value; on EQ bands, select column |
| `Shift+←` `Shift+→`, `PgUp` `PgDn` | big step |
| `+` `-` | adjust value |
| `Space` / `Enter` | toggle |
| `m` | mute / unmute |
| `r` | read all settings from the microphone again |
| `q` / `Esc` | quit |

The microphone stores its settings itself, so the program does not need to keep running.
`…` means the microphone has not reported a value yet. "Light off while muted" cannot be read
back and only shows after you set it.

## Protocol

Register map, packet layout and EQ presets come from the MAONO Link USB captures published by
[advnpzn/pd200x](https://github.com/advnpzn/pd200x) (MIT).
