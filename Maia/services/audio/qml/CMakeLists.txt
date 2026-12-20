# QML module Maia.Audio: the outputs, the inputs, their volumes and the applications that play, on
# top of the audio service.
#
# No user interface: shells (their volume controls), Maia Settings (the Sound page) and desktop
# widgets draw it in their own style. An installed QML module (cmake/MaiaQmlModule.cmake): the
# shared library libMaiaAudio with the types, and its plugin in <prefix>/<qml dir>/Maia/Audio.
# Cap'n Proto (3rdparty/capnproto, static) is used only inside AudioConnection.cpp.

include(MaiaCapnProto)
include(MaiaQmlModule)

find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Core Qml)

qt_add_library(MaiaAudio SHARED)
add_library(Maia::Audio ALIAS MaiaAudio)

qt_add_qml_module(MaiaAudio
    URI Maia.Audio
    VERSION 1.0
    OUTPUT_DIRECTORY ${MAIA_QML_BUILD_DIR}/Maia/Audio
    SOURCES
        AudioConnection.h AudioConnection.cpp
        RowSync.h
        DevicesModel.h DevicesModel.cpp
        ProfilesModel.h ProfilesModel.cpp
        StreamsModel.h StreamsModel.cpp
        Audio.h Audio.cpp
)

# C++ code of the contract (shared with the Rust service); also links Maia::CapnProto
maia_capnp_generate_cpp(MaiaAudio
    SRC_PREFIX ${CMAKE_CURRENT_SOURCE_DIR}/../contract
    SCHEMAS ${CMAKE_CURRENT_SOURCE_DIR}/../contract/audio.capnp
)
target_include_directories(MaiaAudio PUBLIC ${CMAKE_CURRENT_SOURCE_DIR})
target_link_libraries(MaiaAudio PUBLIC Qt6::Core Qt6::Qml)
# Cap'n Proto reports errors as exceptions (KDE settings turn them off by default)
kde_target_enable_exceptions(MaiaAudio PRIVATE)

maia_install_qml_module(MaiaAudio URI Maia.Audio)

if(BUILD_TESTING)
    # The module against the real service and a fake sound server (a laptop with a monitor)
    find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Test)
    add_executable(tst_audio tests/tst_audio.cpp)
    target_link_libraries(tst_audio PRIVATE Maia::Audio Qt6::Test)
    get_target_property(audio_service maia-audio-service MAIA_CARGO_BINARY)
    get_target_property(fake_pulse_server maia-fake-pulse-server MAIA_CARGO_BINARY)
    target_compile_definitions(tst_audio PRIVATE MAIA_AUDIO_SERVICE="${audio_service}" MAIA_FAKE_PULSE_SERVER="${fake_pulse_server}")
    add_dependencies(tst_audio maia-audio-service maia-fake-pulse-server)
    add_test(NAME maia-audio-qml COMMAND tst_audio)
    set_tests_properties(maia-audio-qml PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
endif()
