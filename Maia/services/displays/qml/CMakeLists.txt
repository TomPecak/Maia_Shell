# QML module Maia.Displays: the screens, the primary one and an editable layout, on top of the
# displays service.
#
# No user interface: shells (Displays.primaryScreen for their windows) and Maia Settings (the
# Displays page) draw it in their own style. An installed QML module (cmake/MaiaQmlModule.cmake):
# the shared library libMaiaDisplays with the types, and its plugin in <prefix>/<qml dir>/Maia/Displays.
# Cap'n Proto (3rdparty/capnproto, static) is used only inside DisplaysConnection.cpp.

include(MaiaCapnProto)
include(MaiaQmlModule)

find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Core Gui Qml)

qt_add_library(MaiaDisplays SHARED)
add_library(Maia::Displays ALIAS MaiaDisplays)

qt_add_qml_module(MaiaDisplays
    URI Maia.Displays
    VERSION 1.0
    OUTPUT_DIRECTORY ${MAIA_QML_BUILD_DIR}/Maia/Displays
    SOURCES
        DisplaysConnection.h DisplaysConnection.cpp
        Displays.h Displays.cpp
        OutputsModel.h OutputsModel.cpp
        DisplayLayout.h DisplayLayout.cpp
)

# C++ code of the contract (shared with the Rust service); also links Maia::CapnProto
maia_capnp_generate_cpp(MaiaDisplays
    SRC_PREFIX ${CMAKE_CURRENT_SOURCE_DIR}/../contract
    SCHEMAS ${CMAKE_CURRENT_SOURCE_DIR}/../contract/displays.capnp
)
target_include_directories(MaiaDisplays PUBLIC ${CMAKE_CURRENT_SOURCE_DIR})
target_link_libraries(MaiaDisplays PUBLIC Qt6::Core Qt6::Gui Qt6::Qml)
# Cap'n Proto reports errors as exceptions (KDE settings turn them off by default)
kde_target_enable_exceptions(MaiaDisplays PRIVATE)

maia_install_qml_module(MaiaDisplays URI Maia.Displays)

if(BUILD_TESTING)
    # The module against the real service with its fake backend (a laptop and a 4K monitor)
    find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Test)
    add_executable(tst_displays tests/tst_displays.cpp)
    target_link_libraries(tst_displays PRIVATE Maia::Displays Qt6::Test)
    get_target_property(displays_service maia-displays-service MAIA_CARGO_BINARY)
    target_compile_definitions(tst_displays PRIVATE MAIA_DISPLAYS_SERVICE="${displays_service}")
    add_dependencies(tst_displays maia-displays-service)
    add_test(NAME maia-displays-qml COMMAND tst_displays)
    set_tests_properties(maia-displays-qml PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
endif()
