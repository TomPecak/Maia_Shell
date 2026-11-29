# The Default Apps page of Maia Settings (the applications for the web, email, files, the
# terminal and the common types of files; Maia.Apps). Loaded from disk by the frame; installed
# as it is.

install(DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/
    DESTINATION ${KDE_INSTALL_DATADIR}/maia-settings/pages/defaultapps
    PATTERN "CMakeLists.txt" EXCLUDE
)
