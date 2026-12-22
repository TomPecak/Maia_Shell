project(MaiaBackend VERSION ${MAIA_VERSION})

set(PROJECT_URI Maia.Backend)
#set(QML_IMPORT_PATH "${CMAKE_CURRENT_BINARY_DIR}")

include(GenerateExportHeader)
include(CMakePackageConfigHelpers)
include(ECMGenerateHeaders)
include(ECMFindQmlModule)
include(ECMQmlModule)
include(FindPkgConfig)
include(KDEInstallDirs)
include(KDECMakeSettings)

# Generate maia_version.h file with version #definitions, file will be generated in build directories
ecm_setup_version(${MAIA_VERSION}
    VARIABLE_PREFIX MAIA
    VERSION_HEADER "${CMAKE_CURRENT_SOURCE_DIR}/maia_version.h"
    PACKAGE_VERSION_FILE "${CMAKE_CURRENT_BINARY_DIR}/MaiaConfigVersion.cmake"
    SOVERSION ${PROJECT_VERSION_MAJOR})


find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED NO_MODULE COMPONENTS Core Gui Quick DBus Concurrent)
find_package(KF6 ${REQUIRED_KF_VERSION} REQUIRED COMPONENTS Config WindowSystem)

pkg_check_modules(XCB_SHAPE REQUIRED IMPORTED_TARGET xcb-shape)
pkg_check_modules(XCB_ICCCM REQUIRED IMPORTED_TARGET xcb-icccm)

qt_add_library(${PROJECT_NAME} STATIC)

# QmlGui adds the directory of the installed QML modules (Maia.Windows, ...) to its engine
include(MaiaQmlModule)
maia_target_qml_import_dir(${PROJECT_NAME})

# Generate cmake_config.h with CMAKE_INSTALL_PREFIX
configure_file(
    ${CMAKE_CURRENT_SOURCE_DIR}/cmake_config.h.in
    ${CMAKE_CURRENT_BINARY_DIR}/cmake_config.h
)

qt_add_qml_module(${PROJECT_NAME}
    URI ${PROJECT_URI}
    VERSION 1.0
    SOURCES
    Backend.hpp
    Backend.cpp

    SOURCES ShellIconTheme.hpp
    SOURCES ThemesModel.hpp
    SOURCES ThemesModel.cpp
    SOURCES helper/Process.hpp
    SOURCES helper/Process.cpp
    SOURCES private/Mask.hpp
    SOURCES private/Mask.cpp
    SOURCES MMaskedItem.hpp
    SOURCES MMaskedItem.cpp
    SOURCES MKdeColorScheme.hpp
    SOURCES MKdeColorScheme.cpp
    SOURCES MaskArea.hpp
    SOURCES MaskArea.cpp
    SOURCES private/MaskTracker.hpp
    SOURCES private/MaskTracker.cpp
    SOURCES private/MaskAlgorithm.hpp
    SOURCES private/MaskAlgorithm.cpp
    SOURCES private/WindowInputMask.hpp
    SOURCES private/WindowInputMask.cpp
    SOURCES server/Server.hpp
    SOURCES server/Server.cpp
    SOURCES private/ProxyWindowServer.cpp
    SOURCES private/ProxyWindowServer.hpp
    SOURCES server/X11WindowManagerService.hpp
    SOURCES server/X11WindowManagerService.cpp
    SOURCES MWindowManagerX11.hpp
    SOURCES MWindowManagerX11.cpp
    SOURCES server/QmlGui.hpp
    SOURCES server/QmlGui.cpp
    SOURCES server/FrontendLoader.hpp
    SOURCES server/FrontendLoader.cpp
    SOURCES client/private/ProxyWindowController.hpp
    SOURCES client/private/ProxyWindowController.cpp
    SOURCES MProxyWindow.hpp
    SOURCES MProxyWindow.cpp
    SOURCES FirstFrameReporter.hpp
    SOURCES FirstFrameReporter.cpp
    SOURCES cmake_config.h.in
    SOURCES MIconItem.hpp
    SOURCES MIconItem.cpp
    SOURCES IconThemeProvider.hpp
    SOURCES IconThemeProvider.cpp
    SOURCES MWindowBlur.hpp
    SOURCES MWindowBlur.cpp
    SOURCES
    SOURCES
    SOURCES server/LocaleSettingsService.hpp
    SOURCES server/LocaleSettingsService.cpp
)

# This ensures that cmake_config.h, which is generated in the build directory, will be seen by the compiler
target_include_directories(${PROJECT_NAME} PUBLIC ${CMAKE_CURRENT_BINARY_DIR})





#so that in the main application it would be possible to use headers, e.g., #include <Backend.hpp>
target_include_directories(${PROJECT_NAME} PUBLIC
    ${CMAKE_CURRENT_BINARY_DIR}
)

target_link_libraries(${PROJECT_NAME}
    PUBLIC Maia::FrontendModules  # QmlGui.hpp holds a FrontendModules
    PUBLIC Maia::Paths            # ~/.config/maia/<version>/
    PUBLIC Maia::Frontends        # FirstFrameReporter: the shell's frontend is on screen
    PRIVATE Qt6::Core
    PRIVATE Qt6::DBus
    PRIVATE Qt6::Gui
    PRIVATE Qt6::Quick
    PRIVATE Qt6::Concurrent
    PRIVATE KF6::ConfigCore
    PRIVATE KF6::WindowSystem

    PRIVATE PkgConfig::XCB_SHAPE
    PRIVATE PkgConfig::XCB_ICCCM
)


include(GNUInstallDirs)

install(TARGETS ${PROJECT_NAME}
    # Executable files (runtime) go to the /bin subdirectory
    RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR}
    # Libraries (.so, .dll) go to the /lib subdirectory
    LIBRARY DESTINATION ${CMAKE_INSTALL_LIBDIR}
    # Files for the archiver/linker go to the /lib subdirectory
    ARCHIVE DESTINATION ${CMAKE_INSTALL_LIBDIR}
)

#install(TARGETS ${PROJECT_NAME} ${KDE_INSTALL_TARGETS_DEFAULT_ARGS})
#install(DIRECTORY assets/wallpapers/ DESTINATION ${KDE_INSTALL_WALLPAPERDIR}/Cask)
