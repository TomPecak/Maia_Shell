# QML module Maia.Files: Files (places, drives, recent files, new folder, rename, jobs), FolderModel
# (a folder, a search or the trash: sorted, filtered, with its selection) and FileJob (a job's
# progress, questions and end), over the FileService of the files service. For file managers and
# the shells.
#
# No user interface: each program draws files in its own style. An installed QML module
# (cmake/MaiaQmlModule.cmake); Cap'n Proto (3rdparty/capnproto, static) runs in the connection's
# own thread.

include(MaiaCapnProto)
include(MaiaQmlModule)

find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Core Qml)

qt_add_library(MaiaFiles SHARED)
add_library(Maia::Files ALIAS MaiaFiles)

qt_add_qml_module(MaiaFiles
    URI Maia.Files
    VERSION 1.0
    OUTPUT_DIRECTORY ${MAIA_QML_BUILD_DIR}/Maia/Files
    SOURCES
        ServiceLink.h ServiceLink.cpp
        FileData.h FileData.cpp
        FilesConnection.h FilesConnection.cpp
        FileJob.h FileJob.cpp
        Files.h Files.cpp
        FolderModel.h FolderModel.cpp
)

# C++ code of the contract (shared with the Rust service); also links Maia::CapnProto
maia_capnp_generate_cpp(MaiaFiles
    SRC_PREFIX ${CMAKE_CURRENT_SOURCE_DIR}/../contract
    SCHEMAS ${CMAKE_CURRENT_SOURCE_DIR}/../contract/files.capnp
)
target_include_directories(MaiaFiles PUBLIC ${CMAKE_CURRENT_SOURCE_DIR})
# JsFunction.h: JavaScript callbacks through the connection's thread
target_include_directories(MaiaFiles PUBLIC ${CMAKE_SOURCE_DIR}/Maia/services/shared/qml)
target_link_libraries(MaiaFiles PUBLIC Qt6::Core Qt6::Qml)
# Cap'n Proto reports errors as exceptions (KDE settings turn them off by default)
kde_target_enable_exceptions(MaiaFiles PRIVATE)

maia_install_qml_module(MaiaFiles URI Maia.Files)

if(BUILD_TESTING)
    # The module against the real service, with a home of its own in a temporary directory
    find_package(Qt6 ${REQUIRED_QT_VERSION} REQUIRED COMPONENTS Test)
    add_executable(tst_files tests/tst_files.cpp)
    # The test reaches below Files (FilesConnection): the contract's generated headers too
    target_link_libraries(tst_files PRIVATE Maia::Files Maia::CapnProto Qt6::Test)
    target_include_directories(tst_files PRIVATE ${CMAKE_CURRENT_BINARY_DIR}/capnp)
    kde_target_enable_exceptions(tst_files PRIVATE)
    get_target_property(files_service maia-files-service MAIA_CARGO_BINARY)
    target_compile_definitions(tst_files PRIVATE MAIA_FILES_SERVICE="${files_service}")
    add_dependencies(tst_files maia-files-service)
    add_test(NAME maia-files-qml COMMAND tst_files)
    set_tests_properties(maia-files-qml PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
endif()
