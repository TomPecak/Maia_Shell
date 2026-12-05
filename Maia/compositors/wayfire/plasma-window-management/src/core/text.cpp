#include "text.hpp"

namespace pwm
{
std::string truncate_utf8(const std::string& text, size_t max_bytes)
{
    if (text.size() <= max_bytes)
    {
        return text;
    }

    size_t end = max_bytes;
    // Continuation bytes are 10xxxxxx: step back to the first byte of the cut character
    while ((end > 0) && ((static_cast<unsigned char>(text[end]) & 0xC0) == 0x80))
    {
        --end;
    }

    return text.substr(0, end);
}
} // namespace pwm
