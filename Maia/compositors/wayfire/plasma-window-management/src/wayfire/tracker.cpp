#include "wayfire/tracker.hpp"

#include <algorithm>
#include <wayfire/config.h>
#include <wayfire/core.hpp>
#include <wayfire/nonstd/wlroots-full.hpp>
#include <wayfire/output-layout.hpp>
#include <wayfire/output.hpp>
#include <wayfire/toplevel.hpp>
#include <wayfire/window-manager.hpp>
#include <wayfire/workspace-set.hpp>

#include "protocol/manager.hpp"

namespace pwm
{
namespace
{
std::string uuid_of(wf::view_interface_t *view)
{
    // Wayfire's view ids are unique while it runs, which is all the protocol needs
    return "wayfire-" + std::to_string(view->get_id());
}

wlr_xwayland_surface *xwayland_surface_of(wayfire_toplevel_view view)
{
#if WF_HAS_XWAYLAND
    if (auto surface = view->get_wlr_surface())
    {
        return wlr_xwayland_surface_try_from_wlr_surface(surface);
    }
#endif
    return nullptr;
}

uint32_t pid_of(wayfire_toplevel_view view)
{
    // An Xwayland window: its own process, not Xwayland's
    if (auto xsurface = xwayland_surface_of(view))
    {
        return uint32_t(std::max(xsurface->pid, 0));
    }

    pid_t pid = 0;
    if (auto client = view->get_client())
    {
        wl_client_get_credentials(client, &pid, nullptr, nullptr);
    }

    return uint32_t(std::max(pid, 0));
}

bool is_tracked(wayfire_toplevel_view view)
{
    return view && view->is_mapped() && (view->role == wf::VIEW_ROLE_TOPLEVEL);
}

// A window whose minimum and maximum size are the same cannot be resized (nor maximized)
bool is_resizable(wayfire_toplevel_view view)
{
    auto toplevel = view->toplevel();
    const auto min = toplevel->get_min_size();
    const auto max = toplevel->get_max_size();
    return !((max.width > 0) && (max.height > 0) && (min.width == max.width) && (min.height == max.height));
}
} // namespace

view_window_t::view_window_t(manager_t& manager, wayfire_toplevel_view view) :
    view(view), record_(manager, *this, view->get_id(), uuid_of(view.get()))
{
    record_.set_title(view->get_title());
    record_.set_app_id(view->get_app_id());
    record_.set_pid(pid_of(view));
    if (auto xsurface = xwayland_surface_of(view))
    {
        record_.set_resource_name(xsurface->instance ? xsurface->instance : "");
    }

    update_state();
    update_parent();

    on_title  = [this] (auto) { record_.set_title(this->view->get_title()); };
    on_app_id = [this] (auto) { record_.set_app_id(this->view->get_app_id()); };
    on_minimized = [this] (auto) { update_state(); };
    on_activated = [this] (auto)
    {
        if (this->view->activated)
        {
            demands_attention = false;
        }

        update_state();
    };
    on_tiled = [this] (auto) { update_state(); };
    on_fullscreen = [this] (auto) { update_state(); };
    on_sticky = [this] (auto) { update_state(); };
    on_parent = [this] (auto) { update_parent(); };
    on_hints  = [this] (wf::view_hints_changed_signal *ev)
    {
        demands_attention = ev->demands_attention && !this->view->activated;
        update_state();
    };

    view->connect(&on_title);
    view->connect(&on_app_id);
    view->connect(&on_minimized);
    view->connect(&on_activated);
    view->connect(&on_tiled);
    view->connect(&on_fullscreen);
    view->connect(&on_sticky);
    view->connect(&on_parent);
    view->connect(&on_hints);
}

void view_window_t::update_state()
{
    window_state state;
    state.active     = view->activated;
    state.minimized  = view->minimized;
    state.maximized  = view->pending_tiled_edges() == wf::TILED_EDGES_ALL;
    state.fullscreen = view->pending_fullscreen();
    state.keep_above = view->has_data("wm-actions-above");
    state.sticky     = view->sticky;
    state.demands_attention = demands_attention;
    state.resizable = is_resizable(view);
    record_.set_state(to_flags(state));
}

void view_window_t::update_parent()
{
    record_.set_parent(view->parent ? uuid_of(view->parent.get()) : std::string());
}

bool view_window_t::usable() const
{
    return view->is_mapped() && view->get_output();
}

void view_window_t::set_state(const state_request& request)
{
    if (!usable())
    {
        return;
    }

    auto& wm = wf::get_core().default_wm;
    if (request.fullscreen && (*request.fullscreen != view->pending_fullscreen()))
    {
        wm->fullscreen_request(view, view->get_output(), *request.fullscreen);
    }

    if (request.maximized && (*request.maximized != (view->pending_tiled_edges() == wf::TILED_EDGES_ALL)))
    {
        wm->tile_request(view, *request.maximized ? wf::TILED_EDGES_ALL : 0);
    }

    if (request.keep_above && (*request.keep_above != view->has_data("wm-actions-above")))
    {
        // Carried out by the wm-actions plugin; without it nothing changes
        wf::wm_actions_set_above_state_signal signal;
        signal.view  = view;
        signal.above = *request.keep_above;
        view->get_output()->emit(&signal);
    }

    if (request.sticky && (*request.sticky != view->sticky))
    {
        view->set_sticky(*request.sticky);
    }

    // Last: minimizing and activating, so "restore and activate" in one request ends active
    if (request.minimized && (*request.minimized != view->minimized))
    {
        wm->minimize_request(view, *request.minimized);
    }

    // Brings the window up (from another workspace too) and restores it if it is minimized.
    // Deactivating is not a thing in Wayfire: some other window would have to get the focus.
    if (request.active && *request.active && !(request.minimized && *request.minimized))
    {
        wm->focus_request(view);
    }
}

void view_window_t::close()
{
    if (view->is_mapped())
    {
        view->close();
    }
}

void view_window_t::request_move()
{
    // Wayfire's move plugin: the window follows the pointer until a button is released
    if (usable())
    {
        wf::get_core().default_wm->move_request(view);
    }
}

void view_window_t::request_resize()
{
    // Wayfire's resize plugin, from the edges nearest to the pointer
    if (usable())
    {
        wf::get_core().default_wm->resize_request(view, 0);
    }
}

void view_window_t::set_minimized_geometry(wl_resource *panel, int32_t x, int32_t y, int32_t width,
    int32_t height)
{
    // Like Wayfire's foreign-toplevel: the hint is relative to the panel, made global here
    auto relative_to = panel ? wf::wl_surface_to_wayfire_view(panel) : nullptr;
    if (!relative_to || !view->is_mapped())
    {
        return;
    }

    const wf::pointf_t origin = relative_to->get_surface_root_node()->to_global({0, 0});
    view->set_minimize_hint({int(x + origin.x), int(y + origin.y), width, height});
}

void view_window_t::unset_minimized_geometry(wl_resource*)
{
    if (view->is_mapped())
    {
        view->set_minimize_hint({0, 0, 0, 0});
    }
}

void view_window_t::send_to_output(wl_resource *output)
{
    auto wlr = output ? wlr_output_from_resource(output) : nullptr;
    auto target = wlr ? wf::get_core().output_layout->find_output(wlr) : nullptr;
    if (target && usable() && (target != view->get_output()))
    {
        wf::move_view_to_output(view, target, true);
    }
}

tracker_t::~tracker_t()
{
    stop();
}

void tracker_t::start()
{
    if (running)
    {
        return;
    }

    running = true;
    on_mapped = [this] (wf::view_mapped_signal *ev)
    {
        add(wf::toplevel_cast(ev->view));
    };
    on_unmapped = [this] (wf::view_unmapped_signal *ev)
    {
        // The record's destructor sends unmapped
        windows.erase(wf::toplevel_cast(ev->view).get());
    };
    on_output_added = [this] (wf::output_added_signal *ev) { watch_output(ev->output); };
    on_above_changed = [this] (wf::wm_actions_above_changed_signal *ev)
    {
        auto it = windows.find(wf::toplevel_cast(ev->view).get());
        if (it != windows.end())
        {
            it->second->update_state();
        }
    };

    auto& core = wf::get_core();
    core.connect(&on_mapped);
    core.connect(&on_unmapped);
    core.output_layout->connect(&on_output_added);
    for (auto output : core.output_layout->get_outputs())
    {
        watch_output(output);
    }

    for (auto& view : core.get_all_views())
    {
        add(wf::toplevel_cast(view));
    }
}

void tracker_t::stop()
{
    if (!running)
    {
        return;
    }

    running = false;
    on_mapped.disconnect();
    on_unmapped.disconnect();
    on_output_added.disconnect();
    on_above_changed.disconnect();
    windows.clear();
}

void tracker_t::add(wayfire_toplevel_view view)
{
    if (!is_tracked(view) || windows.contains(view.get()))
    {
        return;
    }

    auto window = std::make_unique<view_window_t>(manager, view);
    auto& record = window->record();
    windows[view.get()] = std::move(window);
    manager.announce(record);
}

void tracker_t::watch_output(wf::output_t *output)
{
    output->connect(&on_above_changed);
}

std::vector<std::string> tracker_t::stacking_order() const
{
    // Bottom to top, like KWin; Wayfire sorts its views from the top
    std::vector<std::string> order;
    for (auto output : wf::get_core().output_layout->get_outputs())
    {
        auto views = output->wset()->get_views(wf::WSET_MAPPED_ONLY | wf::WSET_SORT_STACKING);
        for (auto it = views.rbegin(); it != views.rend(); ++it)
        {
            if (windows.contains(it->get()))
            {
                order.push_back(uuid_of(it->get()));
            }
        }
    }

    return order;
}
} // namespace pwm
