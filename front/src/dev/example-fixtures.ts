import {
  ApiError,
  api,
  type AccountStatus,
  type AdminPostListParams,
  type AuditLogEntry,
  type AuditLogListParams,
  type AuditLogListResponse,
  type MailSettingsUpdate,
  type MailSettingsView,
  type OAuthProviderSettingsUpdate,
  type OAuthProviderSettingsView,
  type PostCategory,
  type PostCategoryBrief,
  type PostCategoryInput,
  type PostSummary,
  type Role,
} from '@/api'

/** 组件示例页中控制台面板共享的模拟场景。 */
export type ConsoleScenario = 'data' | 'loading' | 'empty' | 'error'

export interface ExampleOverviewUser {
  id: string
  display_name: string
  email?: string | null
  status: AccountStatus
  role: Role
  created_at?: string | null
  last_login_at?: string | null
  passkey_count: number
}

const HOUR = 60 * 60 * 1000
const DAY = 24 * HOUR
const NOW = Date.now()

function isoHoursAgo(hours: number): string {
  return new Date(NOW - hours * HOUR).toISOString()
}

function isoDaysAgo(days: number): string {
  return isoHoursAgo(days * 24)
}

function userId(n: number): string {
  return `10000000-0000-4000-8000-${String(n).padStart(12, '0')}`
}

function postId(n: number): string {
  return `20000000-0000-4000-8000-${String(n).padStart(12, '0')}`
}

function categoryId(n: number): string {
  return `30000000-0000-4000-8000-${String(n).padStart(12, '0')}`
}

function demoUser(
  n: number,
  displayName: string,
  status: AccountStatus,
  role: Role,
  createdDaysAgo: number,
  lastLoginDaysAgo: number | null,
  passkeyCount: number,
  email: string | null,
): ExampleOverviewUser {
  return {
    id: userId(n),
    display_name: displayName,
    email,
    status,
    role,
    created_at: isoDaysAgo(createdDaysAgo),
    last_login_at: lastLoginDaysAgo === null ? null : isoDaysAgo(lastLoginDaysAgo),
    passkey_count: passkeyCount,
  }
}

/** 控制台概览示例用户：日期随当前时间浮动，保证趋势图与「近 7 天」统计始终有数据。 */
export const DEMO_USERS: ExampleOverviewUser[] = [
  demoUser(1, '星野', 'active', 'admin', 2, 0.125, 2, 'xingye@example.com'),
  demoUser(2, '林间', 'unverified', 'user', 1, null, 0, 'linjian@example.com'),
  demoUser(3, '晨光', 'active', 'moderator', 6, 1.2, 1, 'chenguang@example.com'),
  demoUser(4, '北屿', 'active', 'user', 9, 5, 0, 'beiyu@example.com'),
  demoUser(5, '木木', 'unverified', 'user', 13, null, 0, null),
  demoUser(6, '青柠', 'active', 'user', 22, 12, 1, 'qingning@example.com'),
  demoUser(7, '白夜', 'disabled', 'user', 35, 41, 0, 'baiye@example.com'),
  demoUser(8, '松果', 'active', 'user', 58, 20, 0, 'songguo@example.com'),
  demoUser(9, '云杉', 'active', 'user', 74, 2, 1, 'yunshan@example.com'),
  demoUser(10, '晚风', 'active', 'moderator', 92, 7, 1, 'wanfeng@example.com'),
  demoUser(11, '星河', 'active', 'user', 126, 60, 0, 'xinghe@example.com'),
  demoUser(12, '竹影', 'active', 'user', 158, 45, 1, 'zhuying@example.com'),
  demoUser(13, '溪谷', 'disabled', 'user', 190, 120, 0, 'xigu@example.com'),
  demoUser(14, '银杏', 'active', 'user', 227, 35, 2, 'yinxing@example.com'),
  demoUser(15, '远山', 'active', 'user', 265, 15, 0, 'yuanshan@example.com'),
  demoUser(16, '朝露', 'active', 'super', 300, 1, 1, 'zhaolu@example.com'),
  demoUser(17, '海盐', 'active', 'user', 12, 9, 1, 'haiyan@example.com'),
  demoUser(18, '风筝', 'active', 'user', 4, 1, 0, 'fengzheng@example.com'),
]

