# Audio

The sound of a Maia session: the outputs (speakers, headphones, a monitor's sound over
HDMI/DisplayPort, USB and Bluetooth devices), the inputs (microphones), the default ones, their
volumes, and the applications that play.

| Part | What it is |
|---|---|
| `contract/audio.capnp` | The contract: the state (devices, streams, cards, over-amplification), the default device, volume, mute, the volume keys' step, an application's volume, mute and move, a card's profile |
| `service/` | `maia-audio-service` (Rust): the sound server through libpulse (pipewire-pulse, or PulseAudio itself), followed by its events; Maia's own setting in `maia-audio-service.json` |
| `fake-pulse/` | A fake PulseAudio server for the tests only (`maia-fake-pulse-server`, built with BUILD_TESTING, never installed) |
| `qml/` | `Maia.Audio` (C++): `Audio` (the default output and input at hand for a volume control or a desktop widget), `DevicesModel` (outputs, inputs), `ProfilesModel` (the default device's configurations), `StreamsModel` (the applications); a signal per group of properties, sent only on a real change (a dragged volume runs no other binding) |

**The stack.** PipeWire mixes; WirePlumber decides (links, the default devices the user chose,
the volumes it remembers, a jack's port when headphones are plugged in); pipewire-pulse speaks the
PulseAudio protocol, as GNOME (libgvc) and KDE (plasma-pa) use it. The service is the one process
of the session that talks to it: the shells, Maia Settings and widgets share its state over Cap'n
Proto instead of a library in each process.

**The library.** libpulse, the PulseAudio client library that GNOME, KDE and nearly every
application use, through the `libpulse-binding` crate (a safe Rust API: no unsafe code in the
service). Building needs `libpulse-dev`; running, `libpulse0` and a sound server (`pipewire-pulse`).
libpulse runs its event loop in a thread of its own; its callbacks only send owned copies to the
service's tokio thread (`pulse.rs`). Every change is followed through a subscription; nothing is
polled. A request whose connection is lost answers at once (unavailable), it never waits forever.

**Policy.** Headphones plugged into a jack take the sound, as on Windows and as PulseAudio's
switch-on-port-available did: the service chooses the jack's port as a user would (the card to a
profile with it, then the default). WirePlumber does not, once the user chose the speakers' profile
on a card whose speakers and headphones are in two profiles: it keeps a profile the user chose
while that is available. Only the plugging in counts (headphones in at the start, or the speakers
chosen with the headphones in, stay as they are). Pulled out, the sound goes back to where it was
before they took it (else to the card's own speakers): WirePlumber would keep the headphones'
profile while a monitor's HDMI port in it is in use, and give the sound to the monitor.
WirePlumber also pauses media players (MPRIS) whose output goes away, and a profile switch takes the
outputs away: on PipeWire the service turns that off for the session (`wpctl settings
linking.pause-playback false`, not saved; `$MAIA_AUDIO_WPCTL` names another wpctl, empty: none;
never with `$PULSE_SERVER`), so a video goes on, on the new device. The service logs what it sees
(profiles, jacks, the defaults) in the session's log.
Nothing else plugged in (a monitor with speakers, a USB or Bluetooth headset) takes the sound away,
as in GNOME; the user chooses it in the shell or in Maia Settings › Sound, and WirePlumber
remembers the choice. Requests that change
something are done in the order they come. Over-amplification (louder than 100 %, up to 150 %) is
Maia's setting; turned off, every volume over 100 % goes back to 100 %.

**Devices are ports, as in GNOME.** A sound card offers its outputs in profiles, and some laptops
(Intel SOF) put the speakers and the headphones in two of them: "HiFi (…, Speaker)" and "HiFi (…,
Headphones)". The service lists the devices of the card's current profile and also the ports of
its other usable profiles (Device.active false), so the speakers stay on the list while the
headphones' profile is on. Choosing such a port switches the card to the best profile with it
(available, then the highest priority) and makes the device the default once the sound server has
it (after its events, nothing polled). A device's `profiles` are the usable profiles its port is in
("off" and "pro-audio" never are): Maia Settings offers them as "Configuration" only when there is
more than one, as GNOME does.

**Trying it.** `maia-fake-pulse-server <socket>` (fake-pulse/) is a PulseAudio server of its own:
the real protocol (the pulseaudio crate's encoding), no sound at all, a laptop with speakers and a
headphones' jack in two profiles (`plug_headphones`), a monitor's HDMI sound, a microphone and
Firefox playing. Point the service at it with
`PULSE_SERVER=unix:<socket>`. `cargo test` runs the model, the settings file, and the service over
its socket, through libpulse, against that server (every request, a monitor unplugged, an
application starting and ending, the sound server missing and then there). The tests never touch
the user's sound.
