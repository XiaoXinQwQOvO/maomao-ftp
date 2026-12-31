import { useMemo, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  Activity, ArrowDownLeft, ArrowUpRight, Cable, CircleAlert, FileText,
  Folder, Link2, LockKeyhole, LogIn, LogOut, Play, Server, Unplug,
} from 'lucide-react'
import { useConsole } from './console'
import { amount, elapsed, message, t } from './i18n'
import { Button, Empty, FilterEmpty, Header, IconButton, SearchBox, Segments } from './ui'
import type { LogEntry, Session } from './types'

function Connected({ session: s }: { session: Session }) {
  const { show, refresh, notify } = useConsole()
  const transfer = s.activity === 'download' || s.activity === 'upload'
  const disconnect = () => show({
    type: 'confirm', title: t('disconnectTitle'), message: t('disconnectHint', { peer: s.peer }),
    action: t('disconnect'),
    run: async () => {
      await invoke('disconnect', { id: s.id })
      await refresh()
      notify(t('disconnected'))
    },
  })
  const Icon = s.secure ? LockKeyhole : Cable
  return <div className="session">
    <div className="session-top">
      <div className="row-text">
        <h3>{s.user || t('unauthenticated')}</h3>
        <small className="meta"><span dir="ltr">{s.peer}</span>
          <span>{t('connectedFor', { time: elapsed(s.openedAt) })}</span>
          <span><Icon />{t(s.secure ? 'tlsChannel' : 'plainChannel')}</span>
        </small>
      </div>
      <IconButton icon={Unplug} label={t('disconnect')} onClick={disconnect} className="destructive" />
    </div>
    <div className="session-body">
      <div className="short-stack">
        <span className={transfer ? 'accent-text' : ''}>{t('activity.' + s.activity)}</span>
        {s.path && <small className="path" dir="ltr">{s.path}</small>}
        {transfer && <small>{t('progress', { size: amount(s.transferred) })}
          {s.size !== null && ' / ' + amount(s.size)}</small>}
      </div>
      <div className="rates">
        <span><ArrowDownLeft aria-label={t('receiveRate')} />{amount(s.speed.received, true)}</span>
        <span><ArrowUpRight aria-label={t('sendRate')} />{amount(s.speed.sent, true)}</span>
      </div>
    </div>
    {transfer && s.size !== null && s.size > 0 && <progress
      value={s.transferred} max={s.size} aria-label={t('activity.' + s.activity)} />}
  </div>
}

export function Sessions() {
  const { snapshot, toggleServer, busy, show } = useConsole()
  const { sessions, running } = snapshot
  return <>
    <Header title={t('sessions')} subtitle={t('sessionsHint')}>
      {running && <Button icon={Link2} onClick={() => show({ type: 'endpoints' })}>{t('endpoints')}</Button>}
    </Header>
    {!sessions.length ? <Empty icon={Activity} title={t('noSessions')} text={t(running ? 'waitSessions' : 'startHint')}>
      {!running && <Button icon={Play} kind="primary" onClick={toggleServer} busy={busy}>{t('start')}</Button>}
    </Empty> : sessions.map(s => <Connected key={s.id} session={s} />)}
  </>
}

const failures = new Set(['startError', 'acceptError', 'loginFailed', 'timedOut', 'homeUnavailable',
  'rejected', 'socketError', 'noPort', 'fileFailed', 'transferFailed', 'dataFailed', 'limitReached'])
const files = new Set(['upload', 'download', 'mkdir', 'rmdir', 'delete', 'rename', 'setTime', 'aborted'])
const connection = new Set(['connected', 'disconnected', 'login', 'loginFailed', 'kicked', 'rejected',
  'timedOut', 'limitReached', 'socketError', 'homeUnavailable', 'acceptError'])

function symbol(kind: string) {
  if (failures.has(kind)) return CircleAlert
  if (kind === 'upload') return ArrowDownLeft
  if (kind === 'download') return ArrowUpRight
  if (files.has(kind)) return Folder
  if (connection.has(kind)) return ['connected', 'login'].includes(kind) ? LogIn : LogOut
  return Server
}

const time = new Intl.DateTimeFormat('zh-CN', { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false })
const stamp = new Intl.DateTimeFormat('zh-CN', { month: '2-digit', day: '2-digit' })

export function LogList({ entries, compact }: { entries: LogEntry[]; compact?: boolean }) {
  return <ol className={'log-list' + (compact ? ' compact' : '')}>
    {entries.map(e => {
      const Icon = symbol(e.kind)
      const info = e.kind === 'startError' ? message(e.detail) : e.detail
      return <li key={e.id} className={failures.has(e.kind) ? 'failed' : ''}>
        <Icon />
        <div className="row-text">
          <div className="log-main"><span>{t('event.' + e.kind)}</span>
            {e.user && <small>{e.user}</small>}
            {e.peer && !compact && <small dir="ltr">{e.peer}</small>}
          </div>
          {info && <small dir="auto" className="log-detail">{info}</small>}
        </div>
        <time title={new Date(e.time).toLocaleString('zh-CN')}>
          {!compact && <span>{stamp.format(e.time)}</span>}{time.format(e.time)}
        </time>
      </li>
    })}
  </ol>
}

const categories = ['filterAll', 'filterConnection', 'filterFile', 'filterError'] as const
type Filter = typeof categories[number]
const categorySets = { filterConnection: connection, filterFile: files, filterError: failures }

export function Events() {
  const { snapshot: { events } } = useConsole()
  const [category, setCategory] = useState<Filter>('filterAll')
  const [query, setQuery] = useState('')
  const filtered = useMemo(() => {
    const keyword = query.trim().toLowerCase()
    return events.filter(e => (category === 'filterAll' || categorySets[category].has(e.kind))
      && [e.user, e.peer, e.detail, t('event.' + e.kind)].some(v => v.toLowerCase().includes(keyword)))
  }, [events, category, query])
  return <>
    <Header title={t('events')} subtitle={t('eventsHint')} />
    {!events.length ? <Empty icon={FileText} title={t('noEvents')} text={t('emptyEventsHint')} /> : <>
      <div className="filter-bar">
        <SearchBox value={query} onChange={setQuery} label={t('searchEvents')} />
        <Segments label={t('category')} value={category} options={categories} onChange={setCategory} />
      </div>
      {filtered.length ? <LogList entries={filtered} />
        : <FilterEmpty clear={() => { setQuery(''); setCategory('filterAll') }} />}
    </>}
  </>
}