const categoryAnnouncement: PostCategory = {
  id: categoryId(1),
  slug: 'announcement',
  name: '公告',
  icon: '📢',
  description: '站点公告、版本更新与活动通知。',
  required_permission: 'post:announce',
  sort_order: 10,
  is_active: true,
  created_at: isoDaysAgo(180),
  updated_at: isoDaysAgo(20),
  can_post: true,
}

const categoryChat: PostCategory = {
  id: categoryId(2),
  slug: 'chat',
  name: '闲聊',
  icon: '💬',
  description: '日常交流与灌水。',
  required_permission: null,
  sort_order: 20,
  is_active: true,
  created_at: isoDaysAgo(170),
  updated_at: isoDaysAgo(18),
  can_post: true,
}

const categoryGuide: PostCategory = {
  id: categoryId(3),
  slug: 'guide',
  name: '攻略',
  icon: '🧭',
  description: '玩法、建筑与红石攻略。',
  required_permission: null,
  sort_order: 30,
  is_active: true,
  created_at: isoDaysAgo(160),
  updated_at: isoDaysAgo(10),
  can_post: true,
}

const categoryEvents: PostCategory = {
  id: categoryId(4),
  slug: 'events',
  name: '活动',
  icon: '🎉',
  description: '已停用的活动板块示例。',
  required_permission: 'post:announce',
  sort_order: 40,
  is_active: false,
  created_at: isoDaysAgo(150),
  updated_at: isoDaysAgo(5),
  can_post: false,
}

export const DEMO_CATEGORIES: PostCategory[] = [
  categoryAnnouncement,
  categoryChat,
  categoryGuide,
  categoryEvents,
]

function categoryBrief(category: PostCategory): PostCategoryBrief {
  return {
    id: category.id,
    slug: category.slug,
    name: category.name,
    icon: category.icon,
  }
}

export const DEMO_POST_FEATURED_PINNED: PostSummary = {
  id: postId(1),
  title: '欢迎来到 LightStar 社区',
  excerpt: '这里汇总新手指引、版规与常用链接，欢迎每一位新加入的冒险者。',
  category: categoryBrief(categoryAnnouncement),
  author: { id: userId(1), display_name: '星野' },
  status: 'published',
  pinned: true,
  featured: true,
  comments_locked: true,
  moderation_note: null,
  deleted_at: null,
  comment_count: 42,
  created_at: isoDaysAgo(5),
  updated_at: isoDaysAgo(3),
  last_activity_at: isoHoursAgo(7),
}

export const DEMO_POST_NORMAL: PostSummary = {
  id: postId(2),
  title: '新手生存第一天记录',
  excerpt: '从砍树、建庇护所到第一次下矿，记录我的开荒流程。',
  category: categoryBrief(categoryChat),
  author: { id: userId(2), display_name: '林间' },
  status: 'published',
  pinned: false,
  featured: false,
  comments_locked: false,
  moderation_note: null,
  deleted_at: null,
  comment_count: 8,
  created_at: isoDaysAgo(1),
  updated_at: isoDaysAgo(1),
  last_activity_at: isoHoursAgo(5),
}

export const DEMO_POST_HIDDEN: PostSummary = {
  id: postId(3),
  title: '服务器规则更新说明',
  excerpt: '关于外链与交易规则的补充说明。',
  category: categoryBrief(categoryAnnouncement),
  author: { id: userId(6), display_name: '青柠' },
  status: 'hidden',
  pinned: false,
  featured: false,
  comments_locked: false,
  moderation_note: '含待确认的外部链接，暂时隐藏。',
  deleted_at: null,
  comment_count: 3,
  created_at: isoDaysAgo(8),
  updated_at: isoDaysAgo(1.5),
  last_activity_at: isoDaysAgo(1.5),
}

