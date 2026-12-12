# swaybridge - Sway outputs on remote screens

Extend a Sway session onto monitors attached to another machine. Each remote
monitor gets a virtual output on the local Sway; swaybridge captures it and
shows it fullscreen on the remote screen.

> **Status**: Alpha. Built for one person's setup, exists to serve the
> [mbj/mrs](https://github.com/mbj/mrs) monorepo. Expect breaking changes to the
> CLI, the config and the wire format without notice.

## Goals

- **Sharp text.** Full colour resolution: frames travel as H.264 4:4:4 RGB,
  without colour subsampling or conversion.
- **Low latency.** No buffering beyond one frame per stage; a slow consumer
  skips frames instead of queueing them.
- **Idle is free.** Only changed frames are captured, encoded and sent.
- **No transport of its own.** The stream runs over SSH, which provides
  authentication and encryption.
- **Small footprint on the remote end.** A plain Wayland client, no player.

## Terminology

- **Source**: the machine running Sway whose outputs are extended.
- **Sink**: the remote machine with the physical monitors.

## Requirements

- Source: Sway with `wlr-screencopy`, SSH access to the sink, FFmpeg with libx264.
- Sink: a Wayland compositor with `xdg-shell`, FFmpeg's H.264 decoder.

## Configuration

`$XDG_CONFIG_HOME/swaybridge.toml` on the source:

```toml
[[sink]]
name = "workstation"
host = "workstation.lan"

[[connection]]
sink.name = "workstation"
sink.output = "DP-1"
relative.right-of = "source:eDP-1"
```

## Usage

```sh
swaybridge source seed workstation           # copy the binary to the sink
swaybridge source setup-displays             # create the virtual outputs
swaybridge source run-inline workstation DP-1
```

`run-inline` streams one display until interrupted.
