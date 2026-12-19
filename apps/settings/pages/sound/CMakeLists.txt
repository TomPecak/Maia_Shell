# The Sound page of Maia Settings (output and input devices, volumes, over-amplification, the
# applications that play; Maia.Audio). Loaded from disk by the frame; installed as it is.

install(DIRECTORY ${CMAKE_CURRENT_SOURCE_DIR}/
    DESTINATION ${KDE_INSTALL_DATADIR}/maia-settings/pages/sound
    PATTERN "CMakeLists.txt" EXCLUDE
)
