#pragma once

// One window as the protocol shows it: org_kde_plasma_window objects of the clients.
//
// The record keeps what was last sent (title, app id, state, ...) and sends a property to every
// object of the window only when it changed. Requests on the objects go to its controller (the
// Wayfire side). After unmap() the objects stay until their clients destroy them, but are inert.
//
// No Wayfire here: the Wayfire side (wayfire/tracker.cpp) feeds the record and implements the
// controller.

#include <cstdint>
#include <string>
#include <vector>

#include "core/state.hpp"

struct wl_client;
struct wl_resource;

namespace pwm
{
class manager_t;

// What a client may ask a window to do
class window_controller_t
{
  public:
    virtual ~window_controller_t() = default;

    virtual void set_state(const state_request& request) = 0;
    virtual void close() = 0;
    virtual void request_move() = 0;
    virtual void request_resize() = 0;
    // The taskbar entry of the window (for the minimize animation), relative to a panel surface
    virtual void set_minimized_geometry(wl_resource *panel, int32_t x, int32_t y, int32_t width,
        int32_t height) = 0;
    virtual void unset_minimized_geometry(wl_resource *panel) = 0;
    virtual void send_to_output(wl_resource *output) = 0;
};

class window_record_t
{
  public:
    // `id` is the deprecated numeric id of the protocol, `uuid` the one clients use
    window_record_t(manager_t& manager, window_controller_t& controller, uint32_t id, std::string uuid);
    // Unmaps the window (if not yet) and leaves the manager
    ~window_record_t();
    window_record_t(const window_record_t&) = delete;
    window_record_t& operator =(const window_record_t&) = delete;

    uint32_t id() const
    {
        return id_;
    }

    const std::string& uuid() const
    {
        return uuid_;
    }

    // The properties; each one is sent only when it differs from the last value
    void set_title(const std::string& title);
    void set_app_id(const std::string& app_id);
    // The process the window belongs to, set once before the window is announced
    void set_pid(uint32_t pid);
    // The X11 resource name (Xwayland windows only)
    void set_resource_name(const std::string& name);
    void set_state(uint32_t flags);
    // The window this one is a transient of, by uuid ("" for none)
    void set_parent(const std::string& parent_uuid);

    // A client asks for the window: a new org_kde_plasma_window object with the whole state
    void add_resource(wl_client *client, uint32_t version, uint32_t id);
    // A new object for a window that does not exist (anymore): initial state, then unmapped
    static void add_unmapped_resource(wl_client *client, uint32_t version, uint32_t id);

    // The window is gone: every object gets unmapped and becomes inert
    void unmap();

    struct resource_t;

  private:
    void send_initial_state(wl_resource *resource);
    void send_parent(wl_resource *resource);
    void remove(resource_t *resource);

    manager_t& manager;
    window_controller_t& controller;
    uint32_t id_;
    std::string uuid_;

    std::string title;
    std::string app_id;
    uint32_t pid = 0;
    std::string resource_name;
    uint32_t state = 0;
    std::string parent_uuid;
    bool unmapped = false;

    std::vector<resource_t*> resources;

    friend struct window_requests;
};
} // namespace pwm
