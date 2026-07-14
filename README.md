# yarg-glowworm

Bridges [YARG](https://yarg.in/) Stage Kit lighting data from sACN/DMX to a
[Glow Worm Luciferin](https://github.com/sblantipodi/glow_worm_luciferin) LED
device.

## Usage

```sh
yarg-glowworm \
  --glowworm 192.168.0.50 \
  --leds 120 \
  --output-bind 192.168.0.1
```

Set `--output-bind` to the local IP address of the network interface receiving
DMX data from YARG, such as `127.0.0.1` or `192.168.0.1`.

Set `--fps` to a frame rate your Glow Worm device can sustain reliably.

Tune `--delay-ms` to synchronize the lighting effects with the game.

Run `yarg-glowworm --help` for all options.

## Device support

Currently, only Glow Worm Luciferin devices with RGB LED strings are supported,
as that's the hardware I happen to have. Pull requests adding RGBW support or
other LED string protocols are very welcome if they can support the same
effects.

## Run with Cargo

```sh
cargo run [--release] -- [OPTIONS]
```
