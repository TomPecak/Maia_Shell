#pragma once

// For the shell process (appMaiaServer and its client processes): the part of Maia.Frontends it
// uses, without the contract's headers.

#include <QString>

namespace MaiaFrontends {

// The frontend of this shell (its MAIA_FRONTEND) is on screen: the session service is told
// (FrontendsConnection::reportShown)
void reportShown(const QString &frontend);

} // namespace MaiaFrontends
