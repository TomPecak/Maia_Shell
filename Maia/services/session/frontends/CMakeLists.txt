# QML module Maia.Frontends: the frontends of the session, the active one and a switch, over the
# frontends contract of the session service (../contract/frontends.capnp, its own socket). For the
# shells' menus, Maia Settings, and the shell process itself (appMaiaServer says when its frontend is
# on screen: FrontendsConnection::reportShown).
#
# No user interface. An installed QML module (cmake/MaiaQmlModule.cmake): the shared library
# libMaiaFrontends with the types, and its plugin in <prefix>/<qml dir>/Maia/Frontends. Cap'n Proto
# (3rdparty/capnproto, static) runs in the connection's own thread.

include(MaiaCapnProto)
include(MaiaQmlModule)

find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Core Qml)

qt_add_library(MaiaFrontends SHARED)
add_library(Maia::Frontends ALIAS MaiaFrontends)

qt_add_qml_module(MaiaFrontends
    URI Maia.Frontends
    VERSION 1.0
    OUTPUT_DIRECTORY ${MAIA_QML_BUILD_DIR}/Maia/Frontends
    SOURCES
        ServiceLink.h ServiceLink.cpp
        RowSync.h
        FrontendsConnection.h FrontendsConnection.cpp
        ShellReport.h
        FrontendsModel.h FrontendsModel.cpp
        Frontends.h Frontends.cpp
)

# C++ code of the contract (shared with the Rust service); also links Maia::CapnProto
maia_capnp_generate_cpp(MaiaFrontends
    SRC_PREFIX ${CMAKE_CURRENT_SOURCE_DIR}/../contract
    SCHEMAS ${CMAKE_CURRENT_SOURCE_DIR}/../contract/frontends.capnp
)
target_include_directories(MaiaFrontends PUBLIC ${CMAKE_CURRENT_SOURCE_DIR})
# JsFunction.h: JavaScript callbacks through the connection's thread
target_include_directories(MaiaFrontends PUBLIC ${CMAKE_SOURCE_DIR}/Maia/services/shared/qml)
target_link_libraries(MaiaFrontends PUBLIC Qt6::Core Qt6::Qml)
# Cap'n Proto reports errors as exceptions (KDE settings turn them off by default)
kde_target_enable_exceptions(MaiaFrontends PRIVATE)

maia_install_qml_module(MaiaFrontends URI Maia.Frontends)

if(BUILD_TESTING)
    # The module against the real session service (a fake compositor; the test program itself as
    # the shell, saying through the module when its frontend is on screen)
    find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Test)
    add_executable(tst_frontends tests/tst_frontends.cpp)
    target_link_libraries(tst_frontends PRIVATE Maia::Frontends Maia::CapnProto Qt6::Test Qt6::Qml)
    target_include_directories(tst_frontends PRIVATE ${CMAKE_CURRENT_BINARY_DIR}/capnp)
    kde_target_enable_exceptions(tst_frontends PRIVATE)
    get_target_property(session_service maia-session-service MAIA_CARGO_BINARY)
    target_compile_definitions(tst_frontends PRIVATE MAIA_SESSION_SERVICE="${session_service}")
    add_dependencies(tst_frontends maia-session-service)
    add_test(NAME maia-frontends-qml COMMAND tst_frontends)
    set_tests_properties(maia-frontends-qml PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
endif()
