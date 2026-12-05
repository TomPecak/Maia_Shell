#include "protocol/manager.hpp"

#include <algorithm>
#include <wayland-server-core.h>
#include <wayfire/util/log.hpp>

#include "plasma-window-management-protocol.h"
#include "protocol/window.hpp"

// core/state.hpp repeats the protocol's state enum to stay free of Wayland
static_assert(pwm::flag::active == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_ACTIVE);
static_assert(pwm::flag::minimized == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_MINIMIZED);
static_assert(pwm::flag::maximized == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_MAXIMIZED);
static_assert(pwm::flag::fullscreen == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_FULLSCREEN);
static_assert(pwm::flag::keep_above == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_KEEP_ABOVE);
static_assert(pwm::flag::keep_below == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_KEEP_BELOW);
static_assert(pwm::flag::on_all_desktops == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_ON_ALL_DESKTOPS);
static_assert(pwm::flag::demands_attention == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_DEMANDS_ATTENTION);
static_assert(pwm::flag::closeable == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_CLOSEABLE);
static_assert(pwm::flag::minimizable == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_MINIMIZABLE);
static_assert(pwm::flag::maximizable == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_MAXIMIZABLE);
static_assert(pwm::flag::fullscreenable == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_FULLSCREENABLE);
static_assert(pwm::flag::skiptaskbar == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_SKIPTASKBAR);
static_assert(pwm::flag::shadeable == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_SHADEABLE);
static_assert(pwm::flag::shaded == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_SHADED);
static_assert(pwm::flag::movable == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_MOVABLE);
static_assert(pwm::flag::resizable == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_RESIZABLE);
static_assert(pwm::flag::virtual_desktop_changeable ==
    ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_VIRTUAL_DESKTOP_CHANGEABLE);
static_assert(pwm::flag::skipswitcher == ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STATE_SKIPSWITCHER);

namespace pwm
{
// The user data of an org_kde_plasma_window_management object; `manager` is null after the
// plugin's manager is gone
struct manager_t::resource_t
{
    manager_t *manager;
    wl_resource *resource;
    bool allowed;
};

namespace
{
manager_t::resource_t *data_of(wl_resource *resource)
{
    return static_cast<manager_t::resource_t*>(wl_resource_get_user_data(resource));
}

bool has(wl_resource *resource, uint32_t since)
{
    return uint32_t(wl_resource_get_version(resource)) >= since;
}

// The client's objects get the version of its manager object
uint32_t version_of(wl_resource *resource)
{
    return uint32_t(wl_resource_get_version(resource));
}
} // namespace

struct manager_requests
{
    // Wayfire's "show desktop" is an activator of the wm-actions plugin, not something a client can
    // switch: accepted and ignored (the state stays disabled)
    static void show_desktop(wl_client*, wl_resource*, uint32_t)
    {}

    static void get_window(wl_client *client, wl_resource *resource, uint32_t id, uint32_t window_id)
    {
        auto data = data_of(resource);
        auto window = (data->manager && data->allowed) ? data->manager->find(window_id) : nullptr;
        if (window)
        {
            window->add_resource(client, version_of(resource), id);
        } else
        {
            window_record_t::add_unmapped_resource(client, version_of(resource), id);
        }
    }

    static void get_window_by_uuid(wl_client *client, wl_resource *resource, uint32_t id, const char *uuid)
    {
        auto data = data_of(resource);
        auto window = (data->manager && data->allowed && uuid) ? data->manager->find(std::string(uuid)) : nullptr;
        if (window)
        {
            window->add_resource(client, version_of(resource), id);
        } else
        {
            window_record_t::add_unmapped_resource(client, version_of(resource), id);
        }
    }

    // Answered on request only: Wayfire's stacking order is read when asked, never watched, so
    // stacking_order_changed_2 is not sent
    static void get_stacking_order(wl_client *client, wl_resource *resource, uint32_t id)
    {
        auto order = wl_resource_create(client, &org_kde_plasma_stacking_order_interface,
            wl_resource_get_version(resource), id);
        if (!order)
        {
            wl_client_post_no_memory(client);
            return;
        }

        wl_resource_set_implementation(order, nullptr, nullptr, nullptr);
        auto data = data_of(resource);
        if (data->manager && data->allowed)
        {
            for (const auto& uuid : data->manager->hooks.stacking_order())
            {
                org_kde_plasma_stacking_order_send_window(order, uuid.c_str());
            }
        }

        org_kde_plasma_stacking_order_send_done(order);
        wl_resource_destroy(order);
    }

