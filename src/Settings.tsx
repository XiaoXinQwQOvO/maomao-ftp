import { useEffect, useState, type FormEvent } from 'react'
import { RefreshCw, Square } from 'lucide-react'
import { useConsole } from './console'
import { message, scope, t } from './i18n'
import type { Encryption, Network } from './types'
import {
  Button, Field, Header, IconButton, NumberField, PathInput, Segments, Select, Toggle,
} from './ui'

const sections = ['settingNetwork', 'settingAccess', 'settingApp'] as const
type Section = typeof sections[number]

function DesktopSettings() {
  const { profile: { preferences }, save, launchOnLogin, setLaunch, theme, setTheme, report } = useConsole()
  const [pending, setPending] = useState(false)
  const change = async (key: keyof typeof preferences | 'launchOnLogin', value: boolean) => {
    setPending(true)
    try {
      if (key === 'launchOnLogin') await setLaunch(value)
      else await save({ kind: 'preferences', value: { ...preferences, [key]: value } })
    } catch (error) { report(error) }
    finally { setPending(false) }
  }
  return <div className="settings-form">
    <section className="settings-section">
      <h2>{t('desktop')}</h2>
      <div className="option-list">
        <Toggle label={t('launchOnLogin')} checked={launchOnLogin} disabled={pending}
          onChange={value => void change('launchOnLogin', value)} />
        <Toggle label={t('startServer')} checked={preferences.startServer} disabled={pending}
          onChange={value => void change('startServer', value)} />
        <Toggle label={t('closeToTray')} checked={preferences.closeToTray} hint={t('trayHint')} disabled={pending}
          onChange={value => void change('closeToTray', value)} />
      </div>
    </section>
    <section className="settings-section">
      <h2>{t('appearance')}</h2>
      <Segments options={['system', 'light', 'dark'] as const} value={theme} label={t('theme')} onChange={setTheme} />
    </section>
  </div>
}

function ipRules(input: string) {
  return input.split(/\s+/).filter(Boolean)
}

