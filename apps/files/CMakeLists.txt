# Maia Files (maia-files-app): the file manager of Maia.
#
# A program of its own, not a window of the shell: a big folder or a crash never holds up the
# shell, other programs open it (xdg-open of a folder, the desktop entry's inode/directory), and
# it is a window on the taskbar like any other. One process per session (src/SingleInstance):
# a second start opens a window in the running one.
#
# The desktop face is Lumen's File Explorer (qml/, QML module Maia.FilesApp compiled into the
# program), drawn with the Lumen frontend's theme and components (import LumenFrontend), on the
# data of Maia.Files (the files service) and Maia.Apps (the apps service). See README.md.

cmake_minimum_required(VERSION 3.21)
project(MaiaFiles VERSION ${MAIA_VERSION} LANGUAGES CXX)

include(MaiaQmlModule)

find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Core Gui Qml Quick QuickControls2 Network)
find_package(KF6 ${REQUIRED_KF_VERSION} REQUIRED COMPONENTS WindowSystem)

qt_standard_project_setup(REQUIRES ${REQUIRED_QT_VERSION})

qt_add_executable(maia-files-app src/main.cpp)

qt_add_qml_module(maia-files-app
    URI Maia.FilesApp
    VERSION 1.0
    QML_FILES
        qml/Main.qml
        qml/FileExplorerWindow.qml
        qml/ExplorerTab.qml
        qml/TabStrip.qml
        qml/NavigationBar.qml
        qml/CommandBar.qml
        qml/Sidebar.qml
        qml/FileView.qml
        qml/DetailsPane.qml
        qml/StatusBar.qml
        qml/ExplorerButton.qml
        qml/ExplorerToolTip.qml
        qml/LScrollBar.qml
        qml/WheelScroller.qml
        qml/ModalDialog.qml
        qml/DialogButton.qml
        qml/ConfirmDialog.qml
        qml/ConflictDialog.qml
        qml/OpenWithDialog.qml
        qml/FileIcon.qml
        qml/LabelDialog.qml
        qml/TextMenuArea.qml
        qml/FolderDrag.qml
    SOURCES
        src/Explorer.h src/Explorer.cpp
        src/ExplorerSettings.h src/ExplorerSettings.cpp
        src/BookmarkDrop.h src/BookmarkDrop.cpp
        src/SingleInstance.h src/SingleInstance.cpp
        src/IconProvider.h
)

target_include_directories(maia-files-app PRIVATE src)
# Maia::FrontendModules: the frontend module symlink, the same rule as the shell. Maia::Files: the
# Files singleton that Explorer reads its places and drives from
target_link_libraries(maia-files-app PRIVATE Qt6::Core Qt6::Gui Qt6::Qml Qt6::Quick Qt6::QuickControls2 Qt6::Network
    KF6::WindowSystem Maia::FrontendModules Maia::Paths Maia::Files)
maia_target_qml_import_dir(maia-files-app)
target_compile_definitions(maia-files-app PRIVATE
    MAIA_VERSION_STRING="${MAIA_VERSION}"
    MAIA_FRONTENDS_DIR="${CMAKE_INSTALL_PREFIX}/frontends"
)
maia_target_qml_imports(maia-files-app Maia.Files Maia.Apps)

install(TARGETS maia-files-app ${KDE_INSTALL_TARGETS_DEFAULT_ARGS})
# The program by its full path: the prefix's bin/ is not in the session's PATH, and the entry is
# started by the apps service, xdg-open and other launchers, not only by the shell
configure_file(org.maia.files.desktop.in ${CMAKE_CURRENT_BINARY_DIR}/org.maia.files.desktop @ONLY)
install(FILES ${CMAKE_CURRENT_BINARY_DIR}/org.maia.files.desktop DESTINATION ${KDE_INSTALL_APPDIR})

# The program's components on their own (tests/components/tst_*.qml), offscreen, from the sources
if(BUILD_TESTING)
    find_program(MAIA_QMLTESTRUNNER qmltestrunner HINTS "${QT6_INSTALL_PREFIX}/${QT6_INSTALL_BINS}")
    if(MAIA_QMLTESTRUNNER)
        add_test(NAME maia-files-app-components
            COMMAND "${MAIA_QMLTESTRUNNER}" -input "${CMAKE_CURRENT_SOURCE_DIR}/tests/components")
        set_tests_properties(maia-files-app-components PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endif()

    # What the program remembers between its runs (src/ExplorerSettings), on a file of the test's own
    find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Test)
    add_executable(tst_explorer_settings tests/tst_explorer_settings.cpp src/ExplorerSettings.h src/ExplorerSettings.cpp)
    target_include_directories(tst_explorer_settings PRIVATE src)
    target_link_libraries(tst_explorer_settings PRIVATE Qt6::Core Qt6::Qml Qt6::Test Maia::Paths)
    add_test(NAME maia-files-app-settings COMMAND tst_explorer_settings)
    set_tests_properties(maia-files-app-settings PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

    # What a drop on the Bookmarks does (src/BookmarkDrop), without the service
    add_executable(tst_bookmark_drop tests/tst_bookmark_drop.cpp src/BookmarkDrop.h src/BookmarkDrop.cpp)
    target_include_directories(tst_bookmark_drop PRIVATE src)
    target_link_libraries(tst_bookmark_drop PRIVATE Qt6::Core Qt6::Test)
    add_test(NAME maia-files-app-bookmark-drop COMMAND tst_bookmark_drop)
endif()
