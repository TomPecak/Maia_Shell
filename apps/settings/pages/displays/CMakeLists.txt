# The Displays page of Maia Settings (arrangement, resolution, refresh rate, scale, orientation, the
# primary display; Maia.Displays). Loaded from disk by the frame; installed as it is.

install(DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/
    DESTINATION ${KDE_INSTALL_DATADIR}/maia-settings/pages/displays
    PATTERN "CMakeLists.txt" EXCLUDE
)
