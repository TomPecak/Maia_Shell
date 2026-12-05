// pwm-probe: a minimal client of org_kde_plasma_window_management for the integration test.
//
//   pwm-probe [--version N]
//
// Binds the global (version N, default the newest offered), asks for every announced window and
// prints every event as one JSON object per line on stdout. Commands, one per line on stdin:
//
//   set_state <uuid> <flags> <state>    close <uuid>    move <uuid>    resize <uuid>
//   icon <uuid>       (get_icon; prints the number of bytes the compositor wrote)
//   stacking          (get_stacking_order)
//   unknown           (get_window_by_uuid for a uuid that does not exist)
//   show_desktop      (show_desktop request; must change nothing)
//   sync              (a roundtrip, then {"event":"synced"}: everything before it is handled)
//   quit

#include <algorithm>
#include <cerrno>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <map>
#include <poll.h>
#include <sstream>
#include <string>
#include <unistd.h>
#include <vector>
#include <wayland-client.h>

#include "plasma-window-management-client-protocol.h"

namespace
{
wl_display *display;
org_kde_plasma_window_management *manager;
uint32_t manager_name = 0;
uint32_t offered_version = 0;
uint32_t wanted_version = 0;
std::map<std::string, org_kde_plasma_window*> windows;
std::vector<std::string> stacking;

std::string json(const char *text)
{
    std::string out = "\"";
    for (const char *p = text ? text : ""; *p; ++p)
    {
        const unsigned char c = static_cast<unsigned char>(*p);
        if ((c == '"') || (c == '\\'))
        {
            out += '\\';
            out += char(c);
        } else if (c < 0x20)
        {
            char buffer[8];
            std::snprintf(buffer, sizeof(buffer), "\\u%04x", c);
            out += buffer;
        } else
        {
            out += char(c);
        }
    }

    return out + "\"";
}

void emit(const std::string& line)
{
    std::printf("%s\n", line.c_str());
    std::fflush(stdout);
}

const std::string& uuid_of(void *data)
{
    return *static_cast<std::string*>(data);
}

void window_event(void *data, const char *event, const std::string& fields = {})
{
    emit("{\"event\":\"" + std::string(event) + "\",\"uuid\":" + json(uuid_of(data).c_str()) + fields + "}");
}

// --- org_kde_plasma_window events ---

void title_changed(void *data, org_kde_plasma_window*, const char *title)
{
    window_event(data, "title", ",\"title\":" + json(title));
}

void app_id_changed(void *data, org_kde_plasma_window*, const char *app_id)
{
    window_event(data, "app_id", ",\"app_id\":" + json(app_id));
}

void state_changed(void *data, org_kde_plasma_window*, uint32_t flags)
{
    window_event(data, "state", ",\"flags\":" + std::to_string(flags));
}

void virtual_desktop_changed(void *data, org_kde_plasma_window*, int32_t)
{
    window_event(data, "virtual_desktop_changed");
}

void themed_icon_name_changed(void *data, org_kde_plasma_window*, const char *name)
{
    window_event(data, "themed_icon", ",\"name\":" + json(name));
}

void unmapped(void *data, org_kde_plasma_window *window)
{
    window_event(data, "unmapped");
    auto uuid = uuid_of(data);
    auto it = windows.find(uuid);
    if ((it != windows.end()) && (it->second == window))
    {
        windows.erase(it);
    }

    org_kde_plasma_window_destroy(window);
    delete static_cast<std::string*>(data);
}

void initial_state(void *data, org_kde_plasma_window*)
{
    window_event(data, "initial_state");
}

void parent_window(void *data, org_kde_plasma_window*, org_kde_plasma_window *parent)
{
    const std::string parent_uuid = parent ? uuid_of(org_kde_plasma_window_get_user_data(parent)) : "";
    window_event(data, "parent", ",\"parent\":" + json(parent_uuid.c_str()));
}

void geometry(void *data, org_kde_plasma_window*, int32_t, int32_t, uint32_t, uint32_t)
{
    window_event(data, "geometry");
}

void icon_changed(void *data, org_kde_plasma_window*)
{
    window_event(data, "icon_changed");
}

void pid_changed(void *data, org_kde_plasma_window*, uint32_t pid)
{
    window_event(data, "pid", ",\"pid\":" + std::to_string(pid));
}

void virtual_desktop_entered(void *data, org_kde_plasma_window*, const char*)
{
    window_event(data, "virtual_desktop_entered");
}

void virtual_desktop_left(void *data, org_kde_plasma_window*, const char*)
{
    window_event(data, "virtual_desktop_left");
}

void application_menu(void *data, org_kde_plasma_window*, const char*, const char*)
{
    window_event(data, "application_menu");
}

void activity_entered(void *data, org_kde_plasma_window*, const char*)
{
    window_event(data, "activity_entered");
}

void activity_left(void *data, org_kde_plasma_window*, const char*)
{
    window_event(data, "activity_left");
}

void resource_name_changed(void *data, org_kde_plasma_window*, const char *name)
{
    window_event(data, "resource_name", ",\"name\":" + json(name));
}

void client_geometry(void *data, org_kde_plasma_window*, int32_t, int32_t, uint32_t, uint32_t)
{
    window_event(data, "client_geometry");
}

void mapped(void *data, org_kde_plasma_window*)
{
    window_event(data, "mapped");
}

const org_kde_plasma_window_listener window_listener = {
    .title_changed = title_changed,
    .app_id_changed = app_id_changed,
    .state_changed  = state_changed,
    .virtual_desktop_changed  = virtual_desktop_changed,
    .themed_icon_name_changed = themed_icon_name_changed,
    .unmapped = unmapped,
    .initial_state = initial_state,
    .parent_window = parent_window,
    .geometry = geometry,
    .icon_changed = icon_changed,
    .pid_changed  = pid_changed,
    .virtual_desktop_entered = virtual_desktop_entered,
    .virtual_desktop_left = virtual_desktop_left,
    .application_menu = application_menu,
    .activity_entered = activity_entered,
    .activity_left = activity_left,
    .resource_name_changed = resource_name_changed,
    .client_geometry = client_geometry,
    .mapped = mapped,
};

void watch_window(const std::string& uuid)
{
    auto window = org_kde_plasma_window_management_get_window_by_uuid(manager, uuid.c_str());
    org_kde_plasma_window_add_listener(window, &window_listener, new std::string(uuid));
    if (uuid != "unknown-uuid")
    {
        windows[uuid] = window;
    }
}

// --- org_kde_plasma_window_management events ---

void show_desktop_changed(void*, org_kde_plasma_window_management*, uint32_t state)
{
    emit("{\"event\":\"show_desktop\",\"state\":" + std::to_string(state) + "}");
}

void window(void*, org_kde_plasma_window_management*, uint32_t id)
{
    emit("{\"event\":\"window_id\",\"id\":" + std::to_string(id) + "}");
}

void stacking_order_changed(void*, org_kde_plasma_window_management*, wl_array*)
{
    emit("{\"event\":\"stacking_order_changed\"}");
}

void stacking_order_uuid_changed(void*, org_kde_plasma_window_management*, const char *uuids)
{
    emit("{\"event\":\"stacking_order_uuid_changed\",\"uuids\":" + json(uuids) + "}");
}

void window_with_uuid(void*, org_kde_plasma_window_management*, uint32_t id, const char *uuid)
{
    emit("{\"event\":\"window\",\"id\":" + std::to_string(id) + ",\"uuid\":" + json(uuid) + "}");
    watch_window(uuid);
}

void stacking_order_changed_2(void*, org_kde_plasma_window_management*)
{
    emit("{\"event\":\"stacking_order_changed_2\"}");
}

const org_kde_plasma_window_management_listener manager_listener = {
    .show_desktop_changed = show_desktop_changed,
    .window = window,
    .stacking_order_changed = stacking_order_changed,
    .stacking_order_uuid_changed = stacking_order_uuid_changed,
    .window_with_uuid = window_with_uuid,
    .stacking_order_changed_2 = stacking_order_changed_2,
};

void stacking_window(void*, org_kde_plasma_stacking_order*, const char *uuid)
{
    stacking.push_back(uuid);
}

void stacking_done(void*, org_kde_plasma_stacking_order *order)
{
    std::string list = "[";
    for (size_t i = 0; i < stacking.size(); ++i)
    {
        list += (i ? "," : "") + json(stacking[i].c_str());
    }

    emit("{\"event\":\"stacking\",\"uuids\":" + list + "]}");
    stacking.clear();
    org_kde_plasma_stacking_order_destroy(order);
}

const org_kde_plasma_stacking_order_listener stacking_listener = {
    .window = stacking_window,
    .done = stacking_done,
};

// --- registry ---

void global(void*, wl_registry*, uint32_t name, const char *interface, uint32_t version)
{
    if (std::strcmp(interface, org_kde_plasma_window_management_interface.name) == 0)
    {
        manager_name = name;
        offered_version = version;
    }
}

void global_remove(void*, wl_registry*, uint32_t)
{}

const wl_registry_listener registry_listener = {.global = global, .global_remove = global_remove};

int read_icon(org_kde_plasma_window *window)
{
    int fds[2];
    if (pipe(fds) != 0)
    {
        return -1;
    }

    org_kde_plasma_window_get_icon(window, fds[1]);
    wl_display_roundtrip(display);
    close(fds[1]);
    int total = 0;
    char buffer[4096];
    pollfd p{fds[0], POLLIN, 0};
    while (poll(&p, 1, 2000) > 0)
    {
        const ssize_t n = read(fds[0], buffer, sizeof(buffer));
        if (n <= 0)
        {
            break;
        }

        total += int(n);
    }

    close(fds[0]);
    return total;
}

org_kde_plasma_window *window_of(const std::string& uuid)
{
    auto it = windows.find(uuid);
    if (it == windows.end())
    {
        emit("{\"event\":\"error\",\"message\":" + json(("no window " + uuid).c_str()) + "}");
        return nullptr;
    }

    return it->second;
}

bool run_command(const std::string& line)
{
    std::istringstream in(line);
    std::string command, uuid;
    in >> command;
    if (command == "quit")
    {
        return false;
    } else if (command == "sync")
    {
        wl_display_roundtrip(display);
        emit("{\"event\":\"synced\"}");
    } else if (command == "stacking")
    {
        auto order = org_kde_plasma_window_management_get_stacking_order(manager);
        org_kde_plasma_stacking_order_add_listener(order, &stacking_listener, nullptr);
    } else if (command == "unknown")
    {
        watch_window("unknown-uuid");
    } else if (command == "show_desktop")
    {
        org_kde_plasma_window_management_show_desktop(manager,
            ORG_KDE_PLASMA_WINDOW_MANAGEMENT_SHOW_DESKTOP_ENABLED);
    } else if (in >> uuid)
    {
        auto window = window_of(uuid);
        if (!window)
        {
            return true;
        }

        if (command == "set_state")
        {
            uint32_t flags = 0, state = 0;
            in >> flags >> state;
            org_kde_plasma_window_set_state(window, flags, state);
        } else if (command == "close")
        {
            org_kde_plasma_window_close(window);
        } else if (command == "move")
        {
            org_kde_plasma_window_request_move(window);
        } else if (command == "resize")
        {
            org_kde_plasma_window_request_resize(window);
        } else if (command == "icon")
        {
            const int bytes = read_icon(window);
            emit("{\"event\":\"icon\",\"uuid\":" + json(uuid.c_str()) + ",\"bytes\":" + std::to_string(bytes) + "}");
        }
    }

    wl_display_flush(display);
    return true;
}
} // namespace

