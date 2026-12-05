// The pure logic: state bits, set_state requests, the access policy, string truncation

#include <unistd.h>

#include "core/access.hpp"
#include "core/state.hpp"
#include "core/text.hpp"
#include "test.hpp"

using namespace pwm;

TEST_CASE(capabilities_of_a_plain_window)
{
    const uint32_t flags = to_flags({});
    CHECK(flags & flag::closeable);
    CHECK(flags & flag::minimizable);
    CHECK(flags & flag::maximizable);
    CHECK(flags & flag::fullscreenable);
    CHECK(flags & flag::movable);
    CHECK(flags & flag::resizable);
    // Nothing Wayfire cannot do
    CHECK(!(flags & flag::shadeable));
    CHECK(!(flags & flag::keep_below));
    CHECK(!(flags & flag::virtual_desktop_changeable));
    CHECK(!(flags & flag::skiptaskbar));
    // No state set
    CHECK(!(flags & (flag::active | flag::minimized | flag::maximized | flag::fullscreen |
        flag::keep_above | flag::on_all_desktops | flag::demands_attention)));
}

TEST_CASE(state_bits)
{
    window_state s;
    s.active = true;
    CHECK(to_flags(s) & flag::active);
    s = {};
    s.minimized = true;
    CHECK(to_flags(s) & flag::minimized);
    s = {};
    s.maximized = true;
    CHECK(to_flags(s) & flag::maximized);
    s = {};
    s.fullscreen = true;
    CHECK(to_flags(s) & flag::fullscreen);
    s = {};
    s.keep_above = true;
    CHECK(to_flags(s) & flag::keep_above);
    s = {};
    s.sticky = true;
    CHECK(to_flags(s) & flag::on_all_desktops);
    s = {};
    s.demands_attention = true;
    CHECK(to_flags(s) & flag::demands_attention);
}

TEST_CASE(fixed_size_window_is_not_resizable)
{
    window_state s;
    s.resizable = false;
    const uint32_t flags = to_flags(s);
    CHECK(!(flags & flag::resizable));
    CHECK(!(flags & flag::maximizable));
    CHECK(flags & flag::movable);
    CHECK(flags & flag::minimizable);
}

TEST_CASE(set_state_only_touches_the_named_flags)
{
    // Plasma's "minimize": flags = minimized, state = minimized
    auto r = parse_set_state(flag::minimized, flag::minimized);
    CHECK(r.minimized == true);
    CHECK(!r.active && !r.maximized && !r.fullscreen && !r.keep_above && !r.sticky);

    // "restore": flags = minimized, state = 0
    r = parse_set_state(flag::minimized, 0);
    CHECK(r.minimized == false);

    // A state bit outside `flags` is ignored
    r = parse_set_state(flag::active, flag::active | flag::maximized);
    CHECK(r.active == true);
    CHECK(!r.maximized);
}

TEST_CASE(set_state_several_flags)
{
    auto r = parse_set_state(flag::maximized | flag::keep_above | flag::on_all_desktops | flag::fullscreen,
        flag::keep_above | flag::on_all_desktops);
    CHECK(r.maximized == false);
    CHECK(r.fullscreen == false);
    CHECK(r.keep_above == true);
    CHECK(r.sticky == true);
    CHECK(!r.active && !r.minimized);
}

TEST_CASE(set_state_flags_wayfire_cannot_change)
{
    // keep below, shading, demands attention, capabilities: nothing to do
    auto r = parse_set_state(flag::keep_below | flag::shaded | flag::demands_attention | flag::closeable,
        flag::keep_below | flag::shaded | flag::demands_attention);
    CHECK(!r.active && !r.minimized && !r.maximized && !r.fullscreen && !r.keep_above && !r.sticky);
}

TEST_CASE(splitting_words)
{
    CHECK(split_words("").empty());
    CHECK(split_words("   ").empty());
    const auto words = split_words(" a  /b/c\td\n");
    CHECK(words.size() == 3);
    CHECK(words.size() == 3 && words[0] == "a" && words[1] == "/b/c" && words[2] == "d");
}

TEST_CASE(access_by_name_and_path)
{
    access_policy policy{true, {"maia-windows-service", "/opt/x/bin/taskbar"}};
    CHECK(allows(policy, "/usr/libexec/maia-windows-service"));
    CHECK(allows(policy, "/opt/Maia/Maia_0.2.0/libexec/maia-windows-service"));
    CHECK(allows(policy, "/opt/x/bin/taskbar"));
    // A path entry is the whole path, not a name
    CHECK(!allows(policy, "/usr/bin/taskbar"));
    CHECK(!allows(policy, "/usr/bin/foot"));
    // A name entry is the whole file name
    CHECK(!allows(policy, "/usr/bin/maia-windows-service-fake"));
    CHECK(!allows(policy, "/usr/bin/xmaia-windows-service"));
    // Unknown executable
    CHECK(!allows(policy, ""));
}

TEST_CASE(access_without_check)
{
    access_policy policy{false, {}};
    CHECK(allows(policy, "/usr/bin/anything"));
    CHECK(allows(policy, ""));
    CHECK(!allows(access_policy{true, {}}, "/usr/bin/anything"));
}

TEST_CASE(executable_of_this_process)
{
    const std::string self = executable_of(getpid());
    CHECK(!self.empty());
    CHECK(self.ends_with("/pwm-tests"));
    CHECK(executable_of(0).empty());
    CHECK(executable_of(-1).empty());
}

TEST_CASE(truncating_utf8)
{
    CHECK(truncate_utf8("hello", 10) == "hello");
    CHECK(truncate_utf8("hello", 5) == "hello");
    CHECK(truncate_utf8("hello", 3) == "hel");
    // "zażółć": ż ó ł ć are two bytes each; never cut inside one
    const std::string text = "za\xC5\xBC\xC3\xB3\xC5\x82\xC4\x87";
    CHECK(truncate_utf8(text, 3) == "za");
    CHECK(truncate_utf8(text, 4) == "za\xC5\xBC");
    CHECK(truncate_utf8(text, 5) == "za\xC5\xBC");
    // A four-byte character (emoji)
    const std::string emoji = "a\xF0\x9F\x98\x80";
    CHECK(truncate_utf8(emoji, 4) == "a");
    CHECK(truncate_utf8(emoji, 5) == emoji);
    CHECK(truncate_utf8(std::string(5000, 'x')).size() == max_string_bytes);
}
