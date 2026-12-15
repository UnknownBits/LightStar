const BASE = '/api'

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

export type AccountStatus = 'active' | 'disabled' | 'unverified'

export type Role = 'user' | 'moderator' | 'admin' | 'super'

export interface PublicUser {
  id: string
  email: string
  display_name: string
  status: AccountStatus
  /** 账户角色；权限由其层级继承而来 */
  role: Role
  /** 服务端算出的最终有效权限（角色授权 ∪ 个人 allow − 个人 deny） */
  permissions: string[]
  created_at?: string | null
  has_password: boolean
  passkey_count: number
}

/** 登录/注册成功后的响应：凭证只存在于 HttpOnly Cookie，响应里不包含 token。 */
export interface SessionResponse {
  user: PublicUser
}

export interface SessionView {
  id: string
  device: string
  created_at: number
  last_seen: number
  current: boolean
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

/** 权限目录中的一项。 */
export interface PermissionEntry {
  permission: string
  description: string
}

export interface RoleEntry {
  name: Role
  rank: number
}

export interface OverrideEntry {
  permission: string
  effect: 'allow' | 'deny'
}

/** 某个用户的授权视图（GET/PUT/DELETE /api/permissions/{uid}）。 */
export interface AuthorizationView {
  user_id: string
  display_name?: string
  role: Role
  overrides: OverrideEntry[]
  effective: string[]
}

export interface PermissionCatalog {
  permissions: PermissionEntry[]
  roles: RoleEntry[]
}

/** 用户主页的公开资料。邮箱、密码状态、通行密钥数量都不对外展示。 */
export interface UserProfile {
  id: string
  display_name: string
  created_at?: string | null
  last_login_at?: string | null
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

/**
 * 所有请求都靠 credentials:'include' 带上 HttpOnly 会话 Cookie。
 *
 * 浏览器不持有任何 token，因此这里没有 Authorization 头、没有续期逻辑：
 * 会话的有效期与续期完全由服务端决定。
 */
async function request<T>(path: string, options: RequestOptions = {}): Promise<T> {
  const headers: Record<string, string> = {}
  if (options.body !== undefined) headers['Content-Type'] = 'application/json'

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
    throw await parseError(res, text)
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
    post<{ ok: boolean; email: string; verification_sent: boolean }>('/auth/register', payload),
  sendVerificationCode: () =>
    post<{ ok: boolean; delivered: string; retry_after: number }>('/auth/email/send'),
  verifyEmail: (code: string) =>
    post<{ ok: boolean; user: PublicUser }>('/auth/email/verify', { code }),
  login: (payload: { email: string; password: string }) =>
    post<SessionResponse>('/auth/login', payload),
  logout: () => post<{ ok: boolean }>('/auth/logout'),
  sessions: () => request<{ sessions: SessionView[] }>('/auth/sessions'),
  revokeSession: (id: string) =>
    request<{ ok: boolean }>(`/auth/sessions/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  updateMe: (payload: { display_name?: string; email?: string }) =>
    request<{ ok: boolean; user: PublicUser }>('/auth/me', {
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
  /** 用户列表。邮箱只在持有 user:email:read 时才出现在响应里。 */
  listUsers: () =>
    request<{
      users: Array<
        Omit<PublicUser, 'email' | 'has_password' | 'passkey_count'> & {
          email?: string
          has_password: boolean
          passkey_count: number
          last_login_at?: string | null
        }
      >
    }>('/users'),
  userProfile: (uid: string) => request<UserProfile>(`/users/${encodeURIComponent(uid)}`),
  passkeys: () => request<PasskeyView[]>('/passkeys'),
  deletePasskey: (id: string) =>
    request<{ ok: boolean }>(`/passkeys/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  mailSettings: () =>
    request<MailSettingsView>('/admin/mail'),
  updateMailSettings: (payload: Partial<MailSettingsUpdate>) =>
    request<MailSettingsView>('/admin/mail', { method: 'PATCH', body: payload }),
  sendTestMail: (to: string) => post<{ ok: boolean; delivered: string }>('/admin/mail/test', { to }),

  permissionCatalog: () => request<PermissionCatalog>('/permissions'),
  userAuthorization: (uid: string) =>
    request<AuthorizationView>(`/permissions/${encodeURIComponent(uid)}`),
  setUserAuthorization: (
    uid: string,
    payload: { role: Role; overrides: OverrideEntry[] },
  ) =>
    request<AuthorizationView>(`/permissions/${encodeURIComponent(uid)}`, {
      method: 'PUT',
      body: payload,
    }),
  clearUserAuthorization: (uid: string) =>
    request<AuthorizationView>(`/permissions/${encodeURIComponent(uid)}`, {
      method: 'DELETE',
    }),
}

export interface MailSettingsView {
  provider: 'smtp' | 'api'
  enabled: boolean
  from_name: string
  from_email: string
  smtp_host: string | null
  smtp_port: number | null
  smtp_tls: 'starttls' | 'implicit' | 'none'
  smtp_username: string | null
  smtp_password_set: boolean
  api_url: string | null
  api_key_set: boolean
  api_body_template: string | null
}

export interface MailSettingsUpdate {
  provider: 'smtp' | 'api'
  enabled: boolean
  from_name: string
  from_email: string
  smtp_host: string | null
  smtp_port: number | null
  smtp_tls: 'starttls' | 'implicit' | 'none'
  smtp_username: string | null
  /** 省略表示保持不变；传空字符串表示清除已保存的密钥。 */
  smtp_password?: string | null
  api_url: string | null
  /** 省略表示保持不变；传空字符串表示清除已保存的密钥。 */
  api_key?: string | null
  api_body_template: string | null
}
