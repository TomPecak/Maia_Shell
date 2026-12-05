#pragma once

// The Wayfire side: which windows exist and what they are, and what a client's request means for
// Wayfire's window manager.
//
// Every mapped toplevel view gets a view_window_t with its window_record_t. Its properties come
// from Wayfire's signals (title, app id, minimized, activated, tiled, fullscreen, sticky, parent,
// urgency, and wm-actions' always-on-top), so the plugin works only when something changes. The
// geometry is not watched: no work while a window is dragged or resized.
//
// The tracker runs only while an allowed client is bound (manager_t's hooks).

#include <map>
#include <memory>
#include <string>
#include <vector>

#include <wayfire/output-layout.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/plugins/wm-actions-signals.hpp>
#include <wayfire/toplevel-view.hpp>

#include "protocol/window.hpp"

namespace pwm
{
class manager_t;

class view_window_t : public window_controller_t
{
  public:
    view_window_t(manager_t& manager, wayfire_toplevel_view view);

    window_record_t& record()
    {
        return record_;
    }

    // Recomputes the state bit field (sent only if it changed)
    void update_state();

    void set_state(const state_request& request) override;
    void close() override;
    void request_move() override;
    void request_resize() override;
    void set_minimized_geometry(wl_resource *panel, int32_t x, int32_t y, int32_t width,
        int32_t height) override;
    void unset_minimized_geometry(wl_resource *panel) override;
    void send_to_output(wl_resource *output) override;

  private:
    // The window can still be acted upon (it may unmap before a request is handled)
    bool usable() const;
    void update_parent();

    wayfire_toplevel_view view;
    window_record_t record_;
    // Set by the client's urgency hint, cleared when it changes back or the window is activated
    bool demands_attention = false;

    wf::signal::connection_t<wf::view_title_changed_signal> on_title;
    wf::signal::connection_t<wf::view_app_id_changed_signal> on_app_id;
    wf::signal::connection_t<wf::view_minimized_signal> on_minimized;
    wf::signal::connection_t<wf::view_activated_state_signal> on_activated;
    wf::signal::connection_t<wf::view_tiled_signal> on_tiled;
    wf::signal::connection_t<wf::view_fullscreen_signal> on_fullscreen;
    wf::signal::connection_t<wf::view_set_sticky_signal> on_sticky;
    wf::signal::connection_t<wf::view_parent_changed_signal> on_parent;
    wf::signal::connection_t<wf::view_hints_changed_signal> on_hints;
};

class tracker_t
{
  public:
    explicit tracker_t(manager_t& manager) : manager(manager)
    {}

    ~tracker_t();

    // The hooks of manager_t
    void start();
    void stop();
    std::vector<std::string> stacking_order() const;

  private:
    void add(wayfire_toplevel_view view);
    void watch_output(wf::output_t *output);

    manager_t& manager;
    bool running = false;
    std::map<wf::toplevel_view_interface_t*, std::unique_ptr<view_window_t>> windows;

    wf::signal::connection_t<wf::view_mapped_signal> on_mapped;
    wf::signal::connection_t<wf::view_unmapped_signal> on_unmapped;
    wf::signal::connection_t<wf::output_added_signal> on_output_added;
    // wm-actions reports the always-on-top state on the output (one connection serves all of them)
    wf::signal::connection_t<wf::wm_actions_above_changed_signal> on_above_changed;
};
} // namespace pwm
