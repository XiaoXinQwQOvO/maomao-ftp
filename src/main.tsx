import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { invoke } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import {
  Activity, Check, CircleAlert, Copy, FolderClosed, LayoutDashboard, ListFilter,
  Minus, Moon, Settings2, Square, Sun, Users, X, type LucideIcon,
} from 'lucide-react'
import { ConsoleContext, useConsole, type Theme } from './console'
import { Button, IconButton, Modal } from './ui'
import { message, t } from './i18n'
import { Overview, Endpoints } from './Overview'
import { ShareEditor, Shares, UserEditor, UsersPage } from './Access'
import { Events, Sessions } from './Activity'
import { Settings } from './Settings'
import type { Change, Desktop, Overlay, Page, Profile, Snapshot } from './types'
import './styles/tokens.css'
import './styles/base.css'
import './styles/shell.css'
import './styles/pages.css'

const pages = {
  overview: Overview, shares: Shares, users: UsersPage,
  sessions: Sessions, events: Events, settings: Settings,
}
const navigation: [Page, LucideIcon][] = [
  ['overview', LayoutDashboard], ['shares', FolderClosed], ['users', Users],
  ['sessions', Activity], ['events', ListFilter], ['settings', Settings2],
]
const main = getCurrentWindow()

function Wordmark() {
  return <div className="wordmark" data-tauri-drag-region="">
    <svg viewBox="0 0 32 32" aria-hidden="true">
      <rect width="32" height="32" rx="8" />
      <path d="M5.8 14.5 26.2 5.7 20.9 26.1 15.9 18.7 22.3 10.1 13.3 17.1Z" />
    </svg>
    <div><strong>{t('title')}</strong><small>{t('product')}</small></div>
  </div>
}

function WindowBar({ hide }: { hide: boolean }) {
  const [maximized, setMaximized] = useState(false)
  useEffect(() => {
    const update = () => { void main.isMaximized().then(setMaximized) }
    update()
    const listener = main.onResized(update)
    return () => { void listener.then(off => off()) }
  }, [])
  return <div className="titlebar" data-tauri-drag-region="">
    <Wordmark />
    <div className="window-actions">
      <IconButton icon={Minus} label={t('minimize')} onClick={() => void main.minimize()} />
      <IconButton icon={maximized ? Copy : Square} label={t(maximized ? 'restore' : 'maximize')}
        onClick={() => void main.toggleMaximize()} />
      <IconButton icon={X} className="close" label={t(hide ? 'hideWindow' : 'quitWindow')}
        onClick={() => void main.close()} />
    </div>
  </div>
}

function Navigation({ page }: { page: Page }) {
  const { snapshot, navigate, dark, setTheme, profile } = useConsole()
  const online = snapshot.sessions.length
  return <aside className="sidebar">
    <Wordmark />
    <nav aria-label={t('navigation')}>
      {navigation.map(([id, Icon]) =>
        <button type="button" key={id} onClick={() => navigate(id)}
          aria-current={page === id ? 'page' : undefined}>
          <Icon /><span>{t(id)}</span>
          {id === 'sessions' && online > 0 && <span className="nav-count">{online}</span>}
        </button>
      )}
    </nav>
    <div className="sidebar-foot">
      <button type="button" className="status-link" onClick={() => navigate('overview')}>
        <span className={snapshot.running ? 'power on' : 'power'}><Activity /></span>
        <span className="row-text">{t(snapshot.running ? 'running' : 'stopped')}
          <small>{t('port')} {profile.network.port}</small>
        </span>
      </button>
      <IconButton icon={dark ? Sun : Moon} label={t(dark ? 'lightAction' : 'darkAction')}
        onClick={() => setTheme(dark ? 'light' : 'dark')} />
    </div>
  </aside>
}

const scheme = window.matchMedia('(prefers-color-scheme: dark)')

