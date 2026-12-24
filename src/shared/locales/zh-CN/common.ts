import shell from './shell.json'

export default {
  ...shell.common,
  app_title: '虚拟显示器管理器',
  tab_displays: '显示器',
  tab_settings: '设置',
  retry: '重试',
  installing_driver: '正在安装驱动...',
  remove: '移除',
  save: '保存配置',
  saving: '保存中...',
  add: '添加',
  theme_system: '跟随系统',
  theme_light: '浅色',
  theme_dark: '深色',
  connecting: '正在连接原生服务...',
  connection_failed: '无法连接原生服务。',
  operation_failed: '操作失败',
  settings_update_failed: '更新设置失败',
  errors: shell.errors
}
