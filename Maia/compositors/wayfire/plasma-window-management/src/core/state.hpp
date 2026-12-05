#pragma once

// The window state of org_kde_plasma_window_management, without Wayland or Wayfire: what a window
// is (window_state) becomes the protocol's state bit field (to_flags), and a set_state request
// becomes the changes it asks for (parse_set_state). Kept pure so the unit tests check exactly
// the mapping the plugin uses.

#include <cstdint>
#include <optional>

namespace pwm
{
// The protocol's enum org_kde_plasma_window_management.state (protocol.cpp checks the values
// against the generated header)
namespace flag
{
constexpr uint32_t active = 0x1;
constexpr uint32_t minimized = 0x2;
constexpr uint32_t maximized = 0x4;
constexpr uint32_t fullscreen = 0x8;
constexpr uint32_t keep_above = 0x10;
constexpr uint32_t keep_below = 0x20;
constexpr uint32_t on_all_desktops = 0x40;
constexpr uint32_t demands_attention = 0x80;
constexpr uint32_t closeable = 0x100;
constexpr uint32_t minimizable = 0x200;
constexpr uint32_t maximizable = 0x400;
constexpr uint32_t fullscreenable = 0x800;
constexpr uint32_t skiptaskbar = 0x1000;
constexpr uint32_t shadeable = 0x2000;
constexpr uint32_t shaded = 0x4000;
constexpr uint32_t movable = 0x8000;
constexpr uint32_t resizable = 0x10000;
constexpr uint32_t virtual_desktop_changeable = 0x20000;
constexpr uint32_t skipswitcher = 0x40000;
} // namespace flag

// What Wayfire knows about a window
struct window_state
{
    bool active = false;
    bool minimized = false;
    bool maximized = false;
    bool fullscreen = false;
    // wm-actions' always-on-top layer
    bool keep_above = false;
    // Wayfire's sticky views stay on every workspace
    bool sticky = false;
    bool demands_attention = false;
    // false for a window whose minimum and maximum size are the same
    bool resizable = true;
};

// The state bit field sent in state_changed. Also the capabilities: what a Wayfire window always
// allows (close, minimize, move, fullscreen) and what depends on its size limits (maximize, resize).
// Not sent: keep below, shading, skip taskbar/switcher (Wayfire has none of them) and changing
// the virtual desktop (Wayfire's workspaces are not the protocol's virtual desktops).
uint32_t to_flags(const window_state& state);

// The changes a set_state(flags, state) request asks for: a value for every flag in `flags`
// that Wayfire can change, nothing for the others
struct state_request
{
    std::optional<bool> active;
    std::optional<bool> minimized;
    std::optional<bool> maximized;
    std::optional<bool> fullscreen;
    std::optional<bool> keep_above;
    std::optional<bool> sticky;
};

state_request parse_set_state(uint32_t flags, uint32_t state);
} // namespace pwm
