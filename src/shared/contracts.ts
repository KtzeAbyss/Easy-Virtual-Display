import type { EasyVirtualDisplayErrorCode } from './errors'

export const DRIVER_STATUSES = [
  'ok',
  'inaccessible',
  'unknown',
  'unknown_problem',
  'disabled',
  'driver_error',
  'restart_required',
  'disabled_service',
  'not_installed'
] as const

export type DriverStatus = (typeof DRIVER_STATUSES)[number]

export const PARENT_GPUS = ['auto', 'nvidia', 'amd'] as const

export type ParentGpu = (typeof PARENT_GPUS)[number]

export const ORIENTATIONS = [
  'landscape',
  'portrait',
  'landscape_flipped',
  'portrait_flipped'
] as const

export type Orientation = (typeof ORIENTATIONS)[number]

export const APP_THEMES = ['system', 'light', 'dark'] as const

export type AppTheme = (typeof APP_THEMES)[number]

export const APP_LANGUAGES = ['system', 'en', 'zh-CN'] as const
export type AppLanguage = (typeof APP_LANGUAGES)[number]
export type EffectiveLanguage = 'en' | 'zh-CN'

export interface DisplayMode {
  width: number
  height: number
  hz: number
}

export interface SupportedResolution {
  width: number
  height: number
  refreshRates: number[]
}

export interface DisplaySummary {
  index: number
  identifier: number
  deviceName: string
  displayName: string
  active: boolean
  currentMode: DisplayMode | null
  currentOrientation: Orientation
  supportedResolutions: SupportedResolution[]
  unsupportedCurrentMode: boolean
}

export interface HostSnapshot {
  revision: number
  status: DriverStatus
  driverVersion: string
  maxDisplays: number
  displays: DisplaySummary[]
  /** Active display outputs of any kind, ours included. */
  activeOutputs: number
  customModes: DisplayMode[]
  parentGpu: ParentGpu
}

export interface AppSettings {
  launchOnLogin: boolean
  closeToTray: boolean
  startMinimized: boolean
  fallbackDisplay: boolean
  keepScreenOn: boolean
  autoCheckUpdates: boolean
  theme: AppTheme
  language: AppLanguage
}

export type UpdateStatus =
  /** Not checked yet. */
  'idle' | 'checking' | 'up_to_date' | 'available' | 'downloading' | 'installing'

export interface UpdateState {
  status: UpdateStatus
  /** The newer version, once one is known. */
  version: string | null
  /** Download progress in percent, when the size is known. */
  progress: number | null
}

export interface AppSnapshot {
  /** Monotonic composition stamp; a copy older than the one already held is stale. */
  seq: number
  host: HostSnapshot
  settings: AppSettings
  effectiveLanguage: EffectiveLanguage
  /** Display indices that currently have a mirror window open. */
  openViewers: number[]
  /** Why the fallback display could not be added; cleared once it is no longer needed. */
  fallbackError: EasyVirtualDisplayErrorCode | null
  /** Why the host is not running; `host` is then an empty placeholder. */
  hostError: EasyVirtualDisplayErrorCode | null
  appVersion: string
  update: UpdateState
}

export const DEFAULT_APP_SETTINGS: AppSettings = {
  launchOnLogin: false,
  closeToTray: true,
  startMinimized: false,
  fallbackDisplay: false,
  keepScreenOn: false,
  autoCheckUpdates: true,
  theme: 'system',
  language: 'system'
}

export const EMPTY_HOST_SNAPSHOT: HostSnapshot = {
  revision: 0,
  status: 'unknown',
  driverVersion: 'pending',
  maxDisplays: 0,
  displays: [],
  activeOutputs: 0,
  customModes: [],
  parentGpu: 'auto'
}

export const EMPTY_APP_SNAPSHOT: AppSnapshot = {
  seq: 0,
  host: EMPTY_HOST_SNAPSHOT,
  settings: DEFAULT_APP_SETTINGS,
  effectiveLanguage: 'en',
  openViewers: [],
  fallbackError: null,
  hostError: null,
  appVersion: '',
  update: { status: 'idle', version: null, progress: null }
}
