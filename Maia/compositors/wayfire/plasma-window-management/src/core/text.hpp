#pragma once

#include <string>

namespace pwm
{
// A Wayland message is at most 4096 bytes and a longer one costs the client its connection, so
// strings from applications (titles can be anything) are cut to this many bytes
constexpr size_t max_string_bytes = 2048;

// `text` cut to at most `max_bytes` bytes, never inside a UTF-8 character
std::string truncate_utf8(const std::string& text, size_t max_bytes = max_string_bytes);
} // namespace pwm
