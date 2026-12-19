# The audio service (service/, Rust) and its QML module (qml/, Maia.Audio); the contract between
# them is contract/audio.capnp. fake-pulse/: a fake PulseAudio server for the tests only (built with
# BUILD_TESTING, never installed). See README.md.

include(MaiaRust)
include(MaiaCapnProto)

maia_capnp_cargo_environment(capnp_environment capnp_depends)

maia_add_cargo_executable(maia-audio-service
    MANIFEST ${CMAKE_CURRENT_SOURCE_DIR}/service/Cargo.toml
    INSTALL_DESTINATION "${CMAKE_INSTALL_PREFIX}/libexec"
    ENVIRONMENT ${capnp_environment}
    DEPENDS ${capnp_depends}
)
if(BUILD_TESTING)
    maia_add_cargo_executable(maia-fake-pulse-server
        MANIFEST ${CMAKE_CURRENT_SOURCE_DIR}/fake-pulse/Cargo.toml
    )
endif()
add_subdirectory(qml)
