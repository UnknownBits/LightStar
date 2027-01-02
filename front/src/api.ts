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

/** 只读审计日志条目。`detail` 为各事件自定义的 JSON 详情。 */
export interface AuditLogEntry {
  id: number
  created_at: string
  actor_id: string | null
  event: string
  target_id: string | null
  detail: Record<string, unknown>
}

export interface AuditLogListParams {
  event?: string
  /** 同时匹配 actor_id 与 target_id */
  user_id?: string
  limit?: number
  cursor?: string
}

export interface AuditLogListResponse {
  logs: AuditLogEntry[]
  next_cursor: string | null
}

export type PostStatus = 'published' | 'hidden' | 'deleted'

export interface PostCategoryBrief {
  id: string
  slug: string
  name: string
  icon: string
}

/** 帖子板块；`can_post` 是服务端按当前登录用户算出的发帖能力。 */
export interface PostCategory extends PostCategoryBrief {
  description: string
  required_permission: string | null
  sort_order: number
  is_active: boolean
  created_at?: string | null
  updated_at?: string | null
  can_post: boolean
}

export interface PostCategoryInput {
  slug?: string
  name: string
  description?: string
  icon?: string
  /** `null` 表示清空额外权限要求；省略表示不修改（仅 PATCH）。 */
  required_permission?: string | null
  sort_order?: number
  is_active?: boolean
}

/** 作者摘要：账户注销后 `id` 为 null，昵称为「已注销用户」。 */
export interface PostAuthor {
  id: string | null
  display_name: string
}

export interface PostSummary {
  id: string
  title: string
  excerpt: string
  category: PostCategoryBrief
  author: PostAuthor
  status: PostStatus
  pinned: boolean
  featured: boolean
  comments_locked: boolean
  moderation_note: string | null
  deleted_at: string | null
  comment_count: number
  created_at: string
  updated_at: string
  last_activity_at: string
}

export interface PostDetail extends PostSummary {
  /** Markdown 原文（编辑时回填） */
  content: string
  /** 服务端按当前清洗规则实时渲染的 HTML */
  content_html: string
}

export interface PostCapabilities {
  can_edit: boolean
  can_delete: boolean
  can_moderate: boolean
  can_comment: boolean
}

export interface PostResponse {
  post: PostDetail
  capabilities: PostCapabilities
}

export interface PostListResponse {
  posts: PostSummary[]
  next_cursor: string | null
}

export interface PostListParams {
  category?: string
  author?: string
  feed?: 'all' | 'following'
  sort?: 'latest' | 'active'
  limit?: number
  cursor?: string
}

export interface AdminPostListParams extends PostListParams {
  status?: PostStatus
}

export interface PostComment {
  id: string
  post_id: string
  author: PostAuthor
  content: string
  status: PostStatus
  created_at: string
  deleted_at: string | null
  can_delete: boolean
  can_moderate: boolean
}

export interface PostCommentListResponse {
  comments: PostComment[]
}

/** 用户主页的公开资料。邮箱、密码状态、通行密钥数量都不对外展示。 */
export interface UserProfile {
  id: string
  display_name: string
  created_at?: string | null
  last_login_at?: string | null
  followers_count?: number
  following_count?: number
}

/** 社交关系中的公开用户摘要，仅含昵称与 ID。 */
export interface SocialUser {
  id: string
  display_name: string
}

export interface FollowStatus {
  following: boolean
  followed_by: boolean
  mutual: boolean
}

export interface FollowListResponse {
  users: SocialUser[]
  next_cursor: string | null
}

export type FriendRequestPolicy = 'everyone' | 'nobody'

export interface FriendSummary {
  friends: number
  incoming: number
  outgoing: number
  blocks: number
  request_policy: FriendRequestPolicy
}

export type FriendshipStatus =
  | 'self'
  | 'none'
  | 'outgoing_pending'
  | 'incoming_pending'
  | 'friends'
  | 'blocked_by_me'

export interface FriendStatusResponse {
  status: FriendshipStatus
  relationship_id: string | null
}

