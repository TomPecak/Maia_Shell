# The Wayfire plugins of the "Maia (Wayfire)" session, built with Maia and installed under its
# prefix, not into Wayfire's own directory: the session points Wayfire at them
# (WAYFIRE_PLUGIN_PATH, WAYFIRE_PLUGIN_XML_PATH in session.toml), and they come before a copy
# installed system-wide.
#
#   aurorae/                   KDE's Aurorae window decorations (the frontends' themes), in place of
#                              Wayfire's "decoration"
#   plasma-window-management/  KDE's window list protocol, for maia-windows-service (the taskbars)
#
# Each is a meson project of its own (their README, tests, tools); CMake runs meson and ninja in
# the build directory, installs the plugin and its metadata, and runs their unit tests in ctest.
# Needs meson and wayfire-dev (wlroots, wf-config); without them the plugins are left out.

option(MAIA_WAYFIRE_PLUGINS "Build the Wayfire plugins of the Maia (Wayfire) session" ON)
if(NOT MAIA_WAYFIRE_PLUGINS)
    return()
endif()

find_program(MAIA_MESON meson)
find_program(MAIA_NINJA ninja)
find_package(PkgConfig QUIET)
if(PkgConfig_FOUND)
    pkg_check_modules(MAIA_WAYFIRE QUIET wayfire wlroots-0.19 wf-config librsvg-2.0)
endif()
if(NOT MAIA_MESON OR NOT MAIA_NINJA OR NOT MAIA_WAYFIRE_FOUND)
    message(WARNING "The Wayfire plugins are not built (they need meson, ninja, wayfire-dev and "
                    "librsvg2-dev): the Maia (Wayfire) session will lack them")
    return()
endif()

include(ExternalProject)

# Where the session finds them: <prefix>/lib/wayfire, <prefix>/share/wayfire/metadata
set(MAIA_WAYFIRE_PLUGIN_DIR "lib/wayfire")
set(MAIA_WAYFIRE_METADATA_DIR "${KDE_INSTALL_DATADIR}/wayfire/metadata")

function(maia_wayfire_plugin name)
    cmake_parse_arguments(ARG "" "" "OPTIONS" ${ARGN})
    set(source "${CMAKE_CURRENT_SOURCE_DIR}/${name}")
    set(build "${CMAKE_CURRENT_BINARY_DIR}/${name}")
    ExternalProject_Add(wayfire-${name}
        SOURCE_DIR "${source}"
        BINARY_DIR "${build}"
        CONFIGURE_COMMAND "${MAIA_MESON}" setup --reconfigure --buildtype=release -Dtests=true ${ARG_OPTIONS}
                          "${build}" "${source}"
        # ninja itself knows what changed: run every time
        BUILD_COMMAND "${MAIA_NINJA}" -C "${build}"
        BUILD_ALWAYS ON
        INSTALL_COMMAND ""
        BUILD_BYPRODUCTS "${build}/lib${name}.so"
        LOG_CONFIGURE ON
        LOG_OUTPUT_ON_FAILURE ON
    )
    install(FILES "${build}/lib${name}.so" DESTINATION "${MAIA_WAYFIRE_PLUGIN_DIR}")
    install(FILES "${source}/metadata/${name}.xml" DESTINATION "${MAIA_WAYFIRE_METADATA_DIR}")
    if(BUILD_TESTING)
        add_test(NAME maia-wayfire-${name} COMMAND "${MAIA_MESON}" test -C "${build}" --no-rebuild --print-errorlogs)
    endif()
endfunction()

maia_wayfire_plugin(aurorae OPTIONS -Dinstall_preview=false)
maia_wayfire_plugin(plasma-window-management)

# End to end, in a headless Wayfire with foot windows (their tests/integration/run.py): the
# decorations' buttons, dragging and resizing with Lumen's and XPLuna's themes; the window list and
# every action of the protocol. Never in the session they run from: no MAIA_* variable.
find_program(MAIA_WAYFIRE_PROGRAM wayfire)
find_program(MAIA_FOOT foot)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(BUILD_TESTING AND MAIA_WAYFIRE_PROGRAM AND MAIA_FOOT AND Python3_Interpreter_FOUND)
    set(clean_env env -u MAIA_SESSION_SOCKET -u MAIA_AUTOSTART_SOCKET -u MAIA_SESSION_TEST -u MAIA_PREFIX
                  -u MAIA_CONFIG_DIR -u MAIA_VERSION -u MAIA_COMPOSITOR)
    foreach(theme "Lumen/assets/decorations/Se7enAero" "XPLuna/assets/decorations/XBoomer")
        get_filename_component(theme_name "${theme}" NAME)
        add_test(NAME maia-wayfire-aurorae-${theme_name}
            COMMAND ${clean_env} AURORAE_BUILD=${CMAKE_CURRENT_BINARY_DIR}/aurorae
                    "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/aurorae/tests/integration/run.py"
                    --theme "${CMAKE_SOURCE_DIR}/Maia/frontends/${theme}")
    endforeach()
    add_test(NAME maia-wayfire-plasma-window-management-wayfire
        COMMAND ${clean_env} PWM_BUILD=${CMAKE_CURRENT_BINARY_DIR}/plasma-window-management
                "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/plasma-window-management/tests/integration/run.py")
    set_tests_properties(maia-wayfire-aurorae-Se7enAero maia-wayfire-aurorae-XBoomer
                         maia-wayfire-plasma-window-management-wayfire PROPERTIES RUN_SERIAL ON TIMEOUT 300)
endif()
