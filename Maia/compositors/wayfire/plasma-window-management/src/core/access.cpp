#include "access.hpp"

#include <climits>
#include <string_view>
#include <unistd.h>

namespace pwm
{
std::vector<std::string> split_words(const std::string& text)
{
    std::vector<std::string> words;
    std::string word;
    for (char c : text)
    {
        if ((c == ' ') || (c == '\t') || (c == '\n'))
        {
            if (!word.empty())
            {
                words.push_back(std::move(word));
                word.clear();
            }
        } else
        {
            word += c;
        }
    }

    if (!word.empty())
    {
        words.push_back(std::move(word));
    }

    return words;
}

bool allows(const access_policy& policy, const std::string& executable)
{
    if (!policy.check_permissions)
    {
        return true;
    }

    if (executable.empty())
    {
        return false;
    }

    const auto slash = executable.rfind('/');
    const std::string_view file_name = (slash == std::string::npos) ?
        std::string_view(executable) : std::string_view(executable).substr(slash + 1);
    for (const auto& entry : policy.allowed)
    {
        if (entry.empty())
        {
            continue;
        }

        if (entry.front() == '/')
        {
            if (entry == executable)
            {
                return true;
            }
        } else if (entry == file_name)
        {
            return true;
        }
    }

    return false;
}

std::string executable_of(pid_t pid)
{
    if (pid <= 0)
    {
        return {};
    }

    const std::string link = "/proc/" + std::to_string(pid) + "/exe";
    char buffer[PATH_MAX];
    const ssize_t length = readlink(link.c_str(), buffer, sizeof(buffer));
    if ((length <= 0) || (length >= ssize_t(sizeof(buffer))))
    {
        return {};
    }

    std::string path(buffer, size_t(length));
    constexpr std::string_view deleted = " (deleted)";
    if ((path.size() > deleted.size()) && path.ends_with(deleted))
    {
        path.resize(path.size() - deleted.size());
    }

    return path;
}
} // namespace pwm
