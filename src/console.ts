import { createContext, useContext } from 'react'
import type { Change, Desktop, Overlay, Page } from './types'

export type Theme = 'system' | 'light' | 'dark'

interface Console extends Desktop {
  navigate: (page: Page) => void
  show: (overlay: Overlay | null) => void
  notify: (text: string, error?: boolean) => void
  report: (error: unknown) => void
  save: (change: Change, notice?: string) => Promise<void>
  toggleServer: () => void
  refresh: () => Promise<void>
  refreshAddresses: () => Promise<void>
  setLaunch: (enabled: boolean) => Promise<void>
  busy: boolean
  dark: boolean
  theme: Theme
  setTheme: (value: Theme) => void
}

export const ConsoleContext = createContext<Console | null>(null)
export const useConsole = () => useContext(ConsoleContext)!
