cmake_minimum_required(VERSION 3.16)

# --- Definicja projektu ---
set(MAIA_VERSION 0.2.0)
project(Maia VERSION ${MAIA_VERSION} LANGUAGES CXX)

# --- Ustawienia C++ ---
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# --- Ustawienia wersji wymaganych pakietów ---
set(QT_MAJOR_VERSION 6)
set(REQUIRED_QT_VERSION 6.10)
set(REQUIRED_KF_VERSION 6.24.0)
set(REQUIRED_PULSEAUDIOQT_VERSION 1.6.0)

# ==============================================================================
# 1. ŁADOWANIE EXTRA CMAKE MODULES (ECM)
# To musi być zrobione jak najwcześniej, żeby mieć dostęp do modułów KDE.
# ==============================================================================
find_package(ECM ${REQUIRED_KF_VERSION} REQUIRED NO_MODULE)
set(CMAKE_MODULE_PATH ${ECM_MODULE_PATH} ${CMAKE_SOURCE_DIR}/cmake ${CMAKE_MODULE_PATH})

# ==============================================================================
# 2. STANDARDOWE USTAWIENIA KDE (To naprawia ostrzeżenia)
# Ładujemy KDEInstallDirs PRZED jakimkolwiek find_package(Qt6 ...) w podkatalogach.
# ==============================================================================
include(KDEInstallDirs)
include(KDECMakeSettings)
include(KDECompilerSettings NO_POLICY_SCOPE)
include(FeatureSummary)
include(ECMSetupVersion)
include(ECMSourceVersionControl)

# --- Where Maia runs from: /opt/Maia/Maia_<version> ---
# The programs keep paths under the prefix in themselves (their QML modules, the frontends, the
# pages of Maia Settings, the Exec= of their desktop entries), so the prefix is the place Maia is
# installed to on every machine, not the folder a package is put together in. A package is
# installed elsewhere with DESTDIR: DESTDIR=$HOME/Maia_deploy-stage cmake --install . puts it in
# <DESTDIR>/opt/Maia/ (install_on_ubuntu.sh and Maia_<version>/), which can be copied to any
# Ubuntu and installed there. Set after KDEInstallDirs, which would choose /usr/local.
if (CMAKE_INSTALL_PREFIX_INITIALIZED_TO_DEFAULT)
    set(CMAKE_INSTALL_PREFIX "/opt/Maia/Maia_${PROJECT_VERSION}" CACHE PATH "Install path" FORCE)
endif()

# ==============================================================================
# 3. KONTROLA WERSJI (GIT)
# Zmieniono 'add_definitions' na nowocześniejsze 'add_compile_definitions'
# ==============================================================================
if(${ECM_SOURCE_UNDER_VERSION_CONTROL})
    execute_process(COMMAND git rev-parse --abbrev-ref HEAD
        WORKING_DIRECTORY ${CMAKE_SOURCE_DIR}
        OUTPUT_VARIABLE GIT_BRANCH
        OUTPUT_STRIP_TRAILING_WHITESPACE)

    execute_process(COMMAND git log -1 --format=%h
        WORKING_DIRECTORY ${CMAKE_SOURCE_DIR}
        OUTPUT_VARIABLE GIT_COMMIT_HASH
        OUTPUT_STRIP_TRAILING_WHITESPACE)

    add_compile_definitions(GIT_COMMIT_HASH="${GIT_COMMIT_HASH}" GIT_BRANCH="${GIT_BRANCH}")
else()
    add_compile_definitions(GIT_COMMIT_HASH="${MAIA_VERSION}" GIT_BRANCH="Stable")
endif()

# ==============================================================================
# 4. DODAWANIE PODKATALOGÓW Z KODEM
# Wewnątrz tych folderów powinieneś teraz używać normalnie find_package(KF6... REQUIRED)
# ==============================================================================
# external dependencies built with Maia (3rdparty/README.md), before everything that uses them
add_subdirectory(3rdparty)

# libraries
add_subdirectory(Maia/Paths)
add_subdirectory(Maia/FrontendModules)
add_subdirectory(Maia/BackendLib)
add_subdirectory(Maia/ClientLib)
add_subdirectory(Maia/UILib)

# services: processes with a Cap'n Proto contract and a QML module for their clients
add_subdirectory(Maia/services/windows)
add_subdirectory(Maia/services/network)
add_subdirectory(Maia/services/appearance)
add_subdirectory(Maia/services/session)
add_subdirectory(Maia/services/notifications)
add_subdirectory(Maia/services/power)
add_subdirectory(Maia/services/displays)
add_subdirectory(Maia/services/audio)
add_subdirectory(Maia/services/tray)
add_subdirectory(Maia/services/files)
add_subdirectory(Maia/services/apps)
add_subdirectory(Maia/modules/sounds)
add_subdirectory(Maia/modules/crossprocessstate)



# logger & server applications
add_subdirectory(Maia/LoggerApp)
add_subdirectory(Maia/MaiaServerApp)

# scripts that will be copied while deploy
add_subdirectory(Maia/DeployFiles)
# the Wayfire plugins of the Maia (Wayfire) session
add_subdirectory(Maia/compositors/wayfire)

# FRONTENDS
add_subdirectory("Maia/frontends/Ubuntu 24.04/")
add_subdirectory(Maia/frontends/XPLuna)
add_subdirectory(Maia/frontends/Maia)
add_subdirectory(Maia/frontends/Lumen)
add_subdirectory(Maia/frontends/Experimental)
add_subdirectory(Maia/frontends/Console)
add_subdirectory(Maia/frontends/Watch)

# APPS
add_subdirectory(apps/)

# ==============================================================================
# 5. DOKUMENTACJA I PODSUMOWANIE
# ==============================================================================
add_custom_target(Documentation)
target_sources(Documentation PRIVATE README.md)

# Wypisuje ładną tabelkę na końcu konfiguracji co znaleziono, a czego brakuje
feature_summary(WHAT ALL INCLUDE_QUIET_PACKAGES FATAL_ON_MISSING_REQUIRED_PACKAGES)
