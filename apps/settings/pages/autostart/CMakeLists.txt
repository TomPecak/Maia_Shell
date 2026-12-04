# The Startup Apps page of Maia Settings (the XDG autostart entries: each on or off, add an
# application, remove the user's own; Maia.Autostart and Maia.Apps). Loaded from disk by the
# frame; installed as it is.

install(DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/
    DESTINATION ${KDE_INSTALL_DATADIR}/maia-settings/pages/autostart
    PATTERN "CMakeLists.txt" EXCLUDE
)
