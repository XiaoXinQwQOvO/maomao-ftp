import { useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  Eye, EyeOff, Folder, FolderOpen, FolderPlus, Pencil, Plus, Trash2, UserRound, UserRoundPlus, Users,
} from 'lucide-react'
import { useConsole } from './console'
import { t } from './i18n'
import {
  Button, Checkbox, Empty, Field, FilterEmpty, Header, IconButton, Modal, NumberField,
  PathInput, SearchBox, Select, Toggle,
} from './ui'
import type { Account, Rights, Share } from './types'

const readOnly: Rights = {
  list: true, download: true, upload: false, overwrite: false, mkdir: false, rename: false, delete: false,
}
const presets: Record<string, Rights> = {
  readOnly,
  readWrite: { list: true, download: true, upload: true, overwrite: true, mkdir: true, rename: true, delete: true },
  deposit: { ...readOnly, list: false, download: false, upload: true },
}
const permissions = Object.keys(readOnly) as (keyof Rights)[]
const modes = [...Object.keys(presets), 'custom'].map(id => [id, t(id)] as [string, string])

function modeOf(value: Rights) {
  return Object.keys(presets).find(id => permissions.every(key => value[key] === presets[id][key])) || 'custom'
}

function matches(query: string, ...values: string[]) {
  return values.some(value => value.toLowerCase().includes(query.trim().toLowerCase()))
}

export function Shares() {
  const { profile, show, save, report } = useConsole()
  const [query, setQuery] = useState('')
  const [warning, setWarning] = useState<number | null>(null)
  const items = profile.shares.filter(s => matches(query, s.name, s.path))
  const add = () => show({ type: 'share' })
  const remove = (s: Share, inUse: boolean) => {
    if (inUse) { setWarning(s.id); return }
    show({ type: 'confirm', title: t('removeShareTitle', { name: s.name }), message: t('removeShareHint'),
      action: t('removeShare'), run: () => save({ kind: 'removeShare', id: s.id }, t('removed')) })
  }
  return <>
    <Header title={t('shares')} subtitle={t('sharesHint')}>
      {profile.shares.length > 0 && <Button kind="primary" icon={Plus} onClick={add}>{t('addShare')}</Button>}
    </Header>
    {!profile.shares.length ? <Empty icon={Folder} title={t('noShares')} text={t('noSharesHint')}>
      <Button kind="primary" icon={FolderPlus} onClick={add}>{t('addShare')}</Button>
    </Empty> : <>
      <SearchBox value={query} onChange={setQuery} label={t('searchShares')} />
      <div className="resource-list">
        {items.map(s => {
          const names = profile.users.filter(user => user.grants.some(g => g.shareId === s.id)).map(u => u.name)
          return <div className="resource" key={s.id}>
            <span className="resource-icon"><Folder /></span>
            <div className="row-text">
              <h3>{s.name}</h3>
              <span className="path" dir="ltr">{s.path}</span>
              <small>{names.length ? t('usedBy', { names: names.join('、') }) : t('unused')}</small>
              {s.id === warning && names.length > 0 && <small className="warning" role="alert">{t('shareInUse')}</small>}
            </div>
            <div className="row-actions">
              <IconButton icon={FolderOpen} label={t('openFolder')}
                onClick={() => void invoke('open_share', { id: s.id }).catch(report)} />
              <IconButton icon={Pencil} label={t('editShare')} onClick={() => show({ type: 'share', share: s })} />
              <IconButton className="destructive" icon={Trash2} label={t('removeShare')}
                onClick={() => remove(s, names.length > 0)} />
            </div>
          </div>
        })}
        {!items.length && <FilterEmpty clear={() => setQuery('')} />}
      </div>
    </>}
  </>
}

