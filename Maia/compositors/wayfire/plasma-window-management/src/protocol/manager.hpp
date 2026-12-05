#pragma once

// The global org_kde_plasma_window_management and the windows it announces.
//
// Clients bind the global; the access policy decides once, at bind, whether a client gets the
// windows (allowed) or an object that never announces any (denied, so a client that binds every
// global, like wayland-info, keeps working).
//
// Windows are tracked only while an allowed client is bound: the first one starts the tracking
// (hooks.start_tracking), the last one to go stops it. Without such a client the plugin does
// nothing at all.

#include <cstdint>
#include <functional>
#include <map>
#include <string>
#include <vector>

#include "core/access.hpp"

struct wl_client;
struct wl_display;
struct wl_global;
struct wl_resource;

namespace pwm
{
class window_record_t;

// The newest version this implementation handles. 17 is the oldest the protocol now asks for;
// the events of 18+ (client geometry, mapped) are not sent.
constexpr uint32_t manager_version = 17;

class manager_t
{
  public:
    struct hooks_t
    {
        // The first allowed client came: create a record for every window and announce() it
        std::function<void()> start_tracking;
        // The last allowed client left: destroy every record
        std::function<void()> stop_tracking;
        // The uuids of the windows from the bottom to the top of the stack
        std::function<std::vector<std::string>()> stacking_order;
        // Read at every bind (the configuration can change while Wayfire runs)
        std::function<access_policy()> policy;
    };

    manager_t(wl_display *display, hooks_t hooks);
    ~manager_t();
    manager_t(const manager_t&) = delete;
    manager_t& operator =(const manager_t&) = delete;

    // Whether the windows are tracked (an allowed client is bound)
    bool tracking() const
    {
        return allowed_clients > 0;
    }

    // A record is complete (title, app id, pid set): tell the allowed clients about it
    void announce(window_record_t& window);
    // Called by a record when it is destroyed
    void forget(window_record_t& window);

    window_record_t *find(const std::string& uuid) const;
    window_record_t *find(uint32_t id) const;

    struct resource_t;

  private:
    static void bind(wl_client *client, void *data, uint32_t version, uint32_t id);
    void remove(resource_t *resource);
    void send_window(resource_t *resource, const window_record_t& window);
    void send_stacking_order_uuids(resource_t *resource);

    hooks_t hooks;
    wl_global *global = nullptr;
    std::vector<resource_t*> resources;
    int allowed_clients = 0;
    std::map<std::string, window_record_t*> windows;

    friend struct manager_requests;
};
} // namespace pwm
