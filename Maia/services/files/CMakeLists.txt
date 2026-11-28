# The files service (service/, Rust) and its QML module (qml/): Maia.Files, for file managers and
# the shells. The contract is contract/files.capnp.

include(MaiaRust)
include(MaiaCapnProto)

maia_capnp_cargo_environment(capnp_environment capnp_depends)

maia_add_cargo_executable(maia-files-service
    MANIFEST ${CMAKE_CURRENT_SOURCE_DIR}/service/Cargo.toml
    INSTALL_DESTINATION "${CMAKE_INSTALL_PREFIX}/libexec"
    ENVIRONMENT ${capnp_environment}
    DEPENDS ${capnp_depends}
)

add_subdirectory(qml)
