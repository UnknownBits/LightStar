const BASE = '/api'

let tokenProvider: () => string = () => ''

/** 由 main.ts 注入，避免 api 与 store 循环依赖。 */
export function setTokenProvider(fn: () => string) {
  tokenProvider = fn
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
  role: 'user' | 'moderator' | 'admin'
  permissions: string[]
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

async function request<T>(path: string, options: RequestOptions = {}): Promise<T> {
  const headers: Record<string, string> = {}
  if (options.body !== undefined) headers['Content-Type'] = 'application/json'

  const token = tokenProvider()
  if (token) headers.Authorization = `Bearer ${token}`

  let res: Response
  try {
    res = await fetch(BASE + path, {
      method: options.method ?? 'GET',
      headers,
      credentials: 'include',
      body: options.body === undefined ? undefined : JSON.stringify(options.body),
    })
  } catch {
    throw new ApiError('网络异常，请检查连接后重试', 0, 'network')
  }

  const text = await res.text()
  let data: Record<string, unknown> | null = null
  if (text) {
    try {
      data = JSON.parse(text) as Record<string, unknown>
    } catch {
      data = null
    }
  }

  if (!res.ok) {
    const error = data?.error as { message?: string; code?: string } | undefined
    throw new ApiError(
      error?.message ?? `请求失败（${res.status}）`,
      res.status,
      error?.code,
    )
  }

  return data as T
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
  adminUsers: () => request<{ users: Array<PublicUser & { last_login_at?: string | null }> }>('/admin/users'),
  setUserRole: (userId: string, role: 'user' | 'moderator' | 'admin') =>
    request<{ ok: boolean; role: string }>(`/admin/users/${encodeURIComponent(userId)}/role`, {
      method: 'PATCH',
      body: { user_id: userId, role },
    }),
  deleteUser: (userId: string) =>
    request<{ ok: boolean }>(`/admin/users/${encodeURIComponent(userId)}`, {
      method: 'DELETE',
    }),
  updateUser: (
    userId: string,
    payload: { display_name?: string; email?: string },
  ) =>
    request<{ ok: boolean }>(`/admin/users/${encodeURIComponent(userId)}`, {
      method: 'PATCH',
      body: payload,
    }),
  userPermissions: (userId: string) =>
    request<{ permissions: Array<{ permission: string; effect: 'allow' | 'deny' }> }>(
      `/admin/users/${encodeURIComponent(userId)}/permissions`,
    ),
  setUserPermission: (
    userId: string,
    payload: { permission: string; effect: 'allow' | 'deny' },
  ) =>
    request<{ ok: boolean }>(`/admin/users/${encodeURIComponent(userId)}/permissions`, {
      method: 'POST',
      body: payload,
    }),
  deleteUserPermission: (userId: string, permission: string) =>
    request<{ ok: boolean }>(
      `/admin/users/${encodeURIComponent(userId)}/permissions/${encodeURIComponent(permission)}`,
      { method: 'DELETE' },
    ),
  passkeys: () => request<PasskeyView[]>('/passkeys'),
  deletePasskey: (id: string) =>
    request<{ ok: boolean }>(`/passkeys/${encodeURIComponent(id)}`, { method: 'DELETE' }),
}
