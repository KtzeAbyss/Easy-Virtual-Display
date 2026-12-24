import { describe, expect, test } from 'vitest'
import enShell from '../en/shell.json'
import zhShell from '../zh-CN/shell.json'
import enCommon from '../en/common'
import zhCommon from '../zh-CN/common'
import enTray from '../en/tray'
import zhTray from '../zh-CN/tray'
import { EASY_VIRTUAL_DISPLAY_ERROR_CODES } from '../../errors'

// shell.json holds the small subset of strings the Tauri Rust shell needs (tray menu +
// install-driver / quit / error dialogs). It must be the single source of truth so the Rust
// `include_str!`-ed JSON cannot drift from what the renderer sees.

function sortedKeys(o: Record<string, unknown>): string[] {
  return Object.keys(o).sort()
}

// `viewer` has no TS adapter: those captions are drawn by the native viewer windows in
// src-tauri/src/viewer, so shell.json is their only consumer.
const SHELL_NAMESPACES = ['tray', 'common', 'errors', 'viewer'] as const

describe('shell.json locale parity', () => {
  test('en and zh-CN expose the same shell namespaces', () => {
    expect(sortedKeys(enShell)).toEqual(sortedKeys(zhShell))
    expect(sortedKeys(enShell).sort()).toEqual([...SHELL_NAMESPACES].sort())
  })

  for (const ns of SHELL_NAMESPACES) {
    test(`en and zh-CN have identical keys under shell.${ns}`, () => {
      const enKeys = sortedKeys(enShell[ns] as Record<string, string>)
      const zhKeys = sortedKeys(zhShell[ns] as Record<string, string>)
      expect(zhKeys).toEqual(enKeys)
      expect(enKeys.length).toBeGreaterThan(0)
    })
  }

  test('shell.json values are non-empty strings', () => {
    for (const ns of SHELL_NAMESPACES) {
      for (const [k, v] of Object.entries(enShell[ns] as Record<string, string>)) {
        expect(typeof v, `en/shell.${ns}.${k}`).toBe('string')
        expect((v as string).length, `en/shell.${ns}.${k}`).toBeGreaterThan(0)
      }
      for (const [k, v] of Object.entries(zhShell[ns] as Record<string, string>)) {
        expect(typeof v, `zh/shell.${ns}.${k}`).toBe('string')
        expect((v as string).length, `zh/shell.${ns}.${k}`).toBeGreaterThan(0)
      }
    }
  })

  test('shell.json values flow into the i18next resources via the TS adapters', () => {
    // tray.ts re-exports shell.json[tray]; identity check ensures no transformation drift.
    expect(enTray).toStrictEqual(enShell.tray)
    expect(zhTray).toStrictEqual(zhShell.tray)
    expect(enCommon.errors).toStrictEqual(enShell.errors)
    expect(zhCommon.errors).toStrictEqual(zhShell.errors)

    // common.ts spreads shell.common first, then layers renderer-only keys on top. Every
    // shell.common key must therefore be present in the merged result with the JSON value.
    for (const [k, v] of Object.entries(enShell.common)) {
      expect(enCommon, `en/common.${k}`).toHaveProperty(k, v)
    }
    for (const [k, v] of Object.entries(zhShell.common)) {
      expect(zhCommon, `zh/common.${k}`).toHaveProperty(k, v)
    }
  })

  test('shell-required tray and common keys cover the strings the Rust shell uses', () => {
    // These are the keys referenced by src-tauri/src/tray.rs, install_prompt.rs and quit.rs.
    // The test fails fast if a Rust call site introduces a new key without adding it to
    // shell.json (catching drift at the source).
    const requiredTray = [
      'show',
      'add_display',
      'remove_last_display',
      'keep_screen_on',
      'launch_on_login',
      'quit',
      'tooltip_active',
      'tooltip_inactive',
      'quit_title',
      'quit_message',
      'quit_detail',
      'quit_detail_plural',
      'quit_button',
      'cancel'
    ]
    const requiredCommon = [
      'cancel',
      'install_driver_action',
      'install_driver_title',
      'install_driver_message',
      'install_driver_detail'
    ]
    for (const k of requiredTray) {
      expect(enShell.tray, `en/shell.tray.${k}`).toHaveProperty(k)
      expect(zhShell.tray, `zh/shell.tray.${k}`).toHaveProperty(k)
    }
    for (const k of requiredCommon) {
      expect(enShell.common, `en/shell.common.${k}`).toHaveProperty(k)
      expect(zhShell.common, `zh/shell.common.${k}`).toHaveProperty(k)
    }

    // Keys referenced by src-tauri/src/commands.rs and src-tauri/src/viewer/win/window.rs.
    for (const k of ['title', 'hint_idle', 'hint_grabbed']) {
      expect(enShell.viewer, `en/shell.viewer.${k}`).toHaveProperty(k)
      expect(zhShell.viewer, `zh/shell.viewer.${k}`).toHaveProperty(k)
    }
  })

  test('every error code has a message', () => {
    expect(sortedKeys(enShell.errors)).toEqual([...EASY_VIRTUAL_DISPLAY_ERROR_CODES].sort())
  })

  test('viewer captions keep the placeholders the Rust shell substitutes', () => {
    for (const shell of [enShell, zhShell]) {
      expect(shell.viewer.title).toContain('{{index}}')
      expect(shell.viewer.hint_grabbed).toContain('{{hotkey}}')
    }
  })
})
