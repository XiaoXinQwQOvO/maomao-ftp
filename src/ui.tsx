import {
  Check, ChevronDown, CircleAlert, FolderOpen, LoaderCircle, Search, X,
  type LucideIcon,
} from 'lucide-react'
import {
  useId, useLayoutEffect, useRef, useState,
  type ButtonHTMLAttributes, type FormEvent, type ReactNode,
} from 'react'
import { open } from '@tauri-apps/plugin-dialog'
import { useConsole } from './console'
import { message, t } from './i18n'

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  icon?: LucideIcon
  kind?: 'primary' | 'secondary' | 'ghost' | 'danger' | 'link'
  busy?: boolean
}

export function Button({ kind = 'secondary', icon: Icon, busy, children, className = '',
  type = 'button', disabled, ...props }: ButtonProps) {
  return (
    <button {...props} type={type} className={'button ' + kind + ' ' + className}
      disabled={disabled || busy} aria-busy={busy}>
      {busy ? <LoaderCircle className="spin" /> : Icon && <Icon />}
      {children}
    </button>
  )
}

export function IconButton({ icon: Icon, label, className = '', ...props }:
  ButtonHTMLAttributes<HTMLButtonElement> & { icon: LucideIcon; label: string }) {
  return <button type="button" {...props} aria-label={label} title={label}
    className={'icon-button ' + className}><Icon /></button>
}

export function Header({ title, subtitle, children }:
  { title: string; subtitle?: ReactNode; children?: ReactNode }) {
  return <header className="page-header">
    <div className="header-row">
      <h1>{title}</h1>
      {children}
    </div>
    {subtitle && <div className="subtitle">{subtitle}</div>}
  </header>
}

export function Empty({ icon: Icon, title, text, children }:
  { icon: LucideIcon; title: string; text: string; children?: ReactNode }) {
  return <div className="empty">
    <div className="empty-symbol"><Icon /></div>
    <h2>{title}</h2><p>{text}</p>
    {children}
  </div>
}

export function FilterEmpty({ clear }: { clear: () => void }) {
  return <Empty icon={Search} title={t('noMatches')} text={t('changeFilter')}>
    <Button kind="link" onClick={clear}>{t('clearFilter')}</Button>
  </Empty>
}

export function SearchBox({ value, onChange, label }:
  { value: string; onChange: (s: string) => void; label: string }) {
  return <div className="search-box">
    <Search />
    <input type="text" value={value} placeholder={label} aria-label={label}
      onChange={e => onChange(e.target.value)} />
    {value && <IconButton icon={X} label={t('clearFilter')} onClick={() => onChange('')} />}
  </div>
}

export function Field({ label, hint, children, className = '' }:
  { label: string; hint?: string; children: ReactNode; className?: string }) {
  return <label className={'field ' + className}>
    <span>{label}</span>
    {children}
    {hint && <small>{hint}</small>}
  </label>
}

export function NumberField({ label, value, onChange, minimum = 0, maximum = 4294967295 }:
  { label: string; value: number; onChange: (value: number) => void; minimum?: number; maximum?: number }) {
  return <Field label={label}>
    <input type="number" required value={Number.isNaN(value) ? '' : value} dir="ltr"
      min={minimum} max={maximum} onChange={e => onChange(e.target.valueAsNumber)} />
  </Field>
}

export function Select({ value, options, onChange, label, disabled }: {
  value: string
  options: [string, string][]
  onChange: (value: string) => void
  label?: string
  disabled?: boolean
}) {
  return <span className="select-box">
    <select value={value} onChange={e => onChange(e.target.value)} aria-label={label} disabled={disabled}>
      {options.map(([id, text]) => <option key={id} value={id}>{text}</option>)}
    </select>
    <ChevronDown />
  </span>
}

export function Segments<T extends string>({ label, options, value, onChange }: {
  label: string
  options: readonly T[]
  value: T
  onChange: (id: T) => void
}) {
  return <div className="segments" role="group" aria-label={label}>
    {options.map(id => <button key={id} type="button" aria-pressed={value === id}
      onClick={() => onChange(id)}>{t(id)}</button>)}
  </div>
}

export function Toggle({ label, checked, onChange, disabled, hint, compact }: {
  label: string
  checked: boolean
  onChange: (next: boolean) => void
  disabled?: boolean
  hint?: string
  compact?: boolean
}) {
  return <button type="button" className={compact ? 'toggle compact' : 'toggle'} role="switch"
    aria-label={label} title={compact ? label : undefined} aria-checked={checked}
    onClick={() => onChange(!checked)} disabled={disabled}>
    {!compact && <span className="row-text">{label}{hint && <small>{hint}</small>}</span>}
    <span className="switch" aria-hidden="true" />
  </button>
}

export function Checkbox({ label, checked, onChange, disabled }: {
  label: string
  checked: boolean
  onChange: (checked: boolean) => void
  disabled?: boolean
}) {
  return <label className="checkbox">
    <input type="checkbox" checked={checked} disabled={disabled} onChange={e => onChange(e.target.checked)} />
    <span><Check /></span><span>{label}</span>
  </label>
}

export function PathInput({ folder, value, label, hint, onChange }:
  { folder?: boolean; value: string; label: string; hint?: string; onChange: (path: string) => void }) {
  const id = useId()
  const [error, setError] = useState('')
  const select = async () => {
    setError('')
    try {
      const result = await open({ directory: !!folder, multiple: false, title: label })
      if (typeof result === 'string') onChange(result)
    } catch (e) { setError(message(e)) }
  }
  return <div className="field">
    <label htmlFor={id}>{label}</label>
    <div className="with-button">
      <input id={id} required dir="ltr" value={value} placeholder={t(folder ? 'pathHint' : 'selectFile')}
        onChange={e => onChange(e.target.value)} />
      <IconButton icon={FolderOpen} label={t(folder ? 'selectFolder' : 'selectFile')} onClick={select} />
    </div>
    {hint && <small>{hint}</small>}
    {error && <span className="error" role="alert">{error}</span>}
  </div>
}

export function Modal({ title, children, submit, action = t('save'), danger = false, wide = false }:
  { title: string; children: ReactNode; submit?: () => Promise<void>; action?: string; danger?: boolean; wide?: boolean }) {
  const { show } = useConsole()
  const dialog = useRef<HTMLDialogElement>(null)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const id = useId()
  useLayoutEffect(() => {
    const el = dialog.current!
    el.showModal()
    return () => el.close()
  }, [])
  const close = () => { if (!busy) show(null) }
  const save = async (e: FormEvent) => {
    e.preventDefault()
    if (!submit || busy) return
    setBusy(true)
    setError('')
    try {
      await submit()
      show(null)
    } catch (error) {
      setError(message(error))
      setBusy(false)
    }
  }
  return <dialog ref={dialog} aria-labelledby={id} className={wide ? 'wide' : ''}
    onCancel={e => { e.preventDefault(); close() }}>
    <form onSubmit={save} autoComplete="off">
      <header className="modal-header">
        <h2 id={id}>{title}</h2>
        <IconButton icon={X} label={t('close')} onClick={close} disabled={busy} />
      </header>
      <div className="modal-body">
        <fieldset disabled={busy} className="stack">{children}</fieldset>
      </div>
      {submit && <footer className="modal-footer">
        {error && <span className="error" role="alert"><CircleAlert />{error}</span>}
        <div className="actions">
          <Button kind="ghost" onClick={close} disabled={busy}>{t('cancel')}</Button>
          <Button kind={danger ? 'danger' : 'primary'} type="submit" busy={busy}>{action}</Button>
        </div>
      </footer>}
    </form>
  </dialog>
}