int main(int argc, char **argv)
{
    for (int i = 1; i + 1 < argc; ++i)
    {
        if (std::strcmp(argv[i], "--version") == 0)
        {
            wanted_version = uint32_t(std::atoi(argv[i + 1]));
        }
    }

    display = wl_display_connect(nullptr);
    if (!display)
    {
        emit("{\"event\":\"error\",\"message\":\"no Wayland display\"}");
        return 1;
    }

    auto registry = wl_display_get_registry(display);
    wl_registry_add_listener(registry, &registry_listener, nullptr);
    wl_display_roundtrip(display);
    if (!manager_name)
    {
        emit("{\"event\":\"no_global\"}");
        return 2;
    }

    const uint32_t version = wanted_version ? std::min(wanted_version, offered_version) : offered_version;
    manager = static_cast<org_kde_plasma_window_management*>(
        wl_registry_bind(registry, manager_name, &org_kde_plasma_window_management_interface, version));
    org_kde_plasma_window_management_add_listener(manager, &manager_listener, nullptr);
    emit("{\"event\":\"bound\",\"version\":" + std::to_string(version) + ",\"offered\":" +
        std::to_string(offered_version) + "}");
    wl_display_roundtrip(display);
    wl_display_roundtrip(display);
    emit("{\"event\":\"ready\"}");

    std::string pending;
    while (true)
    {
        while (wl_display_prepare_read(display) != 0)
        {
            wl_display_dispatch_pending(display);
        }

        wl_display_flush(display);
        pollfd fds[2] = {{wl_display_get_fd(display), POLLIN, 0}, {STDIN_FILENO, POLLIN, 0}};
        if (poll(fds, 2, -1) < 0)
        {
            wl_display_cancel_read(display);
            if (errno == EINTR)
            {
                continue;
            }

            return 1;
        }

        if (fds[0].revents & POLLIN)
        {
            if (wl_display_read_events(display) != 0)
            {
                emit("{\"event\":\"disconnected\"}");
                return 3;
            }
        } else
        {
            wl_display_cancel_read(display);
        }

        if (fds[0].revents & (POLLHUP | POLLERR))
        {
            emit("{\"event\":\"disconnected\"}");
            return 3;
        }

        wl_display_dispatch_pending(display);
        if (fds[1].revents & (POLLIN | POLLHUP))
        {
            char buffer[1024];
            const ssize_t n = read(STDIN_FILENO, buffer, sizeof(buffer));
            if (n <= 0)
            {
                return 0;
            }

            pending.append(buffer, size_t(n));
            size_t end;
            while ((end = pending.find('\n')) != std::string::npos)
            {
                const std::string line = pending.substr(0, end);
                pending.erase(0, end + 1);
                if (!run_command(line))
                {
                    return 0;
                }
            }
        }

        if (wl_display_get_error(display))
        {
            emit("{\"event\":\"disconnected\"}");
            return 3;
        }
    }
}