export function ShareEditor({ share }: { share?: Share }) {
  const { save, snapshot, profile } = useConsole()
  const [path, setPath] = useState(share?.path ?? '')
  const [name, setName] = useState(share?.name ?? '')
  const [named, setNamed] = useState(!!share)
  const setFolder = (value: string) => {
    setPath(value)
    if (!named) {
      const leaf = value.split(/[\\/]/).filter(Boolean).at(-1)
      setName(leaf && !leaf.endsWith(':') ? leaf : value ? t('autoName') : '')
    }
  }
  const inUse = share && snapshot.sessions.some(s =>
    profile.users.find(u => u.id === s.accountId)?.grants.some(g => g.shareId === share.id))
  return <Modal title={t(share ? 'editShare' : 'addShare')}
    submit={() => save({ kind: 'share', value: { id: share?.id ?? 0, name, path } }, t('shareSaved'))}>
    <PathInput folder value={path} onChange={setFolder} label={t('path')} />
    <Field label={t('folderName')} hint={t('nameHint')}>
      <input required value={name} placeholder={t('namePlaceholder')}
        onChange={e => { setNamed(true); setName(e.target.value) }} />
    </Field>
    {inUse && <small className="warning">{t('shareChanged')}</small>}
  </Modal>
}

export function UsersPage() {
  const { profile, show, save, report, snapshot } = useConsole()
  const [query, setQuery] = useState('')
  const hasFolder = profile.shares.length > 0
  const names = (user: Account) => user.grants.map(g => profile.shares.find(s => s.id === g.shareId)!.name)
  const items = profile.users.filter(u => matches(query, u.name, ...names(u)))
  const add = () => show({ type: hasFolder ? 'user' : 'share' })
  const remove = (u: Account) => show({
    type: 'confirm', title: t('removeUserTitle', { name: u.name }), message: t('removeUserHint'),
    action: t('removeUser'), run: () => save({ kind: 'removeUser', id: u.id }, t('removed')),
  })
  const enable = (user: Account, enabled: boolean) => {
    const run = () => save({ kind: 'enable', id: user.id, enabled }, t(enabled ? 'enabled' : 'disabled'))
    if (!enabled && snapshot.sessions.some(s => s.accountId === user.id)) {
      show({ type: 'confirm', title: t('disableTitle', { name: user.name }),
        message: t('disableHint'), action: t('disable'), run })
    } else void run().catch(report)
  }
  return <>
    <Header title={t('users')} subtitle={t('usersHint')}>
      {profile.users.length > 0 && <Button icon={Plus} kind="primary" onClick={add}>{t('addUser')}</Button>}
    </Header>
    {!profile.users.length ? <Empty icon={Users} title={t(hasFolder ? 'noUsers' : 'noShares')}
      text={t(hasFolder ? 'noUsersHint' : 'noSharesHint')}>
      <Button icon={hasFolder ? UserRoundPlus : FolderPlus} kind="primary" onClick={add}>
        {t(hasFolder ? 'addUser' : 'addShare')}
      </Button>
    </Empty> : <>
      <SearchBox value={query} onChange={setQuery} label={t('searchUsers')} />
      <div className="resource-list">
        {items.map(user => {
          const count = snapshot.sessions.filter(s => s.accountId === user.id).length
          return <div className="resource" key={user.id}>
            <span className="resource-icon"><UserRound /></span>
            <div className="row-text">
              <h3>{user.name}</h3>
              <span className="path">{names(user).join('、')}</span>
              <small className="meta">
                <span>{t(user.enabled ? 'enabled' : 'disabled')}</span>
                {user.anonymous && <span>{t('anonymousUser')}</span>}
                {count > 0 && <span>{t('sessionCount', { count })}</span>}
                {user.grants.length === 1 && <span>{t(modeOf(user.grants[0].rights))}</span>}
              </small>
            </div>
            <div className="row-actions">
              <Toggle compact label={t(user.enabled ? 'disable' : 'enable')} checked={user.enabled}
                onChange={v => enable(user, v)} />
              <IconButton icon={Pencil} label={t('editUser')} onClick={() => show({ type: 'user', user })} />
              <IconButton icon={Trash2} className="destructive" label={t('removeUser')} onClick={() => remove(user)} />
            </div>
          </div>
        })}
        {!items.length && <FilterEmpty clear={() => setQuery('')} />}
      </div>
    </>}
  </>
}