export const DEMO_POST_DELETED: PostSummary = {
  id: postId(4),
  title: '已删除的测试帖子',
  excerpt: '',
  category: categoryBrief(categoryChat),
  author: { id: null, display_name: '已注销用户' },
  status: 'deleted',
  pinned: false,
  featured: false,
  comments_locked: false,
  moderation_note: '已由版主删除。',
  deleted_at: isoDaysAgo(2),
  comment_count: 0,
  created_at: isoDaysAgo(15),
  updated_at: isoDaysAgo(2),
  last_activity_at: isoDaysAgo(2),
}

export const DEMO_POST_FEATURED: PostSummary = {
  id: postId(5),
  title: '春季建筑大赛作品征集',
  excerpt: '展示你的建筑作品，赢取社区徽章与专属称号。',
  category: categoryBrief(categoryEvents),
  author: { id: userId(3), display_name: '晨光' },
  status: 'published',
  pinned: false,
  featured: true,
  comments_locked: false,
  moderation_note: null,
  deleted_at: null,
  comment_count: 15,
  created_at: isoDaysAgo(4),
  updated_at: isoDaysAgo(3),
  last_activity_at: isoHoursAgo(12),
}

export const DEMO_POSTS: PostSummary[] = [
  DEMO_POST_FEATURED_PINNED,
  DEMO_POST_NORMAL,
  DEMO_POST_HIDDEN,
  DEMO_POST_DELETED,
  DEMO_POST_FEATURED,
]

function auditEntry(
  id: number,
  hoursAgo: number,
  actorId: number | null,
  event: string,
  targetId: string | null,
  detail: Record<string, unknown>,
): AuditLogEntry {
  return {
    id,
    created_at: isoHoursAgo(hoursAgo),
    actor_id: actorId === null ? null : userId(actorId),
    event,
    target_id: targetId,
    detail,
  }
}

const DEMO_AUDIT_ENTRIES: AuditLogEntry[] = [
  auditEntry(1112, 1, 1, 'passkey_counter_regression', 'cred_demo_passkey_01', {
    stored: 5,
    presented: 3,
    policy: 'strict',
    backup_eligible: false,
    backup_state: 'not_backed_up',
    aaguid: '00000000-0000-0000-0000-000000000000',
    blocked: true,
  }),
  auditEntry(1111, 3, 1, 'passkey_registered', 'cred_demo_passkey_01', {
    label: 'MacBook Touch ID',
  }),
  auditEntry(1110, 7, 3, 'post_moderated', postId(1), {
    action: 'pin',
    note: null,
  }),
  auditEntry(1109, 12, 16, 'authorization_updated', userId(1), {
    role: 'admin',
    overrides: 0,
  }),
  auditEntry(1108, 24, 1, 'email_verified', userId(1), {
    email: 'xingye@example.com',
  }),
  auditEntry(1107, 30, 16, 'account_status_changed', userId(7), {
    from: 'active',
    to: 'disabled',
  }),
  auditEntry(1106, 36, 16, 'post_category_managed', categoryId(4), {
    action: 'update',
    is_active: false,
  }),
  auditEntry(1105, 42, 3, 'post_deleted', postId(4), {}),
  auditEntry(1104, 48, 3, 'post_comment_moderated', '40000000-0000-4000-8000-000000000001', {
    action: 'hide',
    reason: 'off-topic',
  }),
  auditEntry(1103, 54, 8, 'passkey_counter_regression', 'cred_demo_passkey_02', {
    stored: 2,
    presented: 2,
    policy: 'strict',
    backup_eligible: false,
    backup_state: 'not_backed_up',
    aaguid: '00000000-0000-0000-0000-000000000000',
    blocked: false,
  }),
  auditEntry(1102, 60, 6, 'email_changed', userId(6), {
    from: 'old@example.com',
    to: 'qingning@example.com',
  }),
  auditEntry(1101, 72, null, 'legacy_event', null, {
    source: 'database',
    note: '未知事件原样显示',
  }),
]

