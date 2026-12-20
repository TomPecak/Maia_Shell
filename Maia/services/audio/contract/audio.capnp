@0x974038458a4ad6f0;

# Contract of the Maia audio service (maia.audio, version 1).
#
# The service (service/, Rust, maia-audio-service) is the process of a Maia session that knows the
# sound: the outputs (speakers, headphones, a monitor's sound over HDMI/DisplayPort, USB and
# Bluetooth devices), the inputs (microphones), which of them are the default ones, their volume,
# and the applications that play. Shells, Maia Settings, desktop widgets and apps (qml/, the
# Maia.Audio QML module) use it through this contract, over the Unix socket
#   $XDG_RUNTIME_DIR/maia/audio.sock
#
# The sound server does the work: PipeWire (through pipewire-pulse) or PulseAudio, over the
# PulseAudio protocol. WirePlumber (or PulseAudio) remembers the volumes and the default devices the
# user chose. Headphones plugged into a jack take the sound (as on Windows): the service chooses
# the jack's port as a user would, its card's profile switched when the headphones are in another
# one; pulled out, the sound goes back to where it was before them (else the card's speakers); only
# the plugging in and out count. Nothing else plugged in (a monitor, a USB or Bluetooth device)
# takes the sound away (as in GNOME); the service never changes the default device otherwise.
#
# Rules:
# - A device is identified by `id`: the sound server's name of it ("alsa_output.pci-….HiFi__Speaker__sink"),
#   the same as long as the device exists and again when it comes back; a port of another profile
#   by "port:<card>:<port>" (see Device.active). A stream by its index.
# - watch() sends the whole state at once and again after every change (it is small), as long as
#   the client keeps the returned Subscription.
# - Volumes: 1.0 is 100 % (the server's normal volume, its own perceptual scale); up to maxVolume.
#   A device's volume is its loudest channel; setting it keeps the balance between channels.
# - Results the user has to see are values (Result), not exceptions.

using Cxx = import "/capnp/c++.capnp";
$Cxx.namespace("MaiaAudio::Contract");

enum ErrorCode {
  none @0;
  notFound @1;            # no such device, stream or card (any more)
  invalidArgument @2;     # e.g. a negative volume, a profile the card does not have
  unavailable @3;         # no sound server (yet)
  failed @4;              # the sound server refused; message has its words (for logs)
}

struct Result {
  error @0 :ErrorCode;
  message @1 :Text;
}

# What a device is, for its icon and its wording (the look is the client's)
enum DeviceKind {
  speakers @0;            # built-in or analog speakers
  headphones @1;
  headset @2;             # headphones with a microphone
  hdmi @3;                # a monitor's or TV's sound over HDMI/DisplayPort
  usb @4;
  bluetooth @5;
  microphone @6;
  lineIn @7;
  other @8;
}

struct Device {
  id @0 :Text;
  name @1 :Text;          # what it is: its port ("Speaker", "HDMI / DisplayPort 1 Output")
  origin @2 :Text;        # where it is: its card or product ("Raptor Lake-P/U/H cAVS"), to tell two apart
  kind @3 :DeviceKind;
  available @4 :Bool;     # usable: false for a monitor's sound with no monitor plugged in (clients hide it)
  volume @5 :Float32;
  muted @6 :Bool;
  isDefault @7 :Bool;
  card @8 :Text;          # its card's name ("" none), for its profiles
  # A device of its card's current profile; false: a port of another profile (the laptop's
  # speakers while its headphones' profile is on). Chosen (setDefault), the card switches to a
  # profile with it, and it becomes the default once it is there. Its volume is then unknown (0).
  active @9 :Bool;
  # The usable profiles its port is in (not "off" nor "pro-audio"): more than one, a client may
  # offer them (GNOME's "Configuration")
  profiles @10 :List(Text);
}

struct Profile {
  name @0 :Text;
  description @1 :Text;   # "HiFi (HDMI1, HDMI2, HDMI3, Mic1, Mic2, Speaker)", "Headset Head Unit (HSP/HFP)"
  available @2 :Bool;
}

struct Card {
  name @0 :Text;
  description @1 :Text;
  profiles @2 :List(Profile);
  activeProfile @3 :Text;
}

# An application that plays
struct Stream {
  id @0 :UInt32;
  appName @1 :Text;       # "Firefox"
  appId @2 :Text;         # its desktop entry's id when the application tells it ("" unknown)
  iconName @3 :Text;      # the icon the application names ("" none)
  binary @4 :Text;        # its program ("firefox"), to find its desktop entry otherwise
  title @5 :Text;         # what it plays ("Playback", a video's title)
  device @6 :Text;        # the output it plays on (Device.id)
  volume @7 :Float32;
  muted @8 :Bool;
  paused @9 :Bool;        # corked: it plays nothing now
}

struct State {
  available @0 :Bool;     # connected to the sound server
  server @1 :Text;        # "PulseAudio (on PipeWire 1.6.2)"
  outputs @2 :List(Device);
  inputs @3 :List(Device);        # microphones and line-ins (not the outputs' monitors)
  streams @4 :List(Stream);
  cards @5 :List(Card);
  maxVolume @6 :Float32;          # 1.0, or 1.5 with overAmplification
  overAmplification @7 :Bool;     # louder than 100 % allowed (Maia's setting)
}

interface Listener {
  changed @0 (state :State);
}

# Released by the client: no more changed() calls
interface Subscription {}

interface AudioService {
  info @0 () -> (serviceVersion :Text);
  watch @1 (listener :Listener) -> (subscription :Subscription);

  # The default output or input (by the device's kind), remembered by the sound server; a port of
  # another profile switches its card first
  setDefault @2 (id :Text) -> (result :Result);
  setVolume @3 (id :Text, volume :Float32) -> (result :Result);
  setMuted @4 (id :Text, muted :Bool) -> (result :Result);
  # The default output, a step (5 %) up or down per step, unmuted when raised (volume keys)
  stepVolume @5 (steps :Int8) -> (result :Result, volume :Float32);

  setStreamVolume @6 (id :UInt32, volume :Float32) -> (result :Result);
  setStreamMuted @7 (id :UInt32, muted :Bool) -> (result :Result);
  # An application to another output
  moveStream @8 (id :UInt32, device :Text) -> (result :Result);

  setProfile @9 (card :Text, profile :Text) -> (result :Result);
  # Louder than 100 % allowed; off: every volume over 100 % back to 100 %
  setOverAmplification @10 (enabled :Bool) -> (result :Result);
}
