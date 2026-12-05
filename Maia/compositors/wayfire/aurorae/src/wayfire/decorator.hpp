#pragma once

#include "decoration-node.hpp"

#include <wayfire/object.hpp>
#include <wayfire/plugins/wm-actions-signals.hpp>
#include <wayfire/signal-definitions.hpp>

namespace aurorae::plugin
{
/**
 * Attached to a decorated toplevel as custom data: owns the decoration node
 * in the view's scene graph and forwards the view's state changes to it.
 */
class Decorator : public wf::custom_data_t
{
  public:
    Decorator(wayfire_toplevel_view view, std::shared_ptr<const Context> context);
    ~Decorator() override;

    wf::decoration_margins_t margins(const wf::toplevel_state_t& state) const;

  private:
    void connect_output();

    wayfire_toplevel_view view;
    std::shared_ptr<const Context> ctx;
    std::shared_ptr<DecorationNode> node;
    wf::output_t *watched_output = nullptr;

    wf::signal::connection_t<wf::view_activated_state_signal> on_activated;
    wf::signal::connection_t<wf::view_geometry_changed_signal> on_geometry;
    wf::signal::connection_t<wf::view_tiled_signal> on_tiled;
    wf::signal::connection_t<wf::view_fullscreen_signal> on_fullscreen;
    wf::signal::connection_t<wf::view_mapped_signal> on_mapped;
    wf::signal::connection_t<wf::view_set_sticky_signal> on_sticky;
    wf::signal::connection_t<wf::view_title_changed_signal> on_title;
    wf::signal::connection_t<wf::view_app_id_changed_signal> on_app_id;
    wf::signal::connection_t<wf::view_set_output_signal> on_output;
    wf::signal::connection_t<wf::wm_actions_above_changed_signal> on_above;
};
} // namespace aurorae::plugin