export const DEMO_AUDIT_LOGS: AuditLogEntry[] = DEMO_AUDIT_ENTRIES

export const DEMO_MAIL_SETTINGS: MailSettingsView = {
  provider: 'smtp',
  enabled: true,
  from_name: 'LightStar 社区',
  from_email: 'no-reply@example.com',
  smtp_host: 'smtp.example.com',
  smtp_port: 587,
  smtp_tls: 'starttls',
  smtp_username: 'no-reply@example.com',
  smtp_password_set: true,
  api_url: null,
  api_key_set: false,
  api_body_template: null,
}

function unconfiguredMailSettings(): MailSettingsView {
  return {
    provider: 'smtp',
    enabled: false,
    from_name: '',
    from_email: '',
    smtp_host: null,
    smtp_port: 587,
    smtp_tls: 'starttls',
    smtp_username: null,
    smtp_password_set: false,
    api_url: null,
    api_key_set: false,
    api_body_template: null,
  }
}

export const DEMO_OAUTH_SETTINGS: OAuthProviderSettingsView = {
  provider: 'microsoft',
  enabled: true,
  client_id: '11111111-2222-4333-8444-555555555555',
  client_secret_set: true,
  tenant: 'common',
  redirect_uri: 'http://localhost:5173/api/auth/microsoft/callback',
  allowed_tenants: '',
  updated_at: isoDaysAgo(1),
  updated_by: userId(1),
}

function unconfiguredOAuthSettings(): OAuthProviderSettingsView {
  return {
    provider: 'microsoft',
    enabled: false,
    client_id: '',
    client_secret_set: false,
    tenant: 'common',
    redirect_uri: '',
    allowed_tenants: '',
    updated_at: null,
    updated_by: null,
  }
}

/** 静态 Markdown 渲染结果示例，覆盖 MarkdownContent 的全部排版元素。 */
export const DEMO_MARKDOWN_HTML = `
<h1>Markdown 内容展示</h1>
<p>服务端已完成白名单清洗，<strong>加粗</strong>、<em>斜体</em>、<code>行内代码</code> 与 <a href="https://example.com">链接</a> 都会按主题样式渲染。</p>
<h2>列表与引用</h2>
<ul>
  <li>无序列表项</li>
  <li>第二项，包含 <code>inline code</code></li>
</ul>
<blockquote>引用块：用来说明背景或引用他人观点。</blockquote>
<h3>代码与表格</h3>
<pre><code>const greeting = 'Hello, LightStar'
console.log(greeting)</code></pre>
<table>
  <thead>
    <tr><th>变体</th><th>说明</th></tr>
  </thead>
  <tbody>
    <tr><td>默认</td><td>按正文宽度排版</td></tr>
    <tr><td>窄屏</td><td>代码与表格横向滚动</td></tr>
  </tbody>
</table>
<hr>
<h4>四级标题与图片</h4>
<ol>
  <li>有序列表第一项</li>
  <li>有序列表第二项</li>
</ol>
<p><img src="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='220' height='64'%3E%3Crect width='220' height='64' rx='12' fill='%23309ef2'/%3E%3Ctext x='110' y='39' text-anchor='middle' fill='white' font-size='16' font-family='sans-serif'%3ELightStar%3C/text%3E%3C/svg%3E" alt="示例图片"></p>
`.trim()

/* ------------------------------------------------------------------ */
/* Debug-only mock API：让依赖接口的控制台面板在示例页中可独立预览。   */
/* ------------------------------------------------------------------ */

