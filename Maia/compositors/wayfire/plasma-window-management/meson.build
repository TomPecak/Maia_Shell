project(
  'wayfire-plasma-window-management',
  'cpp', 'c',
  version: '0.1.0',
  meson_version: '>=0.64.0',
  default_options: [
    'cpp_std=c++20',
    'warning_level=2',
    'buildtype=debugoptimized',
    'b_ndebug=if-release',
  ],
)

wayland_server = dependency('wayland-server')
wayland_scanner = find_program('wayland-scanner', native: true)

# org_kde_plasma_window_management, as published by KDE (plasma-wayland-protocols 1.23)
protocol_xml = files('proto/plasma-window-management.xml')
protocol_server_h = custom_target('protocol-server-header',
  input: protocol_xml, output: 'plasma-window-management-protocol.h',
  command: [wayland_scanner, 'server-header', '@INPUT@', '@OUTPUT@'])
protocol_client_h = custom_target('protocol-client-header',
  input: protocol_xml, output: 'plasma-window-management-client-protocol.h',
  command: [wayland_scanner, 'client-header', '@INPUT@', '@OUTPUT@'])
protocol_code = custom_target('protocol-code',
  input: protocol_xml, output: 'plasma-window-management-protocol.c',
  command: [wayland_scanner, 'private-code', '@INPUT@', '@OUTPUT@'])

src_inc = include_directories('src')

# Pure logic (state mapping, access policy, strings): no Wayland, no Wayfire; the unit tests
# use exactly this code
core = static_library('pwm-core',
  'src/core/access.cpp',
  'src/core/state.cpp',
  'src/core/text.cpp',
  include_directories: src_inc,
  pic: true,
)
core_dep = declare_dependency(link_with: core, include_directories: src_inc)

wayfire = dependency('wayfire', required: get_option('plugin'))
if wayfire.found()
  shared_module('plasma-window-management',
    'src/protocol/manager.cpp',
    'src/protocol/window.cpp',
    'src/wayfire/tracker.cpp',
    'src/wayfire/plugin.cpp',
    protocol_server_h,
    protocol_code,
    dependencies: [core_dep, wayfire, wayland_server, dependency('wlroots-0.19'), dependency('wf-config')],
    # Wayfire's headers expect these (see wayfire's own plugin builds)
    cpp_args: ['-DWLR_USE_UNSTABLE', '-DWAYFIRE_PLUGIN'],
    install: true,
    install_dir: wayfire.get_variable(pkgconfig: 'plugindir'),
  )

  install_data('metadata/plasma-window-management.xml',
    install_dir: wayfire.get_variable(pkgconfig: 'metadatadir'))
endif

if get_option('tests')
  subdir('tests')
endif
