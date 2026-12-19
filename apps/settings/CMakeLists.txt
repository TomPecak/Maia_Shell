# Maia Settings (maia-settings): the system settings of Maia.
#
# Not a monolith: the program is a frame (navigation, search, sub-pages, dialogs, messages) and
# the pages are found at run time. Each page is a directory with metadata.json and its QML files
# (pages/<id>/, installed to <datadir>/maia-settings/pages/<id>/), built on the QML modules of the
# services (Maia.Network, ...) and on the components of the frame (Maia.SettingsKit). A page can
# also come from another package. See README.md.
#
# The desktop face uses the Lumen frontend's theme and components (import LumenFrontend).

cmake_minimum_required(VERSION 3.21)
project(MaiaSettings VERSION ${MAIA_VERSION} LANGUAGES CXX)

include(MaiaQmlModule)

find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Core Gui Qml Quick QuickControls2 Network)

qt_standard_project_setup(REQUIRES ${REQUIRED_QT_VERSION})

qt_add_executable(maia-settings src/main.cpp)

set_source_files_properties(qml/SettingsApp.qml PROPERTIES QT_QML_SINGLETON_TYPE TRUE)

qt_add_qml_module(maia-settings
    URI Maia.SettingsKit
    VERSION 1.0
    QML_FILES
        qml/Main.qml
        qml/SettingsApp.qml
        qml/SettingsPage.qml
        qml/NavigationPane.qml
        qml/PageHeader.qml
        qml/SettingsGroup.qml
        qml/SettingsCard.qml
        qml/StandardButton.qml
        qml/ComboField.qml
        qml/FormField.qml
        qml/ContentDialog.qml
        qml/InfoBar.qml
        qml/Toast.qml
        qml/SelectorBar.qml
        qml/EmptyState.qml
        qml/IconButton.qml
        qml/ToolTipArea.qml
    SOURCES
        src/SettingsPages.h src/SettingsPages.cpp
        src/SingleInstance.h src/SingleInstance.cpp
)

target_include_directories(maia-settings PRIVATE src)
# Maia::FrontendModules: the frontend module symlink, the same rule as the shell
target_link_libraries(maia-settings PRIVATE Qt6::Core Qt6::Gui Qt6::Qml Qt6::Quick Qt6::QuickControls2 Qt6::Network
    Maia::FrontendModules Maia::Paths)
maia_target_qml_import_dir(maia-settings)
target_compile_definitions(maia-settings PRIVATE
    MAIA_VERSION_STRING="${MAIA_VERSION}"
    MAIA_SETTINGS_PAGES_DIR="${KDE_INSTALL_FULL_DATADIR}/maia-settings/pages"
    MAIA_SETTINGS_BUILD_PAGES_DIR="${CMAKE_CURRENT_SOURCE_DIR}/pages"
    MAIA_FRONTENDS_DIR="${CMAKE_INSTALL_PREFIX}/frontends"
)
# The pages import these at run time
maia_target_qml_imports(maia-settings Maia.Network Maia.Power Maia.Notifications.Settings Maia.Apps Maia.Autostart Maia.Displays Maia.Audio)

install(TARGETS maia-settings ${KDE_INSTALL_TARGETS_DEFAULT_ARGS})
# The program by its full path: the prefix's bin/ is not in the session's PATH, and the entry is
# started by the apps service, xdg-open and other launchers, not only by the shell
configure_file(org.maia.settings.desktop.in ${CMAKE_CURRENT_BINARY_DIR}/org.maia.settings.desktop @ONLY)
install(FILES ${CMAKE_CURRENT_BINARY_DIR}/org.maia.settings.desktop DESTINATION ${KDE_INSTALL_APPDIR})

add_subdirectory(pages/network)
add_subdirectory(pages/power)
add_subdirectory(pages/notifications)
add_subdirectory(pages/defaultapps)
add_subdirectory(pages/autostart)
add_subdirectory(pages/displays)
add_subdirectory(pages/sound)

