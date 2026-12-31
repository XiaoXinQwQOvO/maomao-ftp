export type Page = 'overview' | 'shares' | 'users' | 'sessions' | 'events' | 'settings'
export type Encryption = 'plain' | 'optional' | 'required'

export interface Network {
  host: string
  port: number
  passiveStart: number
  passiveEnd: number
  publicIp: string | null
  activeMode: boolean
  idleSeconds: number
  maxConnections: number
  encryption: Encryption
  certificate: string
  privateKey: string
  allow: string[]
  deny: string[]
}

export interface Preferences {
  startServer: boolean
  closeToTray: boolean
}

export interface Share {
  id: number
  name: string
  path: string
}

export interface Rights {
  list: boolean
  download: boolean
  upload: boolean
  overwrite: boolean
  mkdir: boolean
  rename: boolean
  delete: boolean
}

export interface Grant {
  shareId: number
  rights: Rights
}

export interface Account {
  id: number
  name: string
  enabled: boolean
  anonymous: boolean
  grants: Grant[]
  maxSessions: number
  uploadKib: number
  downloadKib: number
}

export interface Profile {
  network: Network
  preferences: Preferences
  users: Account[]
  shares: Share[]
}

export type Change =
  | { kind: 'share'; value: Share }
  | { kind: 'user'; value: Account; password: string }
  | { kind: 'removeShare' | 'removeUser'; id: number }
  | { kind: 'enable'; id: number; enabled: boolean }
  | { kind: 'network'; value: Network }
  | { kind: 'preferences'; value: Preferences }

export interface Traffic {
  received: number
  sent: number
}

export interface Session {
  id: number
  peer: string
  accountId: number | null
  user: string
  openedAt: number
  secure: boolean
  activity: 'login' | 'idle' | 'listing' | 'upload' | 'download'
  path: string
  transferred: number
  size: number | null
  totals: Traffic
  speed: Traffic
}

export interface LogEntry {
  id: number
  time: number
  kind: string
  user: string
  peer: string
  detail: string
}

export interface Snapshot {
  running: boolean
  startedAt: number | null
  sessions: Session[]
  totals: Traffic
  series: Traffic[]
  events: LogEntry[]
}

export interface Desktop {
  profile: Profile
  addresses: string[]
  launchOnLogin: boolean
  snapshot: Snapshot
}

export type Overlay =
  | { type: 'share'; share?: Share }
  | { type: 'user'; user?: Account }
  | { type: 'endpoints' }
  | { type: 'confirm'; title: string; message: string; action: string; run: () => Promise<void> }
