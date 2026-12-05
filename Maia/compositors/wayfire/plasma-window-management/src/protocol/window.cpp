#include "protocol/window.hpp"

#include <algorithm>
#include <unistd.h>
#include <wayland-server-core.h>

#include "core/text.hpp"
#include "plasma-window-management-protocol.h"
#include "protocol/manager.hpp"

namespace pwm
{
// The user data of an org_kde_plasma_window object; `window` is null once the window is gone
struct window_record_t::resource_t
{
    window_record_t *window;
    wl_resource *resource;
};

namespace
{
window_record_t::resource_t *data_of(wl_resource *resource)
{
    return static_cast<window_record_t::resource_t*>(wl_resource_get_user_data(resource));
}

bool has(wl_resource *resource, uint32_t since)
{
    return uint32_t(wl_resource_get_version(resource)) >= since;
}
} // namespace

// The requests of org_kde_plasma_window. A request on an object whose window is gone does nothing.
struct window_requests
{
    static window_controller_t *controller(wl_resource *resource)
    {
        auto data = data_of(resource);
        return data->window ? &data->window->controller : nullptr;
    }

    static void set_state(wl_client*, wl_resource *resource, uint32_t flags, uint32_t state)
    {
        if (auto c = controller(resource))
        {
            c->set_state(parse_set_state(flags, state));
        }
    }

    static void close(wl_client*, wl_resource *resource)
    {
        if (auto c = controller(resource))
        {
            c->close();
        }
    }

    static void request_move(wl_client*, wl_resource *resource)
    {
        if (auto c = controller(resource))
        {
            c->request_move();
        }
    }

    static void request_resize(wl_client*, wl_resource *resource)
    {
        if (auto c = controller(resource))
        {
            c->request_resize();
        }
    }

    static void set_minimized_geometry(wl_client*, wl_resource *resource, wl_resource *panel,
        uint32_t x, uint32_t y, uint32_t width, uint32_t height)
    {
        if (auto c = controller(resource))
        {
            c->set_minimized_geometry(panel, int32_t(x), int32_t(y), int32_t(width), int32_t(height));
        }
    }

    static void unset_minimized_geometry(wl_client*, wl_resource *resource, wl_resource *panel)
    {
        if (auto c = controller(resource))
        {
            c->unset_minimized_geometry(panel);
        }
    }

    static void send_to_output(wl_client*, wl_resource *resource, wl_resource *output)
    {
        if (auto c = controller(resource))
        {
            c->send_to_output(output);
        }
    }

    static void destroy(wl_client*, wl_resource *resource)
    {
        wl_resource_destroy(resource);
    }

    // Bitmap icons are a serialized QIcon (QDataStream), which needs Qt; not offered (no
    // icon_changed is ever sent). Closing the descriptor tells the client there is none.
    static void get_icon(wl_client*, wl_resource*, int32_t fd)
    {
        ::close(fd);
    }

    // The protocol's virtual desktops and KDE's activities have no counterpart in Wayfire (its
    // workspaces are a grid per output): accepted and ignored, and no window is ever on one
    static void set_virtual_desktop(wl_client*, wl_resource*, uint32_t)
    {}

    static void request_enter_virtual_desktop(wl_client*, wl_resource*, const char*)
    {}

    static void request_enter_new_virtual_desktop(wl_client*, wl_resource*)
    {}

    static void request_leave_virtual_desktop(wl_client*, wl_resource*, const char*)
    {}

    static void request_enter_activity(wl_client*, wl_resource*, const char*)
    {}

    static void request_leave_activity(wl_client*, wl_resource*, const char*)
    {}

