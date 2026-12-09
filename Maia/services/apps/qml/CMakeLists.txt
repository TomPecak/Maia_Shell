# QML module Maia.Apps: Apps (what opens a type, opening files and URLs, launching with the
# activation token of the click, the user's choice of a default), AppsModel (the applications, to
# choose from, to search), FavoritesModel (the user's favourites) and PinnedApps (the applications
# pinned to a taskbar, a dock or a start menu), over the AppService of the apps service. For the
# shells and the apps.
#
# No user interface. An installed QML module (cmake/MaiaQmlModule.cmake); Cap'n Proto
# (3rdparty/capnproto, static) runs in the connection's own thread.

include(MaiaCapnProto)
include(MaiaQmlModule)

find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Core Gui Qml)
find_package(KF6 ${REQUIRED_KF_VERSION} REQUIRED COMPONENTS WindowSystem)

qt_add_library(MaiaApps SHARED)
add_library(Maia::Apps ALIAS MaiaApps)

qt_add_qml_module(MaiaApps
    URI Maia.Apps
    VERSION 1.0
    OUTPUT_DIRECTORY ${MAIA_QML_BUILD_DIR}/Maia/Apps
    SOURCES
        ServiceLink.h ServiceLink.cpp
        AppsConnection.h AppsConnection.cpp
        AppCatalog.h AppCatalog.cpp
        Apps.h Apps.cpp
        AppsModel.h AppsModel.cpp
        FavoritesModel.h FavoritesModel.cpp
        PinnedApps.h PinnedApps.cpp
)

# C++ code of the contract (shared with the Rust service); also links Maia::CapnProto
maia_capnp_generate_cpp(MaiaApps
    SRC_PREFIX ${CMAKE_CURRENT_SOURCE_DIR}/../contract
    SCHEMAS ${CMAKE_CURRENT_SOURCE_DIR}/../contract/apps.capnp
)
target_include_directories(MaiaApps PUBLIC ${CMAKE_CURRENT_SOURCE_DIR})
# JsFunction.h: JavaScript callbacks through the connection's thread
target_include_directories(MaiaApps PUBLIC ${CMAKE_SOURCE_DIR}/Maia/services/shared/qml)
target_link_libraries(MaiaApps PUBLIC Qt6::Core Qt6::Gui Qt6::Qml PRIVATE KF6::WindowSystem)
# Cap'n Proto reports errors as exceptions (KDE settings turn them off by default)
kde_target_enable_exceptions(MaiaApps PRIVATE)

maia_install_qml_module(MaiaApps URI Maia.Apps)

if(BUILD_TESTING)
    # The module against the real service, with fake applications in a temporary directory
    find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Test)
    add_executable(tst_apps tests/tst_apps.cpp)
    target_link_libraries(tst_apps PRIVATE Maia::Apps Maia::CapnProto Qt6::Test Qt6::Qml)
    target_include_directories(tst_apps PRIVATE ${CMAKE_CURRENT_BINARY_DIR}/capnp)
    kde_target_enable_exceptions(tst_apps PRIVATE)
    get_target_property(apps_service maia-apps-service MAIA_CARGO_BINARY)
    # MAIA_VERSION_DIR: where the service keeps its settings (~/.config/maia/<version>/)
    target_compile_definitions(tst_apps PRIVATE MAIA_APPS_SERVICE="${apps_service}" MAIA_VERSION_DIR="${MAIA_VERSION}")
    add_dependencies(tst_apps maia-apps-service)
    add_test(NAME maia-apps-qml COMMAND tst_apps)
    set_tests_properties(maia-apps-qml PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
endif()
