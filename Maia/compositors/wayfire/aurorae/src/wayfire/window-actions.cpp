#include "window-actions.hpp"

#include <linux/input-event-codes.h>

#include <wayfire/core.hpp>
#include <wayfire/output.hpp>
#include <wayfire/plugins/wm-actions-signals.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/toplevel.hpp>
#include <wayfire/window-manager.hpp>
#include <wayfire/workspace-set.hpp>

namespace aurorae::plugin
{
namespace
{
// wm-actions marks views kept above with this data.
constexpr const char *ABOVE_DATA = "wm-actions-above";

void toggle_tiled_edges(wayfire_toplevel_view view, uint32_t edges)
{
    const uint32_t current = view->pending_tiled_edges();
    if (edges == wf::TILED_EDGES_ALL)
    {
        wf::get_core().default_wm->tile_request(view, (current == wf::TILED_EDGES_ALL) ? 0 : edges);
        return;
    }

    // Vertical / horizontal maximization toggles just that pair of edges.
    wf::get_core().default_wm->tile_request(view,
        ((current & edges) == edges) ? (current & ~edges) : (current | edges));
}
} // namespace

bool is_maximized(const wf::toplevel_state_t& state)
{
    return state.tiled_edges == wf::TILED_EDGES_ALL;
}

bool has_fixed_size(wayfire_toplevel_view view)
{
    const auto min = view->toplevel()->get_min_size();
    const auto max = view->toplevel()->get_max_size();
    return (min.width > 0) && (min.width == max.width) && (min.height > 0) && (min.height == max.height);
}

std::array<ButtonAvailability, BUTTON_TYPE_COUNT> button_availability(wayfire_toplevel_view view)
{
    std::array<ButtonAvailability, BUTTON_TYPE_COUNT> buttons{};
    auto set = [&] (ButtonType type, bool visible, bool checked = false)
    {
        buttons[size_t(type)] = {visible, true, checked};
    };

    // Dialogs are not minimized on their own, fixed-size windows are not
    // maximized (as in KWin and Wayfire's own decorations).
    set(ButtonType::Minimize, view->parent == nullptr);
    set(ButtonType::Maximize, !has_fixed_size(view));
    set(ButtonType::Close, true);
    set(ButtonType::Menu, true);
    set(ButtonType::Spacer, true);

    // KDecoration only shows "on all desktops" when there is more than one.
    bool several_workspaces = false;
    if (auto wset = view->get_wset())
    {
        const auto grid = wset->get_workspace_grid_size();
        several_workspaces = grid.width * grid.height > 1;
    }

    set(ButtonType::OnAllDesktops, several_workspaces, view->sticky);
    set(ButtonType::KeepAbove, true, view->has_data(ABOVE_DATA));

    // No Wayfire equivalent: shading, keep-below, context help, app menus.
    set(ButtonType::Shade, false);
    set(ButtonType::KeepBelow, false);
    set(ButtonType::ContextHelp, false);
    set(ButtonType::ApplicationMenu, false);
    return buttons;
}

void toggle_maximize(wayfire_toplevel_view view)
{
    toggle_tiled_edges(view, wf::TILED_EDGES_ALL);
}

void show_window_menu(wayfire_toplevel_view view, wf::point_t surface_position)
{
    wf::view_show_window_menu_signal ev;
    ev.view = view;
    ev.relative_position = surface_position;
    wf::get_core().emit(&ev);
    if (auto output = view->get_output())
    {
        output->emit(&ev);
    }
}

void activate_button(wayfire_toplevel_view view, ButtonType type, uint32_t mouse_button)
{
    const bool left = mouse_button == BTN_LEFT;
    switch (type)
    {
      case ButtonType::Close:
        if (left)
        {
            view->close();
        }

        break;

      case ButtonType::Minimize:
        if (left)
        {
            wf::get_core().default_wm->minimize_request(view, true);
        }

        break;

      case ButtonType::Maximize:
        // KWin: left = both, middle = vertical, right = horizontal.
        if (left)
        {
            toggle_tiled_edges(view, wf::TILED_EDGES_ALL);
        } else if (mouse_button == BTN_MIDDLE)
        {
            toggle_tiled_edges(view, WLR_EDGE_TOP | WLR_EDGE_BOTTOM);
        } else if (mouse_button == BTN_RIGHT)
        {
            toggle_tiled_edges(view, WLR_EDGE_LEFT | WLR_EDGE_RIGHT);
        }

        break;

      case ButtonType::OnAllDesktops:
        if (left)
        {
            view->set_sticky(!view->sticky);
        }

        break;

      case ButtonType::KeepAbove:
        if (left && view->get_output())
        {
            wf::wm_actions_set_above_state_signal ev;
            ev.view  = view;
            ev.above = !view->has_data(ABOVE_DATA);
            view->get_output()->emit(&ev);
        }

        break;

      case ButtonType::Menu:
      case ButtonType::ApplicationMenu:
        if (left)
        {
            show_window_menu(view, {0, 0});
        }

        break;

      case ButtonType::ContextHelp:
      case ButtonType::Shade:
      case ButtonType::KeepBelow:
      case ButtonType::Spacer:
        break;
    }
}
} // namespace aurorae::plugin
