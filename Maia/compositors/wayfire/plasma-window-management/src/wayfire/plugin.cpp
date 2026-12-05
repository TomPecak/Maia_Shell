// plasma-window-management: KDE's window list protocol (org_kde_plasma_window_management) in
// Wayfire, so that a task manager written for KWin (Plasma's, Maia's maia-windows-service) works
// unchanged. See README.md and ARCHITECTURE.md.

#include <memory>
#include <wayfire/core.hpp>
#include <wayfire/option-wrapper.hpp>
#include <wayfire/plugin.hpp>

#include "protocol/manager.hpp"
#include "wayfire/tracker.hpp"

namespace
{
class plasma_window_management_plugin : public wf::plugin_interface_t
{
  public:
    void init() override
    {
        manager = std::make_unique<pwm::manager_t>(wf::get_core().display, pwm::manager_t::hooks_t{
            .start_tracking = [this] { tracker->start(); },
            .stop_tracking  = [this] { tracker->stop(); },
            .stacking_order = [this] { return tracker->stacking_order(); },
            .policy = [this]
            {
                return pwm::access_policy{
                    .check_permissions = check_permissions,
                    .allowed = pwm::split_words(allowed_clients),
                };
            },
        });
        tracker = std::make_unique<pwm::tracker_t>(*manager);
    }

    void fini() override
    {
        // The manager first: it stops the tracker while both exist
        manager.reset();
        tracker.reset();
    }

    // A global cannot be removed safely while clients may still bind it
    bool is_unloadable() override
    {
        return false;
    }

  private:
    wf::option_wrapper_t<bool> check_permissions{"plasma-window-management/check_permissions"};
    wf::option_wrapper_t<std::string> allowed_clients{"plasma-window-management/allowed_clients"};

    std::unique_ptr<pwm::manager_t> manager;
    std::unique_ptr<pwm::tracker_t> tracker;
};
} // namespace

DECLARE_WAYFIRE_PLUGIN(plasma_window_management_plugin);