function Workspace({ initial }: { initial: Desktop }) {
  const [page, setPage] = useState<Page>('overview')
  const [profile, setProfile] = useState(initial.profile)
  const [snapshot, setSnapshot] = useState(initial.snapshot)
  const [addresses, setAddresses] = useState(initial.addresses)
  const [launchOnLogin, setLaunchOnLogin] = useState(initial.launchOnLogin)
  const [overlay, show] = useState<Overlay | null>(null)
  const [busy, setBusy] = useState(false)
  const [toast, setToast] = useState<{ text: string; error: boolean } | null>(null)
  const [theme, setTheme] = useState<Theme>(() => (localStorage.getItem('theme') as Theme) || 'system')
  const [systemDark, setSystemDark] = useState(scheme.matches)
  const dark = theme === 'dark' || (theme === 'system' && systemDark)
  const since = useRef(initial.snapshot.events[0]?.id ?? 0)
  const generation = useRef(0)
  const rendered = useRef(0)
  const viewport = useRef<HTMLElement>(null)
  const Content = pages[page]

  useLayoutEffect(() => {
    document.documentElement.classList.toggle('dark', dark)
    localStorage.setItem('theme', theme)
  }, [dark, theme])
  useEffect(() => {
    const update = () => setSystemDark(scheme.matches)
    scheme.addEventListener('change', update)
    return () => scheme.removeEventListener('change', update)
  }, [])
  useEffect(() => {
    if (!toast) return
    const timer = window.setTimeout(() => setToast(null), toast.error ? 6000 : 2700)
    return () => window.clearTimeout(timer)
  }, [toast])

  const notify = useCallback((text: string, error = false) => setToast({ text, error }), [])
  const report = useCallback((err: unknown) => notify(message(err), true), [notify])
  const refresh = useCallback(async () => {
    const request = ++generation.current
    const next = await invoke<Snapshot>('snapshot', { after: since.current })
    if (request < rendered.current) return
    rendered.current = request
    const fresh = next.events.filter(item => item.id > since.current)
    if (fresh.length) since.current = fresh[0].id
    setSnapshot(prev => ({ ...next, events: fresh.length ? [...fresh, ...prev.events].slice(0, 500) : prev.events }))
  }, [])
  useEffect(() => {
    const timer = window.setInterval(() => { void refresh().catch(report) }, 1000)
    return () => window.clearInterval(timer)
  }, [refresh, report])

  const refreshAddresses = useCallback(async () => {
    setAddresses(await invoke<string[]>('addresses'))
  }, [])

  const save = async (change: Change, notice = t('saved')) => {
    setProfile(await invoke<Profile>('change', { change }))
    notify(notice)
    void refresh().catch(report)
  }
  const setLaunch = async (enabled: boolean) => {
    await invoke('launch_on_login', { enabled })
    setLaunchOnLogin(enabled)
    notify(t('saved'))
  }

  const navigate = (next: Page) => {
    show(null)
    setPage(next)
    viewport.current?.scrollTo(0, 0)
  }

  const toggleServer = () => {
    if (busy) return
    const start = !snapshot.running
    if (start && !profile.shares.length) return show({ type: 'share' })
    if (start && !profile.users.length) return show({ type: 'user' })
    if (start && !profile.users.some(u => u.enabled)) {
      navigate('users')
      return notify(t('enableHint'), true)
    }
    const run = async () => {
      setBusy(true)
      try {
        await invoke('set_running', { enabled: start })
        await refresh()
        notify(t(start ? 'serviceStarted' : 'serviceStopped'))
      } finally { setBusy(false) }
    }
    if (!start && snapshot.sessions.length) {
      show({ type: 'confirm', title: t('confirmStop'), action: t('stop'),
        message: t('stopMessage', { count: snapshot.sessions.length }), run })
    } else void run().catch(report)
  }

  return <ConsoleContext.Provider value={{
    profile, snapshot, addresses, launchOnLogin, navigate, show, notify, report, save, toggleServer,
    refresh, refreshAddresses, setLaunch, busy, theme, setTheme, dark,
  }}>
    <div className="shell">
      <WindowBar hide={profile.preferences.closeToTray} />
      <Navigation page={page} />
      <main ref={viewport}>
        <div key={page} className="column"><Content /></div>
      </main>
    </div>
    {toast && <div className={'toast' + (toast.error ? ' error' : '')} role="status">
      {toast.error ? <CircleAlert /> : <Check />}{toast.text}
    </div>}
    {overlay?.type === 'share' && <ShareEditor share={overlay.share} />}
    {overlay?.type === 'user' && <UserEditor user={overlay.user} />}
    {overlay?.type === 'endpoints' && <Endpoints />}
    {overlay?.type === 'confirm' && <Modal danger title={overlay.title} action={overlay.action}
      submit={overlay.run}><p>{overlay.message}</p></Modal>}
  </ConsoleContext.Provider>
}

function App() {
  const [initial, setInitial] = useState<Desktop>()
  const [error, setError] = useState('')
  useEffect(() => { void invoke<Desktop>('initialize').then(setInitial).catch(e => setError(message(e))) }, [])
  if (initial) return <Workspace initial={initial} />
  return <div className="boot">
    <WindowBar hide={false} />
    <Wordmark />
    {error ? <><p className="error">{error}</p>
      <Button onClick={() => location.reload()}>{t('retry')}</Button></> : <p>{t('loading')}</p>}
  </div>
}

createRoot(document.getElementById('root')!).render(<App />)
