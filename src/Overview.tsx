import { useEffect, useState, type PointerEvent } from 'react'
import {
  ArrowDownLeft, ArrowUpRight, Check, ChevronRight, CircleCheck, CirclePause, Copy,
  EthernetPort, FolderPlus, Globe, Laptop, Link2, Network, Play, RefreshCw, Settings2,
  Square, UserRoundPlus, Users,
} from 'lucide-react'
import { useConsole } from './console'
import { address, amount, elapsed, message, parts, scope, t } from './i18n'
import { Button, Header, IconButton, Modal } from './ui'
import { LogList } from './Activity'
import type { Traffic } from './types'

function Island() {
  return <svg className="island" viewBox="0 0 336 170" aria-hidden="true" fill="none"
    strokeLinecap="round" strokeLinejoin="round">
    <circle className="wash" cx="209" cy="87" r="50" />
    <g className="distant">
      <path d="M22 103q15-1 25 0c-2-10 9-13 15-10 3-14 25-14 28 1 9-4 17 1 17 8l16 .2M263 81l10-.3c.5-7 8-9 12-6 4-11 19-9 20 2q10-2 11 4l9 .2" />
      <path d="M7 142q33-1 77-.2M244 141q33 1 82 0m-215 11 17-.3m-50-3.5 19-.2m129 6q12-.5 27-.2m18-6.8 22-.4" />
    </g>
    <g className="ink">
      <path className="paper" d="M84 141q4-9 19-9 3-7 15-6 6-10 22-8 9-8 20-6 16-13 34-2 15-4 25 10 11-2 18 8 16 0 22 13-86 2-175 0Z" />
      <path d="M84 141q26 1 48-.2m-17 6q29 2 53 0m31-1q24 .7 31-.3m-74 9q20 .5 31 0m-67-24 5-1m105 3 6 1" />
      <path className="paper" d="M151 122l7-59 23 .5 6 58.5c-8 4-28 4-36 0Z" />
      <path className="brand-fill" d="M156.5 77q13 3 26 .1l1.6 14q-12 3-29 0Zm-3.2 29q17 4 31.8 0l1.8 15.8c-9 4-27 4-36 0Z" />
      <path className="paper" d="M154 64.5q13 2.5 31 0l-.2-4q-14 1-30 0Zm5-4V46l21-.5.2 15M169 47v13" />
      <path className="brand-fill" d="M155 46q15 2 29-.5L169 35Z" />
      <path d="M169 35v-8m-1 46h3m-2 24v4m-4 23 1-9q3-5 7 0l.6 9M193 119l13-11 13 11m-22-3 .1 12 18-.1v-12m-11 11v-6h4v6" />
      <path d="M118 127v-20m-8 11 8-15 8 14-5-2 7 8-10-1-10 1 6-8Zm16 2v-14m-5 7 5-11 6 10-3-1 4 6-13 .3 4-6" />
      <path d="M66 139h10m61-6 4-1m60 2 6 .5m-15-6 2 .3m-109-70 6 2 4-5m8 12 5 3 6-4" />
    </g>
    <g className="flight">
      <path strokeDasharray="3 6" d="M20 81C22 47 54 28 83 36c28 8 26 32 43 27 19-6 4-36-8-24-8 8 16 21 31 12M187 53q33 11 69-15" />
      <path className="paper" d="m259 31 45-15-18 36-9-14Z" />
      <path className="brand-fill" d="m277 38 27-22-22 26-6 6Z" />
      <path d="m276 48 7-5" />
    </g>
  </svg>
}

const empty: Traffic = { received: 0, sent: 0 }

function Metric({ bytes, rate = false }: { bytes: number; rate?: boolean }) {
  const [value, unit] = parts(bytes, rate)
  return <span className="metric" dir="ltr">{value}<span className="unit">{unit}</span></span>
}

