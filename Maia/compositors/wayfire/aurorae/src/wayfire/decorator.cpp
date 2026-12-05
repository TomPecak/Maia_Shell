#include "decorator.hpp"

#include <wayfire/output.hpp>
#include <wayfire/scene-operations.hpp>
#include <wayfire/toplevel.hpp>

namespace aurorae::plugin
{
Decorator::Decorator(wayfire_toplevel_view view, std::shared_ptr<const Context> context) :
    view(view), ctx(std::move(context))
{
    node = std::make_shared<DecorationNode>(view, ctx);
    node->update();
    // Behind the window's surfaces: the frame and its shadow.
    wf::scene::add_back(view->get_surface_root_node(), node);

    auto update = [this] (auto*) { node->update(); };
    on_activated = update;
    on_geometry  = update;
    on_tiled     = update;
    on_fullscreen = update;
    on_mapped    = update;
    on_sticky    = update;
    on_title     = [this] (auto*) { node->title_changed(); };
    on_app_id    = [this] (auto*) { node->icon_changed(); };
    on_output    = [this] (auto*)
    {
        connect_output();
        node->update();
    };
    on_above = [this] (wf::wm_actions_above_changed_signal *ev)
    {
        if (ev->view == this->view)
        {
            node->update();
        }
    };

    view->connect(&on_activated);
    view->connect(&on_geometry);
    view->connect(&on_tiled);
    view->connect(&on_fullscreen);
    view->connect(&on_mapped);
    view->connect(&on_sticky);
    view->connect(&on_title);
    view->connect(&on_app_id);
    view->connect(&on_output);
    connect_output();
}

Decorator::~Decorator()
{
    wf::scene::remove_child(node);
}

void Decorator::connect_output()
{
    // wm-actions reports "keep above" changes on the view's output.
    on_above.disconnect();
    watched_output = view->get_output();
    if (watched_output)
    {
        watched_output->connect(&on_above);
    }
}

wf::decoration_margins_t Decorator::margins(const wf::toplevel_state_t& state) const
{
    return decoration_margins(*ctx, state);
}
} // namespace aurorae::plugin
