#pragma once

// Who may use the protocol. It lets a client watch and control every window, so like KWin the
// plugin gives it only to the programs named in the configuration:
//
//   [plasma-window-management]
//   allowed_clients = maia-windows-service /opt/Maia/Maia_0.2.0/libexec/maia-windows-service
//   check_permissions = true
//
// An absolute path must be the client's executable; a bare name matches the executable's file
// name (convenient, but any program of that name passes). The executable is read once, when the
// client binds the global (/proc/<pid>/exe, which never blocks).

#include <string>
#include <sys/types.h>
#include <vector>

namespace pwm
{
struct access_policy
{
    bool check_permissions = true;
    std::vector<std::string> allowed;
};

// "a b  c" -> {"a", "b", "c"}
std::vector<std::string> split_words(const std::string& text);

// Whether a client whose executable is `executable` may use the protocol. An empty executable
// (unknown) is allowed only when the check is off.
bool allows(const access_policy& policy, const std::string& executable);

// The executable of a process, "" when it cannot be read. A program replaced on disk while it
// runs reads as "<path> (deleted)"; the suffix is removed, so a reinstall does not lock it out.
std::string executable_of(pid_t pid);
} // namespace pwm