function NetworkSettings({ access }: { access: boolean }) {
  const { profile, save, snapshot, toggleServer, busy, addresses, refreshAddresses, report } = useConsole()
  const [value, setValue] = useState(profile.network)
  const [allow, setAllow] = useState(value.allow.join('\n'))
  const [deny, setDeny] = useState(value.deny.join('\n'))
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  const update = (fields: Partial<Network>) => setValue(current => ({ ...current, ...fields }))
  const current = scope(value.host)
  const ipv4 = !value.host.includes(':')
  const hosts: [string, string][] = [
    ['127.0.0.1', t('localScope') + ' (127.0.0.1)'],
    ['0.0.0.0', t('allV4') + ' (0.0.0.0)'],
    ...addresses.filter(ip => !ip.includes(':')).map(ip => [ip, ip] as [string, string]),
    ['::1', t('localV6') + ' (::1)'], ['::', t('allV6') + ' (::)'],
    ...addresses.filter(ip => ip.includes(':')).map(ip => [ip, ip] as [string, string]),
  ]
  if (!hosts.some(([id]) => id === value.host)) hosts.push([value.host, value.host])

  useEffect(() => { void refreshAddresses().catch(report) }, [refreshAddresses, report])
  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setError('')
    const publicIp = ipv4 && current !== 'localScope' ? value.publicIp?.trim() || null : null
    if (publicIp && (publicIp.split('.').length !== 4 ||
      publicIp.split('.').some(v => !/^(0|[1-9]\d{0,2})$/.test(v) || Number(v) > 255))) {
      setError(t('badPublicIp'))
      return
    }
    if ([value.port, value.passiveStart, value.passiveEnd].some(v => !Number.isInteger(v) || v < 1 || v > 65535)) {
      setError(t('badPorts'))
      return
    }
    if ([value.idleSeconds, value.maxConnections].some(v => !Number.isInteger(v) || v < 1)) {
      setError(t('badLimit'))
      return
    }
    const draft = { ...value, publicIp, allow: ipRules(allow), deny: ipRules(deny) }
    setPending(true)
    try { await save({ kind: 'network', value: draft }) }
    catch (error) { setError(message(error)) }
    finally { setPending(false) }
  }
  return <form className="settings-form" onSubmit={submit}>
    {snapshot.running && <div className="stop-notice">
      <p className="warning">{t('stopFirst')}</p>
      <Button icon={Square} busy={busy} onClick={toggleServer}>{t('stop')}</Button>
    </div>}
    <fieldset disabled={snapshot.running || pending}>
      {access ? <>
        <section className="settings-section">
          <h2>{t('encryption')}</h2>
          <Select value={value.encryption} label={t('encryption')}
            options={[['plain', t('plain')], ['optional', t('optionalTls')], ['required', t('required')]]}
            onChange={v => update({ encryption: v as Encryption })} />
          {value.encryption !== 'required' && <small className="warning">{t('plainHint')}</small>}
          {value.encryption !== 'plain' && <>
            <small>{t('tlsHint')}</small>
            <PathInput label={t('certificate')} value={value.certificate} onChange={certificate => update({ certificate })} />
            <PathInput label={t('privateKey')} value={value.privateKey} onChange={privateKey => update({ privateKey })} />
          </>}
        </section>
        <section className="settings-section">
          <h2>{t('ipRules')}</h2>
          <small>{t('ipHint')}</small>
          <div className="fields two">
            <Field label={t('allow')}>
              <textarea rows={4} value={allow} dir="ltr" spellCheck={false} placeholder={t('allowPlaceholder')}
                onChange={e => setAllow(e.target.value)} />
            </Field>
            <Field label={t('deny')}>
              <textarea rows={4} value={deny} dir="ltr" spellCheck={false} placeholder={t('denyPlaceholder')}
                onChange={e => setDeny(e.target.value)} />
            </Field>
          </div>
        </section>
      </> : <>
        <section className="settings-section">
          <h2>{t('listening')}</h2>
          <div className="fields address-fields">
            <div className="field">
              <span>{t('bindHost')}</span>
              <div className="host-select">
                <Select value={value.host} label={t('bindHost')} options={hosts} onChange={host => update({ host })} />
                <IconButton icon={RefreshCw} label={t('refreshAdapters')}
                  onClick={() => void refreshAddresses().catch(report)} />
              </div>
            </div>
            <NumberField label={t('port')} value={value.port} minimum={1} maximum={65535}
              onChange={port => update({ port })} />
          </div>
          {current === 'localScope' ? <small>{t('localOnly')}</small> :
            value.encryption !== 'required' && <small className="warning">{t('plainHint')}</small>}
          <div className="fields two">
            <NumberField label={t('maxConnections')} value={value.maxConnections} minimum={1} maximum={65535}
              onChange={maxConnections => update({ maxConnections })} />
            <NumberField label={t('idleSeconds')} value={value.idleSeconds} minimum={1}
              onChange={idleSeconds => update({ idleSeconds })} />
          </div>
        </section>
        <section className="settings-section">
          <h2>{t('passive')}</h2>
          <div className="fields two">
            <NumberField label={t('portMin')} value={value.passiveStart} minimum={1} maximum={65535}
              onChange={passiveStart => update({ passiveStart })} />
            <NumberField label={t('portMax')} value={value.passiveEnd} minimum={1} maximum={65535}
              onChange={passiveEnd => update({ passiveEnd })} />
          </div>
          <small>{t('passiveHint')}</small>
          {ipv4 && current !== 'localScope' && <Field label={t('publicIp')} hint={t('publicIpHint')}>
            <input dir="ltr" value={value.publicIp ?? ''} placeholder={t('optional')}
              onChange={e => update({ publicIp: e.target.value || null })} />
          </Field>}
          <Toggle label={t('activeMode')} hint={t('activeHint')} checked={value.activeMode}
            onChange={activeMode => update({ activeMode })} />
        </section>
      </>}
      {!snapshot.running && <div className="save-settings">
        {error && <span className="error" role="alert">{error}</span>}
        <Button type="submit" kind="primary" busy={pending}>{t('saveNetwork')}</Button>
      </div>}
    </fieldset>
  </form>
}

export function Settings() {
  const [tab, setTab] = useState<Section>('settingNetwork')
  return <>
    <Header title={t('settings')} />
    <Segments options={sections} label={t('settings')} value={tab} onChange={setTab} />
    <div hidden={tab === 'settingApp'}><NetworkSettings access={tab === 'settingAccess'} /></div>
    {tab === 'settingApp' && <DesktopSettings />}
  </>
}
