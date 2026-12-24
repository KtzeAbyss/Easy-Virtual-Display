import shell from './shell.json'

export default {
  ...shell.common,
  app_title: 'Virtual Display Manager',
  tab_displays: 'Displays',
  tab_settings: 'Settings',
  retry: 'Retry',
  installing_driver: 'Installing driver...',
  remove: 'Remove',
  save: 'Save Configuration',
  saving: 'Saving...',
  add: 'Add',
  theme_system: 'System',
  theme_light: 'Light',
  theme_dark: 'Dark',
  connecting: 'Connecting to native host...',
  connection_failed: 'Failed to connect to the native host.',
  operation_failed: 'Operation failed',
  settings_update_failed: 'Failed to update settings',
  errors: shell.errors
}
