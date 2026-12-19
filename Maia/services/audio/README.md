# Audio

The sound of a Maia session: the outputs (speakers, headphones, a monitor's sound over
HDMI/DisplayPort, USB and Bluetooth devices), the inputs (microphones), the default ones, their
volumes, and the applications that play.

| Part | What it is |
|---|---|
| `contract/audio.capnp` | The contract: the state (devices, streams, cards, over-amplification), the default device, volume, mute, the volume keys' step, an application's volume, mute and move, a card's profile |
| `service/` | `maia-audio-service` (Rust): the sound server over the PulseAudio protocol (pipewire-pulse, or PulseAudio itself), followed by its events; Maia's own setting in `maia-audio-service.json` |
| `qml/` | `Maia.Audio` (C++): `Audio` (the default output and input at hand for a volume control or a desktop widget), `DevicesModel` (outputs, inputs), `StreamsModel` (the applications) |

**The stack.** PipeWire mixes; WirePlumber decides (links, the default devices the user chose,
the volumes it remembers, a jack's port when headphones are plugged in); pipewire-pulse speaks the
PulseAudio protocol, as GNOME (libgvc) and KDE (plasma-pa) use it. The service is the one process
of the session that talks to it: the shells, Maia Settings and widgets share its state over Cap'n
Proto instead of a library in each process.

**The protocol.** Its encoding is the `pulseaudio` crate's (pure Rust, no libpulse); the connection
is the service's own on tokio (`pulse.rs`): a request waits for its own reply, the replies and the
server's events are read as they come. Every change is followed through a subscription; nothing is
polled.

**Policy.** The service never changes the default device by itself: a device plugged in (a monitor
with speakers, a USB headset) does not take the sound away, as in GNOME; the user chooses it in the
shell or in Maia Settings › Sound, and WirePlumber remembers the choice. Requests that change
something are done in the order they come. Over-amplification (louder than 100 %, up to 150 %) is
Maia's setting; turned off, every volume over 100 % goes back to 100 %.

**Trying it.** `MAIA_AUDIO_BACKEND=fake` runs a fake PulseAudio server of its own (the real
protocol, no sound at all): a laptop with speakers, a monitor's HDMI sound, a microphone and Firefox
playing. `cargo test` runs the model, the connection's framing, the settings file, and the service
over its socket against that server (every request, a monitor unplugged, an application starting
and ending, the sound server missing and then there). The tests never touch the user's sound.
