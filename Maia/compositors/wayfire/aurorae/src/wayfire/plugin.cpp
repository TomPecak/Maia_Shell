// Wayfire plugin "aurorae": window decorations from KDE Aurorae SVG themes.
// A drop-in replacement for Wayfire's own "decoration" plugin; which windows
// get decorated is decided exactly the same way.

#include "decorator.hpp"

#include "core/kde-settings.hpp"

#include <wayfire/core.hpp>
#include <wayfire/matcher.hpp>
#include <wayfire/output.hpp>
#include <wayfire/plugin.hpp>
#include <wayfire/signal-definitions.hpp>
#include <wayfire/toplevel-view.hpp>
#include <wayfire/toplevel.hpp>
#include <wayfire/txn/transaction-manager.hpp>
#include <wayfire/util/log.hpp>
#include <wayfire/workarea.hpp>

#include <sstream>

namespace aurorae::plugin
{
class AuroraePlugin : public wf::plugin_interface_t
{
    wf::option_wrapper_t<std::string> opt_theme{"aurorae/theme"};
    wf::option_wrapper_t<std::string> opt_border_size{"aurorae/border_size"};
    wf::option_wrapper_t<std::string> opt_button_size{"aurorae/button_size"};
    wf::option_wrapper_t<std::string> opt_buttons_left{"aurorae/buttons_left"};
    wf::option_wrapper_t<std::string> opt_buttons_right{"aurorae/buttons_right"};
    wf::option_wrapper_t<std::string> opt_font{"aurorae/font"};
    wf::option_wrapper_t<bool> opt_text_shadow{"aurorae/legacy_text_shadow"};
    wf::option_wrapper_t<int> opt_resize_border{"aurorae/extended_resize_border"};
    wf::view_matcher_t ignore_views{"aurorae/ignore_views"};
    wf::view_matcher_t forced_views{"aurorae/forced_views"};

    std::shared_ptr<const Context> ctx;
    std::shared_ptr<AppIcons> icons = std::make_shared<AppIcons>();

    // Margins must be part of the transaction that maps or changes a toplevel.
    wf::signal::connection_t<wf::txn::new_transaction_signal> on_new_tx = [this] (wf::txn::new_transaction_signal *ev)
    {
        for (const auto& object : ev->tx->get_objects())
        {
            auto toplevel = std::dynamic_pointer_cast<wf::toplevel_t>(object);
            if (!toplevel)
            {
                continue;
            }

            if (auto deco = toplevel->get_data<Decorator>())
            {
                toplevel->pending().margins = deco->margins(toplevel->pending());
                continue;
            }

            // Not decorated yet: only interesting if this transaction maps it.
            if (toplevel->current().mapped || !toplevel->pending().mapped)
            {
                continue;
            }

            auto view = wf::find_view_for_toplevel(toplevel);
            if (view && should_decorate(view))
            {
                decorate(view);
            }
        }
    };

    wf::signal::connection_t<wf::view_decoration_state_updated_signal> on_decoration_state = [this] (wf::view_decoration_state_updated_signal *ev)
    {
        refresh(ev->view);
    };

    // Window rules may match on maximized/floating state.
    wf::signal::connection_t<wf::view_tiled_signal> on_tiled = [this] (wf::view_tiled_signal *ev)
    {
        refresh(ev->view);
    };

  public:
    void init() override
    {
        warn_about_decoration_plugin();
        if (!reload_context())
        {
            return;
        }

        for (auto *option : std::initializer_list<wf::option_wrapper_t<std::string>*>{
            &opt_theme, &opt_border_size, &opt_button_size, &opt_buttons_left, &opt_buttons_right, &opt_font})
        {
            option->set_callback([this] { reconfigure(); });
        }

        opt_text_shadow.set_callback([this] { reconfigure(); });
        opt_resize_border.set_callback([this] { reconfigure(); });

        wf::get_core().tx_manager->connect(&on_new_tx);
        wf::get_core().connect(&on_decoration_state);
        wf::get_core().connect(&on_tiled);

        for (auto& view : wf::get_core().get_all_views())
        {
            refresh(view);
        }
    }

    void fini() override
    {
        for (auto& view : wf::get_core().get_all_views())
        {
            if (auto toplevel = wf::toplevel_cast(view); toplevel && is_decorated(toplevel))
            {
                undecorate(toplevel);
                wf::get_core().tx_manager->schedule_object(toplevel->toplevel());
            }
        }
    }

  private:
    void warn_about_decoration_plugin()
    {
        const std::string plugins = wf::option_wrapper_t<std::string>{"core/plugins"};
        std::istringstream words(plugins);
        for (std::string word; words >> word;)
        {
            if (word == "decoration")
            {
                LOGW("aurorae: the 'decoration' plugin is enabled too; windows will get two decorations. "
                     "Remove 'decoration' from core/plugins.");
            }
        }
    }