export interface FriendListItem {
  relationship_id: string
  user: SocialUser
  since: string | null
}

export interface FriendRequestItem {
  relationship_id: string
  user: SocialUser
  message: string | null
  created_at: string
}

export interface FriendBlockItem {
  user: SocialUser
  blocked_at: string
}

export interface FriendListResponse {
  friends: FriendListItem[]
  next_cursor: string | null
}

export interface FriendRequestListResponse {
  requests: FriendRequestItem[]
  next_cursor: string | null
}

export interface FriendBlockListResponse {
  blocks: FriendBlockItem[]
  next_cursor: string | null
}

export interface FriendRequestResult {
  status: 'pending' | 'accepted'
  relationship: {
    relationship_id: string
    status: string
    direction: 'incoming' | 'outgoing'
    user: SocialUser
    message: string | null
    created_at: string
    updated_at: string
  }
}

export interface FriendSettings {
  request_policy: FriendRequestPolicy
}

export interface PageQueryParams {
  limit?: number
  cursor?: string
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

function toQuery(params: object): string {
  const search = new URLSearchParams()
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== null && value !== '') search.set(key, String(value))
  }
  const query = search.toString()
  return query ? `?${query}` : ''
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
  passkeyLoginBegin: () =>
    post<{ flow_id: string; public_key: unknown }>('/passkeys/login/begin', {}),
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

  oauthSettings: () => request<OAuthSettingsResponse>('/admin/oauth'),
  updateOAuthSettings: (provider: string, payload: Partial<OAuthProviderSettingsUpdate>) =>
    request<OAuthProviderSettingsView>(`/admin/oauth/${encodeURIComponent(provider)}`, {
      method: 'PATCH',
      body: payload,
    }),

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

  auditLogs: (params: AuditLogListParams = {}) =>
    request<AuditLogListResponse>(`/admin/audit-logs${toQuery({ ...params })}`),

  // ---------------------------------------------------------------- 帖子系统
  postCategories: () => request<{ categories: PostCategory[] }>('/post-categories'),
  adminPostCategories: () =>
    request<{ categories: PostCategory[] }>('/admin/post-categories'),
  createPostCategory: (payload: PostCategoryInput) =>
    post<{ category: PostCategory }>('/admin/post-categories', payload),
  updatePostCategory: (id: string, payload: Partial<PostCategoryInput>) =>
    request<{ category: PostCategory }>(`/admin/post-categories/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: payload,
    }),
  listPosts: (params: PostListParams = {}) =>
    request<PostListResponse>(`/posts${toQuery({ ...params })}`),
  listMyPosts: (params: Omit<PostListParams, 'category' | 'author'> = {}) =>
    request<PostListResponse>(`/posts/mine${toQuery({ ...params })}`),
  adminPosts: (params: AdminPostListParams = {}) =>
    request<PostListResponse>(`/admin/posts${toQuery({ ...params })}`),
  getPost: (id: string) =>
    request<PostResponse>(`/posts/${encodeURIComponent(id)}`),
  createPost: (payload: { category_id: string; title: string; content: string }) =>
    post<PostResponse>('/posts', payload),
  updatePost: (
    id: string,
    payload: { category_id?: string; title?: string; content?: string },
  ) =>
    request<PostResponse>(`/posts/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      body: payload,
    }),
  deletePost: (id: string) =>
    request<{ ok: boolean }>(`/posts/${encodeURIComponent(id)}`, { method: 'DELETE' }),
  moderatePost: (id: string, payload: { action: string; note?: string }) =>
    post<{ ok: boolean }>(`/posts/${encodeURIComponent(id)}/moderate`, payload),
  listPostComments: (postId: string) =>
    request<PostCommentListResponse>(`/posts/${encodeURIComponent(postId)}/comments`),
  createPostComment: (postId: string, content: string) =>
    post<{ comment: PostComment }>(`/posts/${encodeURIComponent(postId)}/comments`, {
      content,
    }),
  deletePostComment: (postId: string, commentId: string) =>
    request<{ ok: boolean }>(
      `/posts/${encodeURIComponent(postId)}/comments/${encodeURIComponent(commentId)}`,
      { method: 'DELETE' },
    ),
  moderatePostComment: (postId: string, commentId: string, action: 'hide' | 'restore') =>
    post<{ ok: boolean }>(
      `/posts/${encodeURIComponent(postId)}/comments/${encodeURIComponent(commentId)}/moderate`,
      { action },
    ),

  // ---------------------------------------------------------------- 关注与好友
  followStatus: (uid: string) =>
    request<FollowStatus>(`/user/follows/status/${encodeURIComponent(uid)}`),
  followUser: (uid: string) =>
    post<{ ok: boolean }>(`/user/follows/${encodeURIComponent(uid)}`, {}),
  unfollowUser: (uid: string) =>
    request<{ ok: boolean }>(`/user/follows/${encodeURIComponent(uid)}`, {
      method: 'DELETE',
    }),
  userFollowers: (uid: string, params: PageQueryParams = {}) =>
    request<FollowListResponse>(`/users/${encodeURIComponent(uid)}/followers${toQuery({ ...params })}`),
  userFollowing: (uid: string, params: PageQueryParams = {}) =>
    request<FollowListResponse>(`/users/${encodeURIComponent(uid)}/following${toQuery({ ...params })}`),

  friendSummary: () => request<FriendSummary>('/friends/summary'),
  listFriends: (params: PageQueryParams = {}) =>
    request<FriendListResponse>(`/friends${toQuery({ ...params })}`),
  listFriendRequests: (params: PageQueryParams & { direction: 'incoming' | 'outgoing' }) =>
    request<FriendRequestListResponse>(`/friends/requests${toQuery({ ...params })}`),
  listFriendBlocks: (params: PageQueryParams = {}) =>
    request<FriendBlockListResponse>(`/friends/blocks${toQuery({ ...params })}`),
  friendStatus: (uid: string) =>
    request<FriendStatusResponse>(`/friends/status/${encodeURIComponent(uid)}`),
  friendSettings: () => request<FriendSettings>('/friends/settings'),
  updateFriendSettings: (payload: FriendSettings) =>
    request<FriendSettings>('/friends/settings', { method: 'PATCH', body: payload }),
  sendFriendRequest: (payload: { user_id: string; message?: string }) =>
    post<FriendRequestResult>('/friends/requests', payload),
  acceptFriendRequest: (id: string) =>
    post<{ friend: FriendListItem }>(`/friends/requests/${encodeURIComponent(id)}/accept`, {}),
  declineFriendRequest: (id: string) =>
    post<{ ok: boolean }>(`/friends/requests/${encodeURIComponent(id)}/decline`, {}),
  cancelFriendRequest: (id: string) =>
    request<{ ok: boolean }>(`/friends/requests/${encodeURIComponent(id)}`, {
      method: 'DELETE',
    }),
  removeFriend: (uid: string) =>
    request<{ ok: boolean }>(`/friends/${encodeURIComponent(uid)}`, { method: 'DELETE' }),
  blockUser: (uid: string) =>
    request<{ ok: boolean }>(`/friends/blocks/${encodeURIComponent(uid)}`, { method: 'PUT' }),
  unblockUser: (uid: string) =>
    request<{ ok: boolean }>(`/friends/blocks/${encodeURIComponent(uid)}`, { method: 'DELETE' }),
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

/** 第三方登录（OAuth）配置；客户端密钥只返回是否已设置，绝不回显明文。 */
export interface OAuthProviderSettingsView {
  provider: string
  enabled: boolean
  client_id: string
  client_secret_set: boolean
  tenant: string
  redirect_uri: string
  allowed_tenants: string
  updated_at: string | null
  updated_by: string | null
}

export interface OAuthSettingsResponse {
  providers: OAuthProviderSettingsView[]
}

export interface OAuthProviderSettingsUpdate {
  enabled?: boolean
  client_id?: string
  /** 省略表示保持不变；传空字符串表示清除已保存的密钥；非空表示替换。 */
  client_secret?: string
  tenant?: string
  redirect_uri?: string
  allowed_tenants?: string
}