    static void destroyed(wl_resource *resource)
    {
        auto data = data_of(resource);
        if (data->manager)
        {
            data->manager->remove(data);
        }

        delete data;
    }
};

namespace
{
const struct org_kde_plasma_window_management_interface manager_implementation = {
    .show_desktop = manager_requests::show_desktop,
    .get_window   = manager_requests::get_window,
    .get_window_by_uuid = manager_requests::get_window_by_uuid,
    .get_stacking_order = manager_requests::get_stacking_order,
};

pid_t pid_of(wl_client *client)
{
    pid_t pid = 0;
    wl_client_get_credentials(client, &pid, nullptr, nullptr);
    return pid;
}
} // namespace

manager_t::manager_t(wl_display *display, hooks_t hooks) : hooks(std::move(hooks))
{
    global = wl_global_create(display, &org_kde_plasma_window_management_interface, int(manager_version),
        this, &manager_t::bind);
    if (!global)
    {
        LOGE("plasma-window-management: cannot create the global");
    }
}

manager_t::~manager_t()
{
    for (auto r : resources)
    {
        r->manager = nullptr;
    }

    if (allowed_clients > 0)
    {
        allowed_clients = 0;
        hooks.stop_tracking();
    }

    if (global)
    {
        wl_global_destroy(global);
    }
}

void manager_t::bind(wl_client *client, void *data, uint32_t version, uint32_t id)
{
    auto manager  = static_cast<manager_t*>(data);
    auto resource = wl_resource_create(client, &org_kde_plasma_window_management_interface, int(version), id);
    if (!resource)
    {
        wl_client_post_no_memory(client);
        return;
    }

    const pid_t pid = pid_of(client);
    const std::string executable = executable_of(pid);
    const bool allowed = allows(manager->hooks.policy(), executable);

    auto r = new resource_t{manager, resource, allowed};
    wl_resource_set_implementation(resource, &manager_implementation, r, manager_requests::destroyed);
    manager->resources.push_back(r);

    if (!allowed)
    {
        LOGW("plasma-window-management: ", executable.empty() ? "an unknown program" : executable,
            " (pid ", pid, ") may not see the windows; add it to plasma-window-management/allowed_clients");
        return;
    }

    LOGI("plasma-window-management: ", executable, " (pid ", pid, ") bound version ", version);
    if (manager->allowed_clients++ == 0)
    {
        // Announces every window, to this client too
        manager->hooks.start_tracking();
    } else
    {
        for (const auto& [uuid, window] : manager->windows)
        {
            manager->send_window(r, *window);
        }
    }

    org_kde_plasma_window_management_send_show_desktop_changed(resource,
        ORG_KDE_PLASMA_WINDOW_MANAGEMENT_SHOW_DESKTOP_DISABLED);
    manager->send_stacking_order_uuids(r);
}

void manager_t::remove(resource_t *resource)
{
    std::erase(resources, resource);
    if (resource->allowed && (--allowed_clients == 0))
    {
        hooks.stop_tracking();
    }
}

void manager_t::send_window(resource_t *resource, const window_record_t& window)
{
    if (has(resource->resource, ORG_KDE_PLASMA_WINDOW_MANAGEMENT_WINDOW_WITH_UUID_SINCE_VERSION))
    {
        org_kde_plasma_window_management_send_window_with_uuid(resource->resource, window.id(),
            window.uuid().c_str());
    } else
    {
        org_kde_plasma_window_management_send_window(resource->resource, window.id());
    }
}

// Before version 17 the order is sent on bind (and should be on every change, which this
// implementation does not watch)
void manager_t::send_stacking_order_uuids(resource_t *resource)
{
    if (has(resource->resource, ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STACKING_ORDER_CHANGED_2_SINCE_VERSION) ||
        !has(resource->resource, ORG_KDE_PLASMA_WINDOW_MANAGEMENT_STACKING_ORDER_UUID_CHANGED_SINCE_VERSION))
    {
        return;
    }

    std::string joined;
    for (const auto& uuid : hooks.stacking_order())
    {
        if (!joined.empty())
        {
            joined += ';';
        }

        joined += uuid;
    }

    org_kde_plasma_window_management_send_stacking_order_uuid_changed(resource->resource, joined.c_str());
}

void manager_t::announce(window_record_t& window)
{
    windows[window.uuid()] = &window;
    for (auto r : resources)
    {
        if (r->allowed)
        {
            send_window(r, window);
        }
    }
}

void manager_t::forget(window_record_t& window)
{
    auto it = windows.find(window.uuid());
    if ((it != windows.end()) && (it->second == &window))
    {
        windows.erase(it);
    }
}

window_record_t *manager_t::find(const std::string& uuid) const
{
    auto it = windows.find(uuid);
    return (it != windows.end()) ? it->second : nullptr;
}

window_record_t *manager_t::find(uint32_t id) const
{
    for (const auto& [uuid, window] : windows)
    {
        if (window->id() == id)
        {
            return window;
        }
    }

    return nullptr;
}
} // namespace pwm
