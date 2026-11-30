# The apps service (service/, Rust) and its QML module (qml/): Maia.Apps, for the shells and
# the apps. The contract is contract/apps.capnp.

include(MaiaRust)
include(MaiaCapnProto)

maia_capnp_cargo_environment(capnp_environment capnp_depends)

maia_add_cargo_executable(maia-apps-service
    MANIFEST ${CMAKE_CURRENT_SOURCE_DIR}/service/Cargo.toml
    INSTALL_DESTINATION "${CMAKE_INSTALL_PREFIX}/libexec"
    # MAIA_VERSION: the directory of the settings, ~/.config/maia/<version>/ (the favourites)
    ENVIRONMENT ${capnp_environment} MAIA_VERSION=${MAIA_VERSION}
    DEPENDS ${capnp_depends}
)

add_subdirectory(qml)