function Chart({ series }: { series: Traffic[] }) {
  const [cursor, setCursor] = useState<number | null>(null)
  const data: Traffic[] = [...Array(60 - series.length).fill(empty), ...series]
  const high = Math.max(1, ...series.flatMap(v => [v.received, v.sent]))
  const y = (n: number) => 96 - n / high * 84
  const x = (index: number) => index * 10
  const line = (key: keyof Traffic) => data.map((v, i) => x(i) + ',' + y(v[key])).join(' ')
  const move = (e: PointerEvent<HTMLDivElement>) => {
    const bounds = e.currentTarget.getBoundingClientRect()
    setCursor(Math.min(59, Math.max(60 - series.length, Math.round((e.clientX - bounds.left) / bounds.width * 59))))
  }
  const hit = cursor === null ? undefined : data[cursor]
  return <div className="chart-wrap">
    <div className="plot" onPointerMove={series.length ? move : undefined} onPointerLeave={() => setCursor(null)}>
      <svg viewBox="0 0 590 100" preserveAspectRatio="none" role="img" aria-label={t('trafficChart')}>
        <path className="grid-lines" d="M0 12H590M0 54H590M0 96H590" />
        {series.length > 0 && <>
          <polyline className="line-receive" points={line('received')} />
          <polyline className="line-send" points={line('sent')} />
        </>}
        {cursor !== null && <path className="cursor-line" d={'M' + x(cursor) + ' 0V98'} />}
      </svg>
      {cursor !== null && hit && <div className="chart-tooltip" style={{
        insetInlineStart: (cursor / 59 * 100) + '%',
        transform: 'translateX(-' + (cursor / 59 * 100) + '%)',
      }}>
        <small>{cursor === 59 ? t('now') : t('secondsAgo', { seconds: 59 - cursor })}</small>
        <span><ArrowDownLeft />{t('receiveRate')} {amount(hit.received, true)}</span>
        <span><ArrowUpRight />{t('sendRate')} {amount(hit.sent, true)}</span>
      </div>}
    </div>
    <div className="chart-axis">
      <span>{t('secondsAgo', { seconds: 60 })}</span><span>{t('secondsAgo', { seconds: 30 })}</span>
      <span>{t('now')}</span>
    </div>
  </div>
}

function TrafficPanel() {
  const { snapshot: s, profile, navigate } = useConsole()
  const current = s.running ? s.series.at(-1) ?? empty : empty
  return <section className="traffic">
    <div className={'hero' + (s.running ? ' live' : '')}>
      <div className="reading">
        <h2>{t('transferRate')}</h2>
        <Metric rate bytes={current.received + current.sent} />
      </div>
      {s.running ? <div className="legend">
        <span><ArrowDownLeft />{t('receiveRate')} <b>{amount(current.received, true)}</b></span>
        <span><ArrowUpRight />{t('sendRate')} <b>{amount(current.sent, true)}</b></span>
      </div> : <Island />}
    </div>
    {s.running && <Chart series={s.series} />}
    <div className="stats">
      <button type="button" onClick={() => navigate('sessions')}>
        <span className="stat-label"><Users />{t('connectionCount')}<ChevronRight className="next" /></span>
        <span className="metric">{s.sessions.length}<span className="unit">/ {profile.network.maxConnections}</span></span>
      </button>
      <div>
        <span className="stat-label"><ArrowDownLeft />{t('received')}</span>
        <Metric bytes={s.totals.received} />
      </div>
      <div>
        <span className="stat-label"><ArrowUpRight />{t('sent')}</span>
        <Metric bytes={s.totals.sent} />
      </div>
    </div>
  </section>
}

function Setup() {
  const { profile, show, navigate } = useConsole()
  const { shares, users } = profile
  const active = users.filter(u => u.enabled).length
  const steps = [
    {
      title: 'chooseHome', icon: FolderPlus, done: shares.length > 0,
      hint: shares.length ? t('shareTotal', { count: shares.length }) : t('chooseHomeHint'),
      run: () => shares.length ? navigate('shares') : show({ type: 'share' }),
    },
    {
      title: users.length && !active ? 'enableAccount' : 'createAccount',
      icon: UserRoundPlus, done: active > 0, disabled: !shares.length,
      hint: active ? t('userTotal', { count: active }) : t(users.length ? 'enableHint' : 'createAccountHint'),
      run: () => users.length ? navigate('users') : show({ type: 'user' }),
    },
  ]
  return <section className="setup">
    <div className="section-title">
      <h2>{t(active ? 'ready' : 'setup')}</h2>
      <small>{t('setupDone', { done: steps.filter(step => step.done).length, total: steps.length })}</small>
    </div>
    {steps.map(({ icon: Icon, title, done, hint, run, disabled }) =>
      <button key={title} type="button" className="setup-row" disabled={disabled} onClick={run}>
        <span className="step-icon">{done ? <CircleCheck /> : <Icon />}</span>
        <span className="row-text">{t(title)}<small>{hint}</small></span>
        <ChevronRight />
      </button>
    )}
  </section>
}

