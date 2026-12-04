# QML module Maia.Autostart: what starts at login (the XDG autostart entries), over the autostart
# contract of the session service (../contract/autostart.capnp, its own socket). For a settings page.
#
# No user interface. An installed QML module (cmake/MaiaQmlModule.cmake): the shared library
# libMaiaAutostart with the types, and its plugin in <prefix>/<qml dir>/Maia/Autostart. Cap'n Proto
# (3rdparty/capnproto, static) runs in the connection's own thread.

include(MaiaCapnProto)
include(MaiaQmlModule)

find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Core Qml)

qt_add_library(MaiaAutostart SHARED)
add_library(Maia::Autostart ALIAS MaiaAutostart)

qt_add_qml_module(MaiaAutostart
    URI Maia.Autostart
    VERSION 1.0
    OUTPUT_DIRECTORY ${MAIA_QML_BUILD_DIR}/Maia/Autostart
    SOURCES
        ServiceLink.h ServiceLink.cpp
        AutostartConnection.h AutostartConnection.cpp
        AutostartModel.h AutostartModel.cpp
        Autostart.h Autostart.cpp
)

# C++ code of the contract (shared with the Rust service); also links Maia::CapnProto
maia_capnp_generate_cpp(MaiaAutostart
    SRC_PREFIX ${CMAKE_CURRENT_SOURCE_DIR}/../contract
    SCHEMAS ${CMAKE_CURRENT_SOURCE_DIR}/../contract/autostart.capnp
)
target_include_directories(MaiaAutostart PUBLIC ${CMAKE_CURRENT_SOURCE_DIR})
# JsFunction.h: JavaScript callbacks through the connection's thread
target_include_directories(MaiaAutostart PUBLIC ${CMAKE_SOURCE_DIR}/Maia/services/shared/qml)
target_link_libraries(MaiaAutostart PUBLIC Qt6::Core Qt6::Qml)
# Cap'n Proto reports errors as exceptions (KDE settings turn them off by default)
kde_target_enable_exceptions(MaiaAutostart PRIVATE)

maia_install_qml_module(MaiaAutostart URI Maia.Autostart)

if(BUILD_TESTING)
    # The module against the real session service (a fake compositor, autostart directories of
    # the test's own)
    find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Test)
    add_executable(tst_autostart tests/tst_autostart.cpp)
    target_link_libraries(tst_autostart PRIVATE Maia::Autostart Maia::CapnProto Qt6::Test Qt6::Qml)
    target_include_directories(tst_autostart PRIVATE ${CMAKE_CURRENT_BINARY_DIR}/capnp)
    kde_target_enable_exceptions(tst_autostart PRIVATE)
    get_target_property(session_service maia-session-service MAIA_CARGO_BINARY)
    target_compile_definitions(tst_autostart PRIVATE MAIA_SESSION_SERVICE="${session_service}")
    add_dependencies(tst_autostart maia-session-service)
    add_test(NAME maia-autostart-qml COMMAND tst_autostart)
    set_tests_properties(maia-autostart-qml PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
endif()
