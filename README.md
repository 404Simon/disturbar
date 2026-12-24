# disturbar

Minimal top bar for Wayland compositors, with workspaces from Hyprland.

- hidden by default, visible only while Super is held
- Super+Shift switches battery to remaining time and volume to the current output device
- workspaces (left), current [mukke](https://github.com/404Simon/mukke) song (center), memory/battery/volume/date-time (right)
- no timers and no polling while hidden
- installed via [systemd services](./systemd-service/README.md)

## How it works

- `disturbar --input-backend` runs as root, reads the keyboards through libinput and sends a one-byte datagram to the abstract unix socket `@disturbar` when the view changes.
- `disturbar` draws the bar. It sleeps in `poll` until a datagram, a Wayland event, a Hyprland event or the output of `wpctl` or `mukke status --json` arrives. While visible it refreshes every 300 ms.