interface ExampleOriginalApi {
  mailSettings: typeof api.mailSettings
  updateMailSettings: typeof api.updateMailSettings
  sendTestMail: typeof api.sendTestMail
  oauthSettings: typeof api.oauthSettings
  updateOAuthSettings: typeof api.updateOAuthSettings
  postCategories: typeof api.postCategories
  adminPostCategories: typeof api.adminPostCategories
  createPostCategory: typeof api.createPostCategory
  updatePostCategory: typeof api.updatePostCategory
  adminPosts: typeof api.adminPosts
  moderatePost: typeof api.moderatePost
  deletePost: typeof api.deletePost
  auditLogs: typeof api.auditLogs
}

const globalState = globalThis as typeof globalThis & {
  __lightstarExampleOriginalApi?: ExampleOriginalApi
}

function originalApi(): ExampleOriginalApi {
  if (!globalState.__lightstarExampleOriginalApi) {
    globalState.__lightstarExampleOriginalApi = {
      mailSettings: api.mailSettings,
      updateMailSettings: api.updateMailSettings,
      sendTestMail: api.sendTestMail,
      oauthSettings: api.oauthSettings,
      updateOAuthSettings: api.updateOAuthSettings,
      postCategories: api.postCategories,
      adminPostCategories: api.adminPostCategories,
      createPostCategory: api.createPostCategory,
      updatePostCategory: api.updatePostCategory,
      adminPosts: api.adminPosts,
      moderatePost: api.moderatePost,
      deletePost: api.deletePost,
      auditLogs: api.auditLogs,
    }
  }
  return globalState.__lightstarExampleOriginalApi
}

function parseCursor(cursor?: string): number {
  if (!cursor) return 0
  const value = Number(cursor)
  return Number.isInteger(value) && value > 0 ? value : 0
}

/**
 * 在组件示例页挂载期间临时替换控制台面板用到的 API 方法。
 * 返回还原函数；离开示例页后恢复真实接口，避免影响控制台其他页面。
 */