    Settings read_settings() const
    {
        Settings s;
        if (auto size = parse_border_size(std::string(opt_border_size)))
        {
            s.border_size = *size;
        } else
        {
            LOGW("aurorae: unknown border_size '", std::string(opt_border_size), "', using normal");
        }

        if (auto factor = parse_button_size(std::string(opt_button_size)))
        {
            s.button_size_factor = *factor;
        } else
        {
            LOGW("aurorae: unknown button_size '", std::string(opt_button_size), "', using normal");
        }

        s.buttons_left  = parse_button_layout(std::string(opt_buttons_left));
        s.buttons_right = parse_button_layout(std::string(opt_buttons_right));

        const std::string font = opt_font;
        s.font = !font.empty() ? font : kde::titlebar_font().value_or("Noto Sans 10");
        s.legacy_text_shadow     = opt_text_shadow;
        s.extended_resize_border = std::max(0, int(opt_resize_border));
        return s;
    }

    std::string theme_name() const
    {
        const std::string configured = opt_theme;
        if (!configured.empty())
        {
            return configured;
        }

        // Default: the Aurorae theme KWin uses, else any installed one.
        if (auto kde = kde::aurorae_theme(); kde && theme_locator::find(*kde))
        {
            return *kde;
        }

        auto installed = theme_locator::list();
        return installed.empty() ? std::string{} : installed.front();
    }

    // Loads the theme and settings. Keeps the previous ones on failure.
    bool reload_context()
    {
        const std::string name = theme_name();
        std::string error;
        auto theme = name.empty() ? nullptr : Theme::load(name, &error);
        if (!theme)
        {
            LOGE("aurorae: ", name.empty() ? std::string("no Aurorae theme installed") : error);
            return ctx != nullptr;
        }

        LOGI("aurorae: using theme '", theme->name(), "' from ", theme->directory());
        auto context = std::make_shared<Context>();
        context->theme    = std::move(theme);
        context->settings = read_settings();
        context->icons    = icons;
        ctx = std::move(context);
        return true;
    }

    // New theme or settings: margins change, so redecorate every window.
    void reconfigure()
    {
        const bool had_context = ctx != nullptr;
        std::vector<wayfire_toplevel_view> decorated;
        for (auto& view : wf::get_core().get_all_views())
        {
            if (auto toplevel = wf::toplevel_cast(view); toplevel && is_decorated(toplevel))
            {
                decorated.push_back(toplevel);
                undecorate(toplevel);
            }
        }

        if (!reload_context() && !had_context)
        {
            return;
        }

        for (auto& view : decorated)
        {
            decorate(view);
            wf::get_core().tx_manager->schedule_object(view->toplevel());
        }
    }

    bool should_decorate(wayfire_toplevel_view view)
    {
        return ctx && !ignore_views.matches(view) &&
               (forced_views.matches(view) || view->should_be_decorated());
    }

    bool is_decorated(wayfire_toplevel_view view)
    {
        return view->toplevel()->has_data<Decorator>();
    }

    void decorate(wayfire_toplevel_view view)
    {
        auto toplevel = view->toplevel();
        toplevel->store_data(std::make_unique<Decorator>(view, ctx));

        // Keep the client size: the window grows by the new borders.
        auto& pending = toplevel->pending();
        pending.margins = toplevel->get_data<Decorator>()->margins(pending);
        if (!pending.fullscreen && !pending.tiled_edges)
        {
            pending.geometry = wf::expand_geometry_by_margins(pending.geometry, pending.margins);
            if (view->get_output())
            {
                pending.geometry = wf::clamp(pending.geometry, view->get_output()->workarea->get_workarea());
            }
        }
    }

    void undecorate(wayfire_toplevel_view view)
    {
        view->toplevel()->erase_data<Decorator>();
        auto& pending = view->toplevel()->pending();
        if (!pending.fullscreen && !pending.tiled_edges)
        {
            pending.geometry = wf::shrink_geometry_by_margins(pending.geometry, pending.margins);
        }

        pending.margins = {0, 0, 0, 0};
    }

    void refresh(wayfire_view view)
    {
        auto toplevel = wf::toplevel_cast(view);
        if (!toplevel)
        {
            return;
        }

        const bool wanted = should_decorate(toplevel);
        if (wanted == is_decorated(toplevel))
        {
            return;
        }

        if (wanted)
        {
            decorate(toplevel);
        } else
        {
            undecorate(toplevel);
        }

        wf::get_core().tx_manager->schedule_object(toplevel->toplevel());
    }
};
} // namespace aurorae::plugin

DECLARE_WAYFIRE_PLUGIN(aurorae::plugin::AuroraePlugin);
