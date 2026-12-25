import { beforeEach, describe, expect, it, vi } from 'vitest'
import userEvent from '@testing-library/user-event'
import { renderWithI18n, screen } from './test-utils'
import { UpdateSettingsSection } from '../components/settings-panel/UpdateSettingsSection'
import { DEFAULT_APP_SETTINGS, type UpdateState } from '../../shared'

const onUpdate = vi.fn()

function renderSection(update: Partial<UpdateState>): void {
  renderWithI18n(
    <UpdateSettingsSection
      appVersion="0.3.0"
      update={{ status: 'idle', version: null, progress: null, ...update }}
      settings={DEFAULT_APP_SETTINGS}
      onUpdate={onUpdate}
      disabled={false}
    />
  )
}

describe('UpdateSettingsSection', () => {
  beforeEach(() => {
    vi.clearAllMocks()
  })

  it('shows the running version and checks on request', async () => {
    renderSection({})

    expect(screen.getByText('Version 0.3.0')).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Check for Updates' }))
    expect(window.easyVirtualDisplay.checkForUpdates).toHaveBeenCalledOnce()
  })

  it('offers to install an available version', async () => {
    renderSection({ status: 'available', version: '0.4.0' })

    expect(screen.getByText('Version 0.4.0 is available')).toBeInTheDocument()
    await userEvent.click(screen.getByRole('button', { name: 'Install and Restart' }))
    expect(window.easyVirtualDisplay.installUpdate).toHaveBeenCalledOnce()
  })

  it.each([
    [{ status: 'downloading', version: '0.4.0', progress: 42 }, 'Downloading… 42%'],
    [{ status: 'downloading', version: '0.4.0', progress: null }, 'Downloading…'],
    [{ status: 'installing', version: '0.4.0' }, 'Installing…'],
    [{ status: 'checking' }, 'Checking…']
  ] as const)('cannot be started twice while %o', (update, text) => {
    renderSection(update)

    expect(screen.getByText(text)).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Check for Updates' })).toBeDisabled()
  })

  it('lets the user turn automatic checks off', async () => {
    renderSection({})

    await userEvent.click(screen.getByRole('switch', { name: 'Check Automatically' }))
    expect(onUpdate).toHaveBeenCalledWith({ autoCheckUpdates: false })
  })
})