export function installExampleApiMock(getScenario: () => ConsoleScenario): () => void {
  const original = originalApi()

  const state = {
    mail: { ...DEMO_MAIL_SETTINGS } as MailSettingsView,
    oauth: { ...DEMO_OAUTH_SETTINGS } as OAuthProviderSettingsView,
    categories: DEMO_CATEGORIES.map((category) => ({ ...category })) as PostCategory[],
    posts: DEMO_POSTS.map((post) => ({
      ...post,
      category: { ...post.category },
      author: { ...post.author },
    })) as PostSummary[],
    logs: DEMO_AUDIT_LOGS.map((log) => ({
      ...log,
      detail: { ...log.detail },
    })) as AuditLogEntry[],
  }

  let categorySequence = 10

  function respond<T>(produce: () => T): Promise<T> {
    const scenario = getScenario()
    if (scenario === 'loading') return new Promise<T>(() => {})
    if (scenario === 'error') {
      return Promise.reject(
        new ApiError('演示错误：模拟接口返回 500，切换场景或刷新可重试。', 500, 'demo_error'),
      )
    }
    return Promise.resolve().then(produce)
  }

  api.mailSettings = () =>
    respond(() =>
      getScenario() === 'empty' ? unconfiguredMailSettings() : { ...state.mail },
    )

  api.updateMailSettings = (payload: Partial<MailSettingsUpdate>) =>
    respond(() => {
      const current = getScenario() === 'empty' ? unconfiguredMailSettings() : state.mail
      const next: MailSettingsView = {
        provider: payload.provider ?? current.provider,
        enabled: payload.enabled ?? current.enabled,
        from_name: payload.from_name ?? current.from_name,
        from_email: payload.from_email ?? current.from_email,
        smtp_host: payload.smtp_host !== undefined ? payload.smtp_host : current.smtp_host,
        smtp_port: payload.smtp_port !== undefined ? payload.smtp_port : current.smtp_port,
        smtp_tls: payload.smtp_tls ?? current.smtp_tls,
        smtp_username:
          payload.smtp_username !== undefined ? payload.smtp_username : current.smtp_username,
        smtp_password_set: current.smtp_password_set || Boolean(payload.smtp_password),
        api_url: payload.api_url !== undefined ? payload.api_url : current.api_url,
        api_key_set: current.api_key_set || Boolean(payload.api_key),
        api_body_template:
          payload.api_body_template !== undefined
            ? payload.api_body_template
            : current.api_body_template,
      }
      state.mail = next
      return { ...next }
    })

  api.sendTestMail = () =>
    respond(() => ({
      ok: true,
      delivered: 'dev_logged',
    }))

  api.oauthSettings = () =>
    respond(() => ({
      providers: [
        getScenario() === 'empty' ? unconfiguredOAuthSettings() : { ...state.oauth },
      ],
    }))

  api.updateOAuthSettings = (provider: string, payload: Partial<OAuthProviderSettingsUpdate>) =>
    respond(() => {
      if (provider !== 'microsoft') {
        throw new ApiError('演示错误：未找到该第三方登录配置。', 404, 'not_found')
      }
      const current = getScenario() === 'empty' ? unconfiguredOAuthSettings() : state.oauth
      const next: OAuthProviderSettingsView = {
        provider: current.provider,
        enabled: payload.enabled ?? current.enabled,
        client_id: payload.client_id ?? current.client_id,
        client_secret_set:
          payload.client_secret !== undefined
            ? Boolean(payload.client_secret.trim())
            : current.client_secret_set,
        tenant: payload.tenant ?? current.tenant,
        redirect_uri: payload.redirect_uri ?? current.redirect_uri,
        allowed_tenants: payload.allowed_tenants ?? current.allowed_tenants,
        updated_at: new Date().toISOString(),
        updated_by: userId(1),
      }
      state.oauth = next
      return { ...next }
    })

  api.postCategories = () =>
    respond(() => ({
      categories:
        getScenario() === 'empty'
          ? []
          : state.categories.map((category) => ({ ...category })),
    }))

  api.adminPostCategories = () =>
    respond(() => ({
      categories:
        getScenario() === 'empty'
          ? []
          : state.categories.map((category) => ({ ...category })),
    }))

  api.createPostCategory = (payload: PostCategoryInput) =>
    respond(() => {
      const nowIso = new Date().toISOString()
      categorySequence += 1
      const category: PostCategory = {
        id: `30000000-0000-4000-8000-${String(categorySequence).padStart(12, '0')}`,
        slug: payload.slug?.trim() ?? '',
        name: payload.name.trim(),
        description: payload.description?.trim() ?? '',
        icon: payload.icon?.trim() ?? '',
        required_permission: payload.required_permission?.trim() || null,
        sort_order: payload.sort_order ?? 100,
        is_active: payload.is_active ?? true,
        created_at: nowIso,
        updated_at: nowIso,
        can_post: payload.is_active ?? true,
      }
      state.categories.push(category)
      return { category: { ...category } }
    })

  api.updatePostCategory = (id: string, payload: Partial<PostCategoryInput>) =>
    respond(() => {
      const category = state.categories.find((item) => item.id === id)
      if (!category) throw new ApiError('演示错误：板块不存在。', 404, 'not_found')
      if (payload.name !== undefined) category.name = payload.name
      if (payload.description !== undefined) category.description = payload.description
      if (payload.icon !== undefined) category.icon = payload.icon
      if (payload.required_permission !== undefined) {
        category.required_permission = payload.required_permission
      }
      if (payload.sort_order !== undefined) category.sort_order = payload.sort_order
      if (payload.is_active !== undefined) {
        category.is_active = payload.is_active
        category.can_post = payload.is_active
      }
      category.updated_at = new Date().toISOString()
      return { category: { ...category } }
    })

  api.adminPosts = (params: AdminPostListParams = {}) =>
    respond(() => {
      if (getScenario() === 'empty') return { posts: [], next_cursor: null }
      const list = state.posts
        .filter((post) => !params.status || post.status === params.status)
        .filter((post) => !params.category || post.category.slug === params.category)
        .filter((post) => !params.author || post.author.id === params.author)
      const offset = parseCursor(params.cursor)
      const limit = Math.max(1, params.limit ?? 20)
      const page = list.slice(offset, offset + limit).map((post) => ({
        ...post,
        category: { ...post.category },
        author: { ...post.author },
      }))
      const next = offset + page.length < list.length ? String(offset + page.length) : null
      return { posts: page, next_cursor: next }
    })

  api.moderatePost = (id: string, payload: { action: string; note?: string }) =>
    respond(() => {
      const post = state.posts.find((item) => item.id === id)
      if (post) {
        switch (payload.action) {
          case 'pin':
            post.pinned = true
            break
          case 'unpin':
            post.pinned = false
            break
          case 'feature':
            post.featured = true
            break
          case 'unfeature':
            post.featured = false
            break
          case 'lock':
            post.comments_locked = true
            break
          case 'unlock':
            post.comments_locked = false
            break
          case 'hide':
            post.status = 'hidden'
            post.moderation_note = payload.note ?? post.moderation_note
            break
          case 'restore':
            post.status = 'published'
            post.moderation_note = null
            post.deleted_at = null
            break
          default:
            break
        }
        post.updated_at = new Date().toISOString()
      }
      return { ok: true }
    })

  api.deletePost = (id: string) =>
    respond(() => {
      const post = state.posts.find((item) => item.id === id)
      if (post) {
        const nowIso = new Date().toISOString()
        post.status = 'deleted'
        post.deleted_at = nowIso
        post.updated_at = nowIso
      }
      return { ok: true }
    })

  api.auditLogs = (params: AuditLogListParams = {}) => {
    const scenario = getScenario()
    if (scenario === 'loading') return new Promise<AuditLogListResponse>(() => {})
    if (scenario === 'error') {
      return Promise.reject(
        new ApiError('演示错误：模拟审计接口失败，点击刷新可重试。', 500, 'demo_error'),
      )
    }
    return Promise.resolve().then(() => {
      if (scenario === 'empty') return { logs: [], next_cursor: null }
      const event = params.event?.trim() ?? ''
      const userIdFilter = params.user_id?.trim() ?? ''
      const filtered = state.logs
        .filter((log) => !event || log.event === event)
        .filter(
          (log) =>
            !userIdFilter || log.actor_id === userIdFilter || log.target_id === userIdFilter,
        )
      const offset = parseCursor(params.cursor)
      const requested = params.limit ?? 30
      // 审计日志面板固定请求 30 条，示例里限制为 4 条以展示「加载更多」分页。
      const limit = requested >= 30 ? 4 : requested
      const page = filtered.slice(offset, offset + limit).map((log) => ({
        ...log,
        detail: { ...log.detail },
      }))
      const next = offset + page.length < filtered.length ? String(offset + page.length) : null
      return { logs: page, next_cursor: next }
    })
  }

  return () => {
    api.mailSettings = original.mailSettings
    api.updateMailSettings = original.updateMailSettings
    api.sendTestMail = original.sendTestMail
    api.oauthSettings = original.oauthSettings
    api.updateOAuthSettings = original.updateOAuthSettings
    api.postCategories = original.postCategories
    api.adminPostCategories = original.adminPostCategories
    api.createPostCategory = original.createPostCategory
    api.updatePostCategory = original.updatePostCategory
    api.adminPosts = original.adminPosts
    api.moderatePost = original.moderatePost
    api.deletePost = original.deletePost
    api.auditLogs = original.auditLogs
  }
}
