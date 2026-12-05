tests = executable('pwm-tests',
  'test-main.cpp',
  'test-core.cpp',
  dependencies: core_dep,
)
test('core', tests)

# The client the integration test drives (tests/integration/run.py)
executable('pwm-probe',
  'pwm-probe.cpp',
  protocol_client_h,
  protocol_code,
  dependencies: dependency('wayland-client'),
)