# The frame's components on their own (tests/components/tst_*.qml), offscreen, from the sources: Lumen's
# module through a link named after it, the services' modules in the build tree (never a running
# service: their sockets point nowhere)
if(BUILD_TESTING)
    find_program(MAIA_QMLTESTRUNNER qmltestrunner HINTS "${QT6_INSTALL_PREFIX}/${QT6_INSTALL_BINS}")
    if(MAIA_QMLTESTRUNNER)
        set(settings_test_imports "${CMAKE_CURRENT_BINARY_DIR}/test-imports")
        file(MAKE_DIRECTORY "${settings_test_imports}")
        file(CREATE_LINK "${CMAKE_SOURCE_DIR}/Maia/frontends/Lumen" "${settings_test_imports}/LumenFrontend" SYMBOLIC)
        add_test(NAME maia-settings-components
            COMMAND "${MAIA_QMLTESTRUNNER}" -import "${settings_test_imports}" -import "${MAIA_QML_BUILD_DIR}"
                    -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/components")
        set_tests_properties(maia-settings-components PROPERTIES ENVIRONMENT
            "QT_QPA_PLATFORM=offscreen;XDG_CONFIG_HOME=${CMAKE_CURRENT_BINARY_DIR}/test-config;MAIA_APPS_SOCKET=/nonexistent/apps.sock;MAIA_NETWORK_SOCKET=/nonexistent/network.sock;MAIA_POWER_SOCKET=/nonexistent/power.sock")

        # The pages (tests/pages/tst_*.qml) on the real services, from the sources: the frame's
        # module (compiled into the program) as links to its files with a qmldir of their own
        set(settings_kit "${settings_test_imports}/Maia/SettingsKit")
        file(MAKE_DIRECTORY "${settings_kit}")
        set(settings_kit_qmldir "module Maia.SettingsKit\n")
        file(GLOB settings_kit_files RELATIVE "${CMAKE_CURRENT_SOURCE_DIR}/qml" "${CMAKE_CURRENT_SOURCE_DIR}/qml/*.qml")
        foreach(file IN LISTS settings_kit_files)
            file(CREATE_LINK "${CMAKE_CURRENT_SOURCE_DIR}/qml/${file}" "${settings_kit}/${file}" SYMBOLIC)
            get_filename_component(type "${file}" NAME_WE)
            if(type STREQUAL "SettingsApp")
                string(APPEND settings_kit_qmldir "singleton ${type} 1.0 ${file}\n")
            else()
                string(APPEND settings_kit_qmldir "${type} 1.0 ${file}\n")
            endif()
        endforeach()
        file(WRITE "${settings_kit}/qmldir" "${settings_kit_qmldir}")
        get_target_property(apps_service maia-apps-service MAIA_CARGO_BINARY)
        get_target_property(session_service maia-session-service MAIA_CARGO_BINARY)
        get_target_property(displays_service maia-displays-service MAIA_CARGO_BINARY)
        get_target_property(audio_service maia-audio-service MAIA_CARGO_BINARY)
        get_target_property(fake_pulse_server maia-fake-pulse-server MAIA_CARGO_BINARY)
        add_test(NAME maia-settings-pages
            COMMAND "${CMAKE_CURRENT_SOURCE_DIR}/tests/with-apps-service.sh" "${apps_service}"
                    "${CMAKE_CURRENT_SOURCE_DIR}/tests/with-session-service.sh" "${session_service}"
                    "${CMAKE_CURRENT_SOURCE_DIR}/tests/with-displays-service.sh" "${displays_service}"
                    "${CMAKE_CURRENT_SOURCE_DIR}/tests/with-audio-service.sh" "${fake_pulse_server}" "${audio_service}"
                    "${MAIA_QMLTESTRUNNER}" -import "${settings_test_imports}" -import "${MAIA_QML_BUILD_DIR}"
                    -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/pages")
        set_tests_properties(maia-settings-pages PROPERTIES ENVIRONMENT
            "QT_QPA_PLATFORM=offscreen;QML_XHR_ALLOW_FILE_READ=1;XDG_CONFIG_HOME=${CMAKE_CURRENT_BINARY_DIR}/test-config;MAIA_NETWORK_SOCKET=/nonexistent/network.sock;MAIA_POWER_SOCKET=/nonexistent/power.sock")
    endif()
endif()
