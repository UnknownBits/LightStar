const BASE = '/api'

let tokenProvider: () => string = () => ''
let tokenSetter: (token: string) => void = () => {}
let refreshHandler: () => Promise<string | null> = async () => null
let refreshing: Promise<string | null> | null = null

/** 由 main.ts 注入，避免 api 与 store 循环依赖。 */
export function setTokenProvider(fn: () => string) {
  tokenProvider = fn
}

export function setTokenSetter(fn: (token: string) => void) {
  tokenSetter = fn
}

export function setRefreshHandler(fn: () => Promise<string | null>) {
  refreshHandler = fn
}

/** 读取 JWT payload 的过期时间（秒）。 */
function tokenExp(token: string): number {
  try {
    const payload = token.split('.')[1]
    if (!payload) return 0
    const base64 = payload.replace(/-/g, '+').replace(/_/g, '/')
    const json = JSON.parse(atob(base64)) as { exp?: number }
    return json.exp ?? 0
  } catch {
    return 0
  }
}

/** 单一飞行刷新：并发请求共享同一个刷新结果。 */
function refreshOnce(): Promise<string | null> {
  if (!refreshing) {
    refreshing = refreshHandler().finally(() => {
      refreshing = null
    })
  }
  return refreshing
}

/** 令牌将在 60 秒内过期时提前续期，避免请求中途失效。 */
async function ensureFreshToken(): Promise<void> {
  const token = tokenProvider()
  if (!token) return
  const exp = tokenExp(token)
  if (exp && exp - Date.now() / 1000 < 60) {
    const fresh = await refreshOnce()
    if (fresh) tokenSetter(fresh)
  }
}

export class ApiError extends Error {
  status: number
  code?: string

  constructor(message: string, status: number, code?: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.code = code
  }
}

export interface PublicUser {
  id: string
  email: string
  display_name: string
  created_at?: string | null
  has_password: boolean
  passkey_count: number
}

export interface SessionResponse {
  token: string
  user: PublicUser
}

export interface PasskeyView {
  id: string
  label: string
  created_at?: string | null
  last_used_at?: string | null
  sign_count: number
}

export interface UserStats {
  notes: number
  pinned: number
  passkeys: number
}

interface RequestOptions {
  method?: string
  body?: unknown
}

async function parseError(res: Response, text: string): Promise<ApiError> {
  let data: Record<string, unknown> | null = null
  if (text) {
    try {
      data = JSON.parse(text) as Record<string, unknown>
    } catch {
      data = null
    }
  }
  const error = data?.error as { message?: string; code?: string } | undefined
  return new ApiError(
    error?.message ?? `请求失败（${res.status}）`,
    res.status,
    error?.code,
  )
}

async function request<T>(
  path: string,
  options: RequestOptions = {},
  retried = false,
): Promise<T> {
  // 刷新/登录接口不能触发自动续期，避免递归。
  const isAuthPath = path === '/auth/refresh' || path === '/auth/login' || path === '/auth/register'
  if (!isAuthPath) await ensureFreshToken()

  const headers: Record<string, string> = {}
  if (options.body !== undefined) headers['Content-Type'] = 'application/json'

  const token = tokenProvider()
  if (token) headers.Authorization = `Bearer ${token}`

  let res: Response
  let text: string
  try {
    res = await fetch(BASE + path, {
      method: options.method ?? 'GET',
      headers,
      credentials: 'include',
      body: options.body === undefined ? undefined : JSON.stringify(options.body),
    })
    text = await res.text()
  } catch {
    throw new ApiError('网络异常，请检查连接后重试', 0, 'network')
  }

  if (!res.ok) {
    const err = await parseError(res, text)
    // access token 过期：用 HttpOnly Cookie 中的 refresh token 静默续期后重试一次。
    if (err.status === 401 && err.code === 'token_expired' && !isAuthPath && !retried) {
      const fresh = await refreshOnce()
      if (fresh) {
        tokenSetter(fresh)
        return request<T>(path, options, true)
      }
    }
    throw err
  }

  if (!text) return null as T
  try {
    return JSON.parse(text) as T
  } catch {
    return null as T
  }
}

function post<T>(path: string, body?: unknown): Promise<T> {
  return request<T>(path, { method: 'POST', body })
}

export const api = {
  health: () => request<{ status: string; service: string }>('/health'),
  register: (payload: { email: string; password: string; display_name?: string }) =>
    post<SessionResponse>('/auth/register', payload),
  login: (payload: { email: string; password: string }) =>
    post<SessionResponse>('/auth/login', payload),
  logout: () => post<{ ok: boolean }>('/auth/logout'),
  refresh: () => post<SessionResponse>('/auth/refresh'),
  updateMe: (payload: { display_name?: string; email?: string }) =>
    request<{ ok: boolean } & SessionResponse>('/auth/me', {
      method: 'PATCH',
      body: payload,
    }),
  deleteMe: (password: string) =>
    request<{ ok: boolean }>('/auth/me', { method: 'DELETE', body: { password } }),
  me: () =>
    request<{ user: PublicUser; passkeys: PasskeyView[]; stats: UserStats }>('/auth/me'),

  passkeyRegisterBegin: () =>
    post<{ flow_id: string; public_key: unknown }>('/passkeys/register/begin'),
  passkeyRegisterFinish: (payload: {
    flow_id: string
    credential: unknown
    label?: string
  }) => post<PasskeyView>('/passkeys/register/finish', payload),
  passkeyLoginBegin: (email?: string) =>
    post<{ flow_id: string; public_key: unknown }>(
      '/passkeys/login/begin',
      email ? { email } : {},
    ),
  passkeyLoginFinish: (payload: { flow_id: string; credential: unknown }) =>
    post<SessionResponse>('/passkeys/login/finish', payload),
  listUsers: () =>
    request<{ users: Array<PublicUser & { last_login_at?: string | null }> }>('/users'),
  passkeys: () => request<PasskeyView[]>('/passkeys'),
  deletePasskey: (id: string) =>
    request<{ ok: boolean }>(`/passkeys/${encodeURIComponent(id)}`, { method: 'DELETE' }),
}