    static void destroyed(wl_resource *resource)
    {
        auto data = data_of(resource);
        if (data->window)
        {
            data->window->remove(data);
        }

        delete data;
    }
};

namespace
{
const struct org_kde_plasma_window_interface window_implementation = {
    .set_state = window_requests::set_state,
    .set_virtual_desktop = window_requests::set_virtual_desktop,
    .set_minimized_geometry = window_requests::set_minimized_geometry,
    .unset_minimized_geometry = window_requests::unset_minimized_geometry,
    .close = window_requests::close,
    .request_move   = window_requests::request_move,
    .request_resize = window_requests::request_resize,
    .destroy  = window_requests::destroy,
    .get_icon = window_requests::get_icon,
    .request_enter_virtual_desktop     = window_requests::request_enter_virtual_desktop,
    .request_enter_new_virtual_desktop = window_requests::request_enter_new_virtual_desktop,
    .request_leave_virtual_desktop     = window_requests::request_leave_virtual_desktop,
    .request_enter_activity = window_requests::request_enter_activity,
    .request_leave_activity = window_requests::request_leave_activity,
    .send_to_output = window_requests::send_to_output,
};

wl_resource *create_resource(wl_client *client, uint32_t version, uint32_t id, window_record_t *window)
{
    auto resource = wl_resource_create(client, &org_kde_plasma_window_interface, int(version), id);
    if (!resource)
    {
        wl_client_post_no_memory(client);
        return nullptr;
    }

    auto data = new window_record_t::resource_t{window, resource};
    wl_resource_set_implementation(resource, &window_implementation, data, window_requests::destroyed);
    return resource;
}
} // namespace

window_record_t::window_record_t(manager_t& manager, window_controller_t& controller, uint32_t id,
    std::string uuid) :
    manager(manager), controller(controller), id_(id), uuid_(std::move(uuid))
{}

window_record_t::~window_record_t()
{
    unmap();
    manager.forget(*this);
}

void window_record_t::set_title(const std::string& value)
{
    auto truncated = truncate_utf8(value);
    if (truncated == title)
    {
        return;
    }

    title = std::move(truncated);
    for (auto r : resources)
    {
        org_kde_plasma_window_send_title_changed(r->resource, title.c_str());
    }
}

void window_record_t::set_app_id(const std::string& value)
{
    auto truncated = truncate_utf8(value);
    if (truncated == app_id)
    {
        return;
    }

    app_id = std::move(truncated);
    for (auto r : resources)
    {
        org_kde_plasma_window_send_app_id_changed(r->resource, app_id.c_str());
    }
}

void window_record_t::set_pid(uint32_t value)
{
    if (value == pid)
    {
        return;
    }

    pid = value;
    for (auto r : resources)
    {
        if (has(r->resource, ORG_KDE_PLASMA_WINDOW_PID_CHANGED_SINCE_VERSION))
        {
            org_kde_plasma_window_send_pid_changed(r->resource, pid);
        }
    }
}

void window_record_t::set_resource_name(const std::string& value)
{
    auto truncated = truncate_utf8(value);
    if (truncated == resource_name)
    {
        return;
    }

    resource_name = std::move(truncated);
    for (auto r : resources)
    {
        if (has(r->resource, ORG_KDE_PLASMA_WINDOW_RESOURCE_NAME_CHANGED_SINCE_VERSION))
        {
            org_kde_plasma_window_send_resource_name_changed(r->resource, resource_name.c_str());
        }
    }
}

void window_record_t::set_state(uint32_t flags)
{
    if (flags == state)
    {
        return;
    }

    state = flags;
    for (auto r : resources)
    {
        org_kde_plasma_window_send_state_changed(r->resource, state);
    }
}

void window_record_t::set_parent(const std::string& value)
{
    if (value == parent_uuid)
    {
        return;
    }

    parent_uuid = value;
    for (auto r : resources)
    {
        send_parent(r->resource);
    }
}

void window_record_t::send_parent(wl_resource *resource)
{
    if (!has(resource, ORG_KDE_PLASMA_WINDOW_PARENT_WINDOW_SINCE_VERSION))
    {
        return;
    }

    // The parent as the client knows it: its object of the parent window, if it made one
    wl_resource *parent = nullptr;
    if (auto window = parent_uuid.empty() ? nullptr : manager.find(parent_uuid))
    {
        auto client = wl_resource_get_client(resource);
        auto it = std::find_if(window->resources.begin(), window->resources.end(), [&] (resource_t *r)
        {
            return wl_resource_get_client(r->resource) == client;
        });
        if (it != window->resources.end())
        {
            parent = (*it)->resource;
        }
    }

    org_kde_plasma_window_send_parent_window(resource, parent);
}

void window_record_t::add_resource(wl_client *client, uint32_t version, uint32_t id)
{
    if (unmapped)
    {
        add_unmapped_resource(client, version, id);
        return;
    }

    auto resource = create_resource(client, version, id, this);
    if (!resource)
    {
        return;
    }

    resources.push_back(data_of(resource));
    send_initial_state(resource);
}

void window_record_t::add_unmapped_resource(wl_client *client, uint32_t version, uint32_t id)
{
    auto resource = create_resource(client, version, id, nullptr);
    if (!resource)
    {
        return;
    }

    if (has(resource, ORG_KDE_PLASMA_WINDOW_INITIAL_STATE_SINCE_VERSION))
    {
        org_kde_plasma_window_send_initial_state(resource);
    }

    org_kde_plasma_window_send_unmapped(resource);
}

void window_record_t::send_initial_state(wl_resource *resource)
{
    // The order of KWin's sendInitialState
    if (!app_id.empty())
    {
        org_kde_plasma_window_send_app_id_changed(resource, app_id.c_str());
    }

    if (pid && has(resource, ORG_KDE_PLASMA_WINDOW_PID_CHANGED_SINCE_VERSION))
    {
        org_kde_plasma_window_send_pid_changed(resource, pid);
    }

    if (!title.empty())
    {
        org_kde_plasma_window_send_title_changed(resource, title.c_str());
    }

    org_kde_plasma_window_send_state_changed(resource, state);
    send_parent(resource);
    if (!resource_name.empty() && has(resource, ORG_KDE_PLASMA_WINDOW_RESOURCE_NAME_CHANGED_SINCE_VERSION))
    {
        org_kde_plasma_window_send_resource_name_changed(resource, resource_name.c_str());
    }

    if (has(resource, ORG_KDE_PLASMA_WINDOW_INITIAL_STATE_SINCE_VERSION))
    {
        org_kde_plasma_window_send_initial_state(resource);
    }
}

void window_record_t::unmap()
{
    if (unmapped)
    {
        return;
    }

    unmapped = true;
    for (auto r : resources)
    {
        org_kde_plasma_window_send_unmapped(r->resource);
        r->window = nullptr;
    }

    resources.clear();
}

void window_record_t::remove(resource_t *resource)
{
    std::erase(resources, resource);
}
} // namespace pwm
