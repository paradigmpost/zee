# 0200 — Extra tray applets

Status: **later**. None of these are in use on the current machine, so they come after `0100-system-tray.md`.
Written: 2026-12-14
Follows: [`0100-system-tray.md`](0100-system-tray.md)

All of these are on the green list (0000 §4): they're D-Bus based and compositor-agnostic, so they plug into the same tray-item interface, popovers and `SystemServices` layer as 0100 (0000 §3.5, §3.6) with no backend work.

| Item | Replaces (Plasma) | Service | Notes |
|---|---|---|---|
| Network | plasma-nm | NetworkManager (`org.freedesktop.NetworkManager`) | Wi-Fi list/connect, wired, VPN toggles, airplane mode. Secrets for new Wi-Fi networks need a NetworkManager **secret agent**, which Plasma's kded provides. We'd have to implement one or keep that part of Plasma. |
| Bluetooth | BlueDevil | BlueZ (`org.bluez`) | Power toggle, paired devices, connect/disconnect, device battery. Pairing needs a BlueZ **agent** for PIN/passkey prompts. |
| Battery | Battery & brightness applet (battery part) | UPower (`org.freedesktop.UPower`) | Percentage, time remaining, charging state, low-battery notification, peripheral batteries. Extends the 0100 §2.8 power popover; doesn't replace it. |
| Media | Media player applet | MPRIS (`org.mpris.MediaPlayer2.*`) | Now playing, play/pause/next/prev, seek, art, multiple players. Can also feed the volume OSD and lock screen. |

Not requested, and also not planned: keyboard layout switcher, printers, Plasma Vaults. Add them here if they're ever wanted.
