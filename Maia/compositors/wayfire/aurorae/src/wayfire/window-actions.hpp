#pragma once

#include "core/decoration-layout.hpp"

#include <wayfire/toplevel-view.hpp>

namespace aurorae::plugin
{
// What decoration buttons and the title bar do to a Wayfire view, and what
// the window manager offers for it. Mirrors KWin's behaviour where Wayfire
// has an equivalent.

bool is_maximized(const wf::toplevel_state_t& state);

// Whether the client allows resizing at all (no fixed size).
bool has_fixed_size(wayfire_toplevel_view view);

// Visibility and checked state of every button type for this view.
std::array<ButtonAvailability, BUTTON_TYPE_COUNT> button_availability(wayfire_toplevel_view view);

// A click on a decoration button. `mouse_button` is a linux input code.
void activate_button(wayfire_toplevel_view view, ButtonType type, uint32_t mouse_button);

void toggle_maximize(wayfire_toplevel_view view);
void show_window_menu(wayfire_toplevel_view view, wf::point_t surface_position);
} // namespace aurorae::plugin
