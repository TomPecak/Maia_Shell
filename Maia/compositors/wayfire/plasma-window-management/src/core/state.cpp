#include "state.hpp"

namespace pwm
{
uint32_t to_flags(const window_state& state)
{
    uint32_t flags = flag::closeable | flag::minimizable | flag::fullscreenable | flag::movable;
    if (state.resizable)
    {
        flags |= flag::maximizable | flag::resizable;
    }

    if (state.active)
    {
        flags |= flag::active;
    }

    if (state.minimized)
    {
        flags |= flag::minimized;
    }

    if (state.maximized)
    {
        flags |= flag::maximized;
    }

    if (state.fullscreen)
    {
        flags |= flag::fullscreen;
    }

    if (state.keep_above)
    {
        flags |= flag::keep_above;
    }

    if (state.sticky)
    {
        flags |= flag::on_all_desktops;
    }

    if (state.demands_attention)
    {
        flags |= flag::demands_attention;
    }

    return flags;
}

state_request parse_set_state(uint32_t flags, uint32_t state)
{
    auto value = [&] (uint32_t bit) -> std::optional<bool>
    {
        if (!(flags & bit))
        {
            return std::nullopt;
        }

        return (state & bit) != 0;
    };

    state_request request;
    request.active     = value(flag::active);
    request.minimized  = value(flag::minimized);
    request.maximized  = value(flag::maximized);
    request.fullscreen = value(flag::fullscreen);
    request.keep_above = value(flag::keep_above);
    request.sticky     = value(flag::on_all_desktops);
    return request;
}
} // namespace pwm
