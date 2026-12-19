# Maia Shell

## Overview

Maia Shell is a lightweight, modular graphical shell for Linux, built with C++ and QML. It features a unique split architecture, inspired by web technologies, separating the backend from the frontend. With Maia Shell, you can seamlessly switch between different frontend designs, such as Windows XP-inspired or GNOME-like layouts, all connected to a single, robust backend.

## 📱 Social Media

- **[Discord](https://discord.gg/ySdhVz9Fn)**
- **[YouTube](https://www.youtube.com/@MaiaShell)**

## Limitations

Maia Shell is an experimental proof-of-concept project. It supports basic functionality, including launching applications, managing a favorites list, session control (logout, reboot, shutdown), volume control, muting, and a functional taskbar. However, many features are not yet implemented, such as wallpaper settings, Wi-Fi and Bluetooth management. It currently supports only single-monitor setups and has been tested solely at FHD (1920x1080) resolution. This shell is ideal for enthusiasts who enjoy experimenting with early-stage software, but it is not a production-ready desktop environment.

## Maia Shell in action on YouTube

[![IMAGE ALT TEXT HERE](https://img.youtube.com/vi/UC_YpOu7KqA/0.jpg)](https://www.youtube.com/watch?v=UC_YpOu7KqA)


## System Requirements

Maia Shell v0.1.0 has been tested on Ubuntu 22.04, 24.04, 25.04, but it may work on other Linux distributions as well.

Starting with v0.2.0, Maia Shell runs only as a Wayland session on top of `kwin_wayland` from KDE Plasma 6 (developed on Ubuntu 26.04). The X11 session (`kwin_x11`) is no longer supported. Maia runs as a native Wayland client; X11-specific features (window types, panel struts, taskbar window list) are being ported to Wayland and may not work yet.

## Supported Platforms
| Maia Shell | OS | Qt | KDE Framework
| :--- | :---: | :--- |:---|
|0.1.0 | Ubuntu 22.04 24.04, 25.04 | 6.9.2 | 6.9.0

## Logger

Maia Shell includes a dedicated, network-based logging application. It operates on a client-server architecture: the Logger application acts as a server, and Maia Shell connects to it as a client upon startup to stream log data over the network. This setup is highly beneficial for debugging, especially when troubleshooting startup issues. 

The Logger application is cross-platform and can be compiled and run on Linux, Windows, and Android.

### Running the Bundled Logger (Linux)

The pre-compiled Linux version of the Logger is bundled with the Maia Shell installation packages. It is located at `/opt/Maia/Maia_X.Y.Z/bin/appLogger`. 

For your convenience, a startup script is provided in the same directory. You can launch it by running:

```bash
cd /opt/Maia/Maia_X.Y.Z/bin/
./run_logger.sh
```

### Building the Logger for Windows / Android

Running the Logger on a separate device (such as a Windows PC or an Android smartphone) can be very convenient for monitoring logs during development without cluttering your main workspace.

To compile and run the Logger on another platform:

1. Clone the Maia Shell repository.
2. **Crucial:** Checkout the Git tag that exactly matches your installed version of Maia Shell. *(The communication protocol between the client and server may change between versions, so version parity is required).*
3. Open the Logger project in Qt Creator. The project file is located at: `[Maia repository]/Maia/LoggerApp/CMakeLists.txt`.
4. Configure the project with the appropriate Qt version for your target platform.
5. Compile and run the application.

### Configuring Maia Shell (The Client)

Since the Logger acts as a server, you must configure Maia Shell with the target IP address and port to establish the connection. 

The application supports a specific port range: **50000 to 50009**. Providing 10 distinct channels is extremely useful during development. For instance, you can run your primary Maia Shell instance on one port, and simultaneously run a development instance (via Qt Creator and a nested `kwin_wayland`) on another. This ensures that log streams from different instances do not conflict.

To configure the connection, you need to set two environment variables: `MAIA_LOG_HOST` and `MAIA_LOG_PORT`. 

If you are running Maia Shell as your primary desktop environment, you can set these variables in the part of the session scripts both sessions share, `/opt/Maia/Maia_X.Y.Z/bin/maia-session-common.sh` (the session `.desktop` files `/usr/share/wayland-sessions/maia_X.Y.Z-kwin.desktop` and `maia_X.Y.Z-wayfire.desktop` only run `run_maia_kwin.sh` or `run_maia_wayfire.sh`, which include it).

**Example fragment of `maia-session-common.sh`:**

```bash
export MAIA_LOG_FILE="$HOME/maia_X.Y.Z_server.log"
export MAIA_LOG_PORT=50001
export MAIA_LOG_HOST=10.34.204.173
```

## Instalation

To install Maia Shell on Ubuntu, follow these steps:

1. **Install dependencies:**

```bash
sudo apt update
sudo apt install --no-install-recommends --no-install-suggests kwin-wayland xwayland
sudo apt install --no-install-recommends --no-install-suggests kwin-common
sudo apt install --no-install-recommends --no-install-suggests kwin-data
sudo apt install --no-install-recommends --no-install-suggests kwin-addons
sudo apt install kglobalacceld breeze libkf6kcmutils-bin
```
2. **Download and install:**
	* Download the latest release package from GitHub.
	* Unzip the package and navigate to the extracted directory.
	* Run the installation script:

```bash
chmod +x install_on_ubuntu.sh
sudo ./install_on_ubuntu.sh
```

3. **Start Maia Shell:**
	- Log out of your current session.
	- Select the "Maia X.Y.Z (KWin)" or "Maia X.Y.Z (Wayfire)" session from your login manager and log in.
	- Session logs are written to `~/maia_X.Y.Z_kwin_session.log` (or `~/maia_X.Y.Z_wayfire_session.log`) and `~/maia_X.Y.Z_server.log`.
	- Every Maia version keeps its settings in `~/.config/maia/X.Y.Z/` (`maia.conf` shared by the shell and Maia Settings, a file per process for the rest: `appMaiaServerrc`, `maia-appearance-service.json`, `maia-notifications-service.json`, and `wayfire.ini` for the Wayfire session, made from `/opt/Maia/Maia_X.Y.Z/etc/maia/wayfire.ini` on the first start); a new version starts with clean settings.
	- The Wayfire session needs the Wayfire plugins `aurorae` (window decorations) and `plasma-window-management` (the window list of the taskbars).
	
	
	
## Basic Architecture

<img src="doc/simple_architecture.jpeg" width="400" alt="Maia simplified architecture">

## Enviroment variables

**MAIA_FRONTENDS_PATH**=/opt/Maia/Maia_0.1.0/frontends/
**MAIA_LOG_PORT**=50001
**MAIA_LOG_HOST**=192.168.0.129


## Contribution

What comes next, ordered by what matters most to users: [ROADMAP.md](ROADMAP.md). Known problems
in depth: [TODO.md](TODO.md).

### Build Maia Shell 0.2.0 from sources

System requrements: Ubuntu 26.04, Maia Shell 0.2.0

1. Install dependencies
```bash
sudo apt update

sudo apt install -y git gitk

sudo apt install -y \
    build-essential \
    cmake \
    cmake-doc \
    cmake-format \
    elpa-cmake-mode \
    ninja-build \
    pkg-config \
    extra-cmake-modules

sudo apt install -y \
    qtcreator \
    qtcreator-data \
    qtcreator-doc


sudo apt install -y \
    qt6-base-dev \
    qt6-base-dev-tools \
    qt6-base-private-dev \
    qt6-base-examples \
    qt6-declarative-dev \
    qt6-declarative-examples \
    qt6-wayland-dev \
    qt6-scxml-dev \
    qt6-svg-dev \
    qt6-websockets-dev \
    qt6-quick3d-dev

sudo apt install -y \
    libkf6config-dev \
    libkf6kcmutils-dev \
    libkf6windowsystem-dev

# Layer-shell windows placed on a screen (Maia.Displays: ScreenPlacement)
sudo apt install -y liblayershellqtinterface-dev

# Sound (Maia/services/audio: libpulse, the PulseAudio client library; pipewire-pulse at run time)
sudo apt install -y libpulse-dev

sudo apt install -y \
    libwayland-dev \
    wayland-protocols \
    libxkbcommon-dev

sudo apt install -y \
    libxcb1-dev \
    libxcb-shape0-dev \
    libxcb-icccm4-dev

sudo apt install -y \
    kwin-wayland \
    xwayland

# Rust (Maia services, e.g. Maia/services/windows), 1.87 or newer
sudo apt install -y cargo rustc

# The Wayfire plugins of the Maia (Wayfire) session (Maia/compositors/wayfire); without them the
# build leaves the plugins out
sudo apt install -y meson ninja-build wayfire-dev libglm-dev librsvg2-dev libxml2-dev libpango1.0-dev
```

Cap'n Proto (C++) is built from `3rdparty/` together with Maia, it needs no installation
(see `3rdparty/README.md`).

```bash
cd Maia_Shell
mkdir build
cd build
cmake -G Ninja ..
cmake --build .
# The package: install_on_ubuntu.sh and Maia_0.2.0/ in ~/Maia_deploy
DESTDIR="$PWD/stage" cmake --install .
mkdir -p ~/Maia_deploy && cp -a stage/opt/Maia/. ~/Maia_deploy/
# Installed here (or copy ~/Maia_deploy to another Ubuntu and run it there)
sudo ~/Maia_deploy/install_on_ubuntu.sh
```

The install prefix is `/opt/Maia/Maia_0.2.0`, where Maia runs from: the programs keep paths under
it in themselves (their QML modules, the frontends, Maia Settings' pages, their desktop entries).
Never build with another prefix for a package (`~/Maia_deploy` was one: Maia found its files only
on the machine it was built on); put the package elsewhere with `DESTDIR`.


### Upgrade Qt version

1. Install new Qt version
2. Remove deploy dir: rm -r ~/Maia_deploy/
3. Open CMakeLists.txt (from top level repository dir) in Qt Creator
4. Configure project

<img src="doc/qtcreator_configure_maia_shell_qt_upgrade.png" width="400" alt="Configure project">

5. Setup Build & Run as following

<img src="doc/upgrade_qt_configure_build_settings.png" width="400" alt="Configure Build Settings">

Maia is developed inside a nested `kwin_wayland` window with its own D-Bus session bus, started by `Maia/DeployFiles/run_maia_nested_wayland.sh`:

```bash
# compositor + Maia from the build directory
Maia/DeployFiles/run_maia_nested_wayland.sh %{buildDir}/bin/appMaiaServer

# compositor only (e.g. to run or debug Maia from Qt Creator),
# connection variables are written to $XDG_RUNTIME_DIR/maia-nested-wayland.env
Maia/DeployFiles/run_maia_nested_wayland.sh --compositor-only
```

<img src="doc/upgrade_qt_configure_deploy_settings.png" width="400" alt="Configure Deploy Settings">

```bash
# copy DISPLAY, WAYLAND_DISPLAY and DBUS_SESSION_BUS_ADDRESS
# from $XDG_RUNTIME_DIR/maia-nested-wayland.env
DISPLAY=:1
WAYLAND_DISPLAY=wayland-maia-dev
DBUS_SESSION_BUS_ADDRESS=unix:path=/tmp/dbus-XXXXXXXXXX,guid=...
QT_QPA_PLATFORM=wayland
MAIA_LOG_PORT=50001
MAIA_LOG_HOST=127.0.0.1
MAIA_LOG_FILE=$HOME/maia.log
MAIA_FRONTENDS_PATH=%{sourceDir}/Maia/frontends
GTK_USE_PORTAL=0
```

//TODO update config image

<img src="doc/upgrade_qt_configure_run_settings.png" width="400" alt="Configure Run Settings">