function GrantEditor({ share, rights, anonymous, onChange }: {
  share: Share; rights?: Rights; anonymous: boolean; onChange: (value?: Rights) => void
}) {
  const [custom, setCustom] = useState(rights ? modeOf(rights) === 'custom' : false)
  const mode = anonymous ? 'readOnly' : custom ? 'custom' : modeOf(rights ?? readOnly)
  const select = (value: string) => {
    setCustom(value === 'custom')
    if (value !== 'custom') onChange(presets[value])
  }
  const update = (key: keyof Rights, checked: boolean) => {
    setCustom(true)
    const next = { ...rights!, [key]: checked }
    if (key === 'upload' && !checked) next.overwrite = false
    onChange(next)
  }
  return <div className="grant">
    <div className="grant-top">
      <Checkbox label={share.name} checked={!!rights}
        onChange={selected => { setCustom(false); onChange(selected ? readOnly : undefined) }} />
      {rights && <Select value={mode} options={modes} label={t('rightsLabel', { name: share.name })}
        disabled={anonymous} onChange={select} />}
    </div>
    {rights && mode !== 'deposit' && mode !== 'readOnly' && <div className="permission-grid">
      {permissions.map(key =>
        <Checkbox key={key} label={t('right.' + key)} checked={rights[key]}
          disabled={key === 'overwrite' && !rights.upload}
          onChange={checked => update(key, checked)} />
      )}
    </div>}
    {rights && mode === 'deposit' && <small>{t('depositHint')}</small>}
  </div>
}

export function UserEditor({ user }: { user?: Account }) {
  const { profile, save, snapshot } = useConsole()
  const [value, setValue] = useState<Account>(() => user ?? {
    id: 0, name: '', enabled: true, anonymous: false, maxSessions: 0, uploadKib: 0, downloadKib: 0,
    grants: profile.shares.length === 1 ? [{ shareId: profile.shares[0].id, rights: readOnly }] : [],
  })
  const [password, setPassword] = useState('')
  const [visible, setVisible] = useState(false)
  const update = (fields: Partial<Account>) => setValue(current => ({ ...current, ...fields }))
  const setGrant = (shareId: number, rights?: Rights) => {
    const grants = value.grants.filter(grant => grant.shareId !== shareId)
    if (rights) grants.push({ shareId, rights })
    update({ grants })
  }
  const usernameAvailable = !profile.users.some(u => u.anonymous && u.id !== value.id)
  const current = user && snapshot.sessions.some(s => s.accountId === user.id)
  const submit = async () => {
    await save({ kind: 'user', value, password: value.anonymous ? '' : password }, t('userSaved'))
  }
  return <Modal wide title={t(user ? 'editUser' : 'addUser')} submit={submit}>
    <div className="form-group">
      {usernameAvailable && !user && <Toggle label={t('anonymous')} checked={value.anonymous}
        onChange={anonymous => update({ anonymous })} />}
      {value.anonymous
        ? <small className="warning">{t('guestHint')}</small>
        : <div className="fields two">
          <Field label={t('username')}>
            <input required value={value.name} autoComplete="off" placeholder={t('userPlaceholder')}
              onChange={e => update({ name: e.target.value })} />
          </Field>
          <div className="field">
            <label htmlFor="password">{t('password')}</label>
            <div className="with-button">
              <input id="password" required={!user} type={visible ? 'text' : 'password'}
                placeholder={t(user ? 'keepPassword' : 'passwordHint')} autoComplete="new-password"
                value={password} onChange={e => setPassword(e.target.value)} />
              <IconButton icon={visible ? EyeOff : Eye} label={t(visible ? 'hidePassword' : 'showPassword')}
                onClick={() => setVisible(!visible)} />
            </div>
          </div>
        </div>}
      <Toggle label={t('enable')} checked={value.enabled} onChange={enabled => update({ enabled })} />
    </div>
    <section className="form-group">
      <h3>{t('permissionTitle')}</h3>
      <small>{t('rootHint')}</small>
      <div className="grants">{profile.shares.map(share =>
        <GrantEditor key={share.id} share={share} anonymous={value.anonymous}
          rights={value.grants.find(grant => grant.shareId === share.id)?.rights}
          onChange={rights => setGrant(share.id, rights)} />)}
      </div>
    </section>
    <section className="form-group">
      <h3>{t('connectionLimits')}</h3>
      <div className="fields three">
        <NumberField label={t('maxSessions')} value={value.maxSessions} onChange={maxSessions => update({ maxSessions })} />
        <NumberField label={t('uploadLimit')} value={value.uploadKib} onChange={uploadKib => update({ uploadKib })} />
        <NumberField label={t('downloadLimit')} value={value.downloadKib} onChange={downloadKib => update({ downloadKib })} />
      </div>
      <small>{t('noLimitHint')}</small>
      {current && <small className="warning">{t('userChanged')}</small>}
    </section>
  </Modal>
}