function NetworkStrip() {
  const { profile, show, navigate, snapshot } = useConsole()
  const { host, port, encryption } = profile.network
  const access = scope(host)
  return <div className="network-strip">
    <button className="address-link" type="button" title={t('endpoints')} onClick={() => show({ type: 'endpoints' })}>
      <span className="network-symbol">{access === 'localScope' ? <Laptop /> : <Network />}</span>
      <span className="row-text">
        <span className="numeric" dir="ltr">{address(host, port)}</span>
        <small>{t(access)}<span className="divider" />{t(encryption === 'optional' ? 'optionalTls' : encryption)}</small>
      </span>
    </button>
    {snapshot.running
      ? <Button kind="link" icon={Link2} onClick={() => show({ type: 'endpoints' })}>{t('endpoints')}</Button>
      : <IconButton icon={Settings2} label={t('changeScope')} onClick={() => navigate('settings')} />}
  </div>
}

export function Overview() {
  const { snapshot, profile, toggleServer, busy, navigate } = useConsole()
  const { running, startedAt, events } = snapshot
  const ready = profile.users.some(u => u.enabled)
  const failure = !running && events.find(item => ['startError', 'started', 'stopped'].includes(item.kind))
  const showSetup = !running && (!ready || !events.length || (failure && failure.kind === 'startError'))
  return <>
    <Header title={t('overviewTitle')}>
      <div className="actions">
        <span className={'server-state' + (running ? ' active' : '')}>
          {running ? <CircleCheck /> : <CirclePause />}
          {running && startedAt ? t('elapsed', { time: elapsed(startedAt) }) : t('stopped')}
        </span>
        <Button kind={running ? 'secondary' : 'primary'} icon={running ? Square : Play}
          onClick={toggleServer} busy={busy} disabled={!running && !ready}>
          {t(running ? 'stop' : 'start')}
        </Button>
      </div>
    </Header>
    <NetworkStrip />
    {failure && failure.kind === 'startError' && <p className="error" role="alert">{message(failure.detail)}</p>}
    <TrafficPanel />
    {showSetup ? <Setup /> : <section>
      <div className="section-title"><h2>{t('recent')}</h2>
        <Button kind="link" onClick={() => navigate('events')}>{t('allEvents')}<ChevronRight /></Button>
      </div>
      <LogList entries={events.slice(0, 5)} compact />
    </section>}
  </>
}

export function Endpoints() {
  const { profile, addresses, refreshAddresses, navigate } = useConsole()
  const [copied, setCopied] = useState('')
  const [error, setError] = useState('')
  const { host, port, publicIp, encryption } = profile.network
  const access = scope(host)
  const local = host === '::' ? '::1' : '127.0.0.1'
  const hosts = access === 'allScope' ?
    [local, ...addresses.filter(ip => ip.includes(':') === (host === '::'))] : [host]
  const refresh = () => { void refreshAddresses().catch(e => setError(message(e))) }
  useEffect(() => { void refreshAddresses().catch(e => setError(message(e))) }, [refreshAddresses])
  const copy = async (value: string) => {
    try {
      await navigator.clipboard.writeText(value)
      setCopied(value)
      setError('')
    } catch { setError(t('copyFailed')) }
  }
  return <Modal title={t('endpoints')}>
    <p>{t('endpointHint')}</p>
    <div className="address-list">
      {hosts.map(ip => {
        const value = 'ftp://' + address(ip, port)
        return <div className="address-row" key={ip}>
          {scope(ip) === 'localScope' ? <Laptop /> : <EthernetPort />}
          <div className="row-text">
            <small>{t(scope(ip) === 'localScope' ? 'localAddress' : 'networkAddress')}</small>
            <span dir="ltr">{value}</span>
          </div>
          <IconButton icon={copied === value ? Check : Copy} label={t('copyAddress')} onClick={() => void copy(value)} />
        </div>
      })}
      {publicIp && access !== 'localScope' && <div className="address-row">
        <Globe /><div className="row-text"><small>{t('publicIp')}</small><span dir="ltr">{publicIp}</span></div>
      </div>}
    </div>
    <div className="short-stack">
      {copied && <small role="status" className="accent-text">{t('copied')}</small>}
      {error && <span className="error" role="alert">{error}</span>}
      <p>{t(access === 'localScope' ? 'lanHint' : 'networkHint')}</p>
      <p className={encryption === 'required' ? '' : 'warning'}>{t(encryption + 'Hint')}</p>
    </div>
    <div className="actions">
      <Button icon={RefreshCw} kind="ghost" onClick={refresh}>{t('refreshAdapters')}</Button>
      <Button onClick={() => navigate('settings')}>{t('editSettings')}</Button>
    </div>
  </Modal>
}
