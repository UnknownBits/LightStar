<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import PageHeader from '@/components/ui/PageHeader.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UBadge from '@/components/ui/UBadge.vue'
import Card from '@/components/ui/Card.vue'
import UButton from '@/components/ui/UButton.vue'
import UEmptyState from '@/components/ui/UEmptyState.vue'
import UField from '@/components/ui/UField.vue'
import ULink from '@/components/ui/ULink.vue'
import ULoading from '@/components/ui/ULoading.vue'
import USegmented from '@/components/ui/USegmented.vue'
import AuditLogPanel from '@/components/console/AuditLogPanel.vue'
import MailPanel from '@/components/console/MailPanel.vue'
import PostModerationPanel from '@/components/console/PostModerationPanel.vue'
import PostCategoryPanel from '@/components/console/PostCategoryPanel.vue'
import {
  ApiError,
  api,
  type AccountStatus,
  type AuthorizationView,
  type PermissionEntry,
  type PublicUser,
  type Role,
} from '@/api'
import { useAuthStore } from '@/stores/auth'
import { accountStatusLabel, accountStatusTone } from '@/utils/account-status'

const auth = useAuthStore()
type ViewKey =
  | 'overview'
  | 'users'
  | 'mail'
  | 'post-moderation'
  | 'post-categories'
  | 'audit-logs'

/** 用户列表行：邮箱仅在有 user:email:read 权限时才返回。 */
type UserListRow = PublicUser & { last_login_at?: string | null }

const users = ref<Array<Omit<UserListRow, 'email'> & { email?: string }>>([])
const activeView = ref<ViewKey>('overview')
const sidebarCollapsed = ref(false)
const error = ref('')
const loading = ref(false)
const userFilter = ref<'' | AccountStatus>('')
const userQuery = ref('')

const editingId = ref('')
const editRole = ref<Role>('user')
const editOverrides = ref<Array<{ permission: string; effect: 'allow' | 'deny' }>>([])
const newPermission = ref('')
const newEffect = ref<'allow' | 'deny'>('allow')
const permissionOptions = ref<PermissionEntry[]>([])
const drawerError = ref('')
const drawerNotice = ref('')
const drawerLoading = ref(false)
const profileSaving = ref(false)

const canManageAuthorization = computed(() => auth.can('user:permission:update'))
const canUpdateRole = computed(() => auth.can('user:role:update'))
const editing = computed(
  () => users.value.find((user) => user.id === editingId.value) ?? null,
)
const roleRank = computed(() => ROLE_ORDER.indexOf(auth.role))
const assignableRoles = computed(() =>
  ROLE_ORDER.filter((role) => ROLE_ORDER.indexOf(role) < roleRank.value),
)
/** 当前角色即使不可授予，也要出现在选项里，否则下拉框会显示空白。 */
const roleChoices = computed(() =>
  assignableRoles.value.includes(editRole.value)
    ? assignableRoles.value
    : [...assignableRoles.value, editRole.value],
)
const availablePermissions = computed(() =>
  permissionOptions.value.filter(
    (item) => !editOverrides.value.some((entry) => entry.permission === item.permission),
  ),
)

const userFilterOptions: Array<{ value: '' | AccountStatus; label: string }> = [
  { value: '', label: '全部' },
  { value: 'active', label: '启用' },
  { value: 'unverified', label: '未验证' },
  { value: 'disabled', label: '禁用' },
]

const ROLE_LABELS: Record<Role, string> = {
  user: '普通用户',
  moderator: '版主',
  admin: '管理员',
  super: '超级管理员',
}
const ROLE_ORDER: Role[] = ['user', 'moderator', 'admin', 'super']

function roleLabel(role?: Role | null): string {
  return role ? ROLE_LABELS[role] : '—'
}

const navGroups = computed(() => {
  const groups: Array<{
    title: string
    items: Array<{ key: ViewKey; label: string; icon: string }>
  }> = [
    {
      title: '工作台',
      items: [{ key: 'overview', label: '概览', icon: 'grid' }],
    },
  ]

  const accountItems: Array<{ key: ViewKey; label: string; icon: string }> = []
  if (auth.can('user:read')) {
    accountItems.push({ key: 'users', label: '用户列表', icon: 'users' })
  }
  if (auth.can('mail:settings:read')) {
    accountItems.push({ key: 'mail', label: '邮件设置', icon: 'mail' })
  }
  if (accountItems.length) {
    groups.push({ title: '账户体系', items: accountItems })
  }

  const postItems: Array<{ key: ViewKey; label: string; icon: string }> = []
  if (auth.can('post:moderate')) {
    postItems.push({ key: 'post-moderation', label: '帖子管理', icon: 'post' })
  }
  if (auth.can('post:category:manage')) {
    postItems.push({ key: 'post-categories', label: '帖子板块', icon: 'folder' })
  }
  if (postItems.length) {
    groups.push({ title: '社区帖子', items: postItems })
  }

  if (auth.can('audit:read')) {
    groups.push({
      title: '安全审计',
      items: [{ key: 'audit-logs', label: '审计日志', icon: 'shield' }],
    })
  }
  return groups
})

const VIEW_META: Record<ViewKey, { title: string; subtitle: string }> = {
  overview: { title: '概览', subtitle: '账户体系的关键指标与近期动态。' },
  users: { title: '用户列表', subtitle: '查看已注册的账户及其状态。' },
  mail: { title: '邮件设置', subtitle: '配置邮箱验证使用的发送通道。密钥不会显示。' },
  'post-moderation': {
    title: '帖子管理',
    subtitle: '审核帖子与评论：置顶、精华、锁定、隐藏、恢复与删除。',
  },
  'post-categories': {
    title: '帖子板块',
    subtitle: '管理板块名称、说明、图标、额外权限要求与启用状态。',
  },
  'audit-logs': {
    title: '审计日志',
    subtitle: '只读查看安全审计事件，按事件与用户筛选。',
  },
}

const viewMeta = computed(() => VIEW_META[activeView.value])
const userCount = computed(() => users.value.length)
const unverifiedCount = computed(
  () => users.value.filter((u) => u.status === 'unverified').length,
)
const filteredUsers = computed(() => {
  const keyword = userQuery.value.trim().toLowerCase()
  return users.value.filter((user) => {
    if (userFilter.value && user.status !== userFilter.value) return false
    if (!keyword) return true
    return (
      user.display_name.toLowerCase().includes(keyword) ||
      (user.email ?? '').toLowerCase().includes(keyword) ||
      user.id.toLowerCase().includes(keyword)
    )
  })
})
const recentUsers = computed(() => users.value.slice(0, 6))

const overviewCards = computed(() => [
  { label: '总用户数', value: users.value.length, tone: 'accent', icon: 'users' },
  { label: '近 7 天注册', value: users.value.filter((u) => isRecent(u.created_at)).length, tone: 'success', icon: 'star' },
  { label: '通行密钥账户', value: users.value.filter((u) => u.passkey_count > 0).length, tone: 'warning', icon: 'shield' },
])

function formatDate(value?: string | null) {
  return value ? new Date(value).toLocaleString() : '—'
}

function isRecent(value?: string | null) {
  if (!value) return false
  return Date.now() - new Date(value).getTime() < 7 * 24 * 60 * 60 * 1000
}

function messageOf(err: unknown, fallback: string): string {
  return err instanceof ApiError ? err.message : fallback
}

async function loadCatalogs() {
  if (!canManageAuthorization.value) return
  try {
    const catalog = await api.permissionCatalog()
    permissionOptions.value = catalog.permissions
  } catch {
    // 权限目录读取失败不阻塞用户列表，抽屉里会提示无法加载。
    }
}

async function load() {
  if (!auth.can('user:read')) {
    users.value = []
    return
  }
  error.value = ''
  loading.value = true
  try {
    users.value = (await api.listUsers()).users
  } catch (err) {
    error.value = messageOf(err, '加载失败')
  } finally {
    loading.value = false
  }
}

async function openEditor(row: (typeof users.value)[number]) {
  editingId.value = row.id
  drawerError.value = ''
  drawerNotice.value = ''
  editOverrides.value = []
  editRole.value = row.role
  if (!canManageAuthorization.value) {
    drawerError.value = '当前账户没有权限管理角色或个人权限。'
    return
  }
  drawerLoading.value = true
  try {
    await loadCatalogs()
    await refreshAuthorization()
  } catch (err) {
    drawerError.value = messageOf(err, '读取用户授权失败')
  } finally {
    drawerLoading.value = false
  }
}

function closeEditor() {
  editingId.value = ''
  editOverrides.value = []
  newPermission.value = ''
  drawerError.value = ''
  drawerNotice.value = ''
}

/** 服务端把个人权限变更写入会话快照后即时生效；这里只更新本地展示态。 */
async function applyAuthorization(view: AuthorizationView) {
  editRole.value = view.role
  editOverrides.value = view.overrides
  newPermission.value = ''
  if (view.user_id === auth.user?.id) await auth.loadMe()
}

async function refreshAuthorization() {
  if (!editingId.value) return
  const view = await api.userAuthorization(editingId.value)
  await applyAuthorization(view)
}

async function saveAuthorization() {
  if (!editingId.value) return
  drawerError.value = ''
  drawerNotice.value = ''
  profileSaving.value = true
  try {
    const view = await api.setUserAuthorization(editingId.value, {
      role: editRole.value,
      overrides: editOverrides.value,
    })
    await applyAuthorization(view)
    drawerNotice.value = '角色与权限已保存'
    await load()
  } catch (err) {
    drawerError.value = messageOf(err, '保存失败')
  } finally {
    profileSaving.value = false
  }
}

async function clearOverrides() {
  if (!editingId.value) return
  drawerError.value = ''
  drawerNotice.value = ''
  profileSaving.value = true
  try {
    const view = await api.clearUserAuthorization(editingId.value)
    await applyAuthorization(view)
    drawerNotice.value = '个人权限覆盖已清空'
    await load()
  } catch (err) {
    drawerError.value = messageOf(err, '清空失败')
  } finally {
    profileSaving.value = false
  }
}

async function addOverride() {
  if (!editingId.value || !newPermission.value) return
  drawerError.value = ''
  drawerNotice.value = ''
  profileSaving.value = true
  try {
    const view = await api.setUserAuthorization(editingId.value, {
      role: editRole.value,
      overrides: [
        ...editOverrides.value,
        { permission: newPermission.value, effect: newEffect.value },
      ],
    })
    await applyAuthorization(view)
    drawerNotice.value = '个人权限已添加'
  } catch (err) {
    drawerError.value = messageOf(err, '添加失败')
  } finally {
    profileSaving.value = false
  }
}

async function removeOverride(permission: string) {
  if (!editingId.value) return
  drawerError.value = ''
  drawerNotice.value = ''
  profileSaving.value = true
  try {
    const view = await api.setUserAuthorization(editingId.value, {
      role: editRole.value,
      overrides: editOverrides.value.filter((item) => item.permission !== permission),
    })
    await applyAuthorization(view)
    drawerNotice.value = '个人权限已移除'
  } catch (err) {
    drawerError.value = messageOf(err, '移除失败')
  } finally {
    profileSaving.value = false
  }
}

function onEscape(event: KeyboardEvent) {
  if (event.key === 'Escape') closeEditor()
}

onMounted(() => {
  if (!auth.isAuthenticated) return
  void load()
  void loadCatalogs()
})
</script>

<template>
  <div class="console-root">
    <div class="console-shell" :class="{ 'is-collapsed': sidebarCollapsed }">
      <aside class="sidebar">
        <nav class="sidebar__nav">
          <div v-for="group in navGroups" :key="group.title" class="sidebar__group">
            <div v-if="!sidebarCollapsed" class="sidebar__group-title">{{ group.title }}</div>
            <button
              v-for="item in group.items"
              :key="item.key"
              class="sidebar__item"
              :class="{ active: activeView === item.key }"
              :title="item.label"
              @click="activeView = item.key"
            >
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
                <template v-if="item.icon === 'grid'">
                  <rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/>
                  <rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>
                </template>
                <template v-else-if="item.icon === 'mail'">
                  <rect x="3" y="5" width="18" height="14" rx="2"/><path d="m3 7 9 6 9-6"/>
                </template>
                <template v-else-if="item.icon === 'post'">
                  <path d="M7 3h7l5 5v13H7z"/><path d="M14 3v5h5"/><path d="M10 13h6M10 17h5"/>
                </template>
                <template v-else-if="item.icon === 'folder'">
                  <path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>
                </template>
                <template v-else-if="item.icon === 'shield'">
                  <path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z"/><path d="m9 12 2 2 4-4"/>
                </template>
                <template v-else>
                  <circle cx="9" cy="8" r="3.2"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6"/>
                  <path d="M16 5.5a3 3 0 0 1 0 5.6M18 14c2 .9 3 2.6 3 4.5"/>
                </template>
              </svg>
              <span v-if="!sidebarCollapsed" class="sidebar__label">{{ item.label }}</span>
            </button>
          </div>
        </nav>

        <div class="sidebar__footer">
          <template v-if="!sidebarCollapsed">
            <div class="sidebar__profile">
              <span class="sidebar__avatar">{{ (auth.user?.display_name ?? 'A').slice(0, 1).toUpperCase() }}</span>
              <div>
                <strong>{{ auth.user?.display_name }}</strong>
                <small>账户</small>
              </div>
            </div>
            <ULink to="/account">我的账户</ULink>
            <ULink to="/">返回首页</ULink>
          </template>
          <span v-else class="sidebar__avatar" title="我的账户">A</span>
        </div>
      </aside>

      <main class="console-main">
        <PageHeader :title="viewMeta.title" :description="viewMeta.subtitle">
          <template #actions>
            <div class="console__actions">
              <UButton size="small" outline @click="sidebarCollapsed = !sidebarCollapsed">
                {{ sidebarCollapsed ? '展开侧栏' : '收起侧栏' }}
              </UButton>
              <ULink to="/account">我的账户 →</ULink>
            </div>
          </template>
        </PageHeader>

        <UAlert v-if="error" variant="error" class="console__alert">{{ error }}</UAlert>

        <template v-if="activeView === 'overview'">
          <div v-if="auth.can('user:read')" class="stats-grid">
            <Card v-for="card in overviewCards" :key="card.label" class="stat">
              <template #head>
                <span class="stat__icon" :class="`stat__icon--${card.tone}`" aria-hidden="true">
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
                    <template v-if="card.icon === 'users'">
                      <circle cx="9" cy="8" r="3.2"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6"/>
                    </template>
                    <template v-else-if="card.icon === 'star'">
                      <path d="m12 3 2.7 5.6 6.1.9-4.4 4.3 1 6.1-5.4-2.9-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z"/>
                    </template>
                    <template v-else>
                      <path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z"/>
                    </template>
                  </svg>
                </span>
                <span class="stat__label">{{ card.label }}</span>
              </template>
              <div class="stat__value">{{ card.value }}</div>
            </Card>
          </div>

          <div
            class="overview-grid"
            :class="{ 'overview-grid--single': !auth.can('user:read') }"
          >
            <Card v-if="auth.can('user:read')" title="近期用户" icon="🕘">
              <div class="recent-head">
                <span>用户</span>
                <span>注册时间</span>
              </div>
              <ul class="recent">
                <li v-for="row in recentUsers" :key="row.id">
                  <div class="recent-user">
                    <ULink :to="`/user/${row.id}`">{{ row.display_name }}</ULink>
                    <small :title="row.email">{{ row.email ?? '—' }}</small>
                  </div>
                  <span class="recent-date">{{ formatDate(row.created_at) }}</span>
                </li>
              </ul>
              <p v-if="!recentUsers.length" class="intro">暂无用户数据。</p>
            </Card>

            <Card title="快捷操作" icon="⚡">
              <div class="quick">
                <UButton v-if="auth.can('user:read')" size="small" @click="activeView = 'users'">
                  查看用户列表
                </UButton>
                <UButton
                  v-if="auth.can('post:moderate')"
                  size="small"
                  @click="activeView = 'post-moderation'"
                >
                  帖子管理
                </UButton>
                <UButton
                  v-if="auth.can('post:category:manage')"
                  size="small"
                  @click="activeView = 'post-categories'"
                >
                  管理帖子板块
                </UButton>
                <UButton
                  v-if="auth.can('audit:read')"
                  size="small"
                  @click="activeView = 'audit-logs'"
                >
                  审计日志
                </UButton>
                <UButton
                  v-if="auth.can('user:read')"
                  size="small"
                  outline
                  @click="load"
                  :disabled="loading"
                >
                  刷新数据
                </UButton>
                <ULink to="/posts">社区帖子广场 →</ULink>
              </div>
            </Card>
          </div>
        </template>

        <template v-else-if="activeView === 'users'">
          <Card title="用户列表" icon="👥" class="user-card">
            <div class="table-toolbar">
              <USegmented
                v-model="userFilter"
                :options="userFilterOptions"
                appearance="pill"
                aria-label="按状态筛选用户"
              />
              <div class="table-toolbar__group">
                <div class="search-field">
                  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
                    <circle cx="11" cy="11" r="7" />
                    <path d="m20 20-3.5-3.5" />
                  </svg>
                  <input
                    v-model="userQuery"
                    type="search"
                    placeholder="搜索昵称、邮箱或 ID…"
                    aria-label="搜索用户"
                  >
                </div>
                <UButton size="small" outline :disabled="loading" @click="load">刷新</UButton>
              </div>
            </div>

            <ULoading v-if="loading && !users.length" text="正在加载用户…" />
            <div v-else-if="filteredUsers.length" class="table-scroll">
              <table class="data-table users-table">
                <thead>
                  <tr>
                    <th scope="col">用户</th>
                    <th scope="col">状态</th>
                    <th scope="col">注册时间</th>
                    <th scope="col">最近登录</th>
                    <th scope="col" class="cell-actions">操作</th>
                  </tr>
                </thead>
                <tbody>
                  <tr v-for="row in filteredUsers" :key="row.id">
                    <td>
                      <div class="cell-identity">
                        <span class="cell-avatar" aria-hidden="true">
                          {{ (row.display_name || '?').slice(0, 1).toUpperCase() }}
                        </span>
                        <div class="cell-identity__text">
                          <ULink :to="`/user/${row.id}`" class="cell-identity__title">
                            {{ row.display_name }}
                          </ULink>
                          <div class="cell-identity__sub" :title="row.email">
                            {{ row.email ?? '—' }}
                          </div>
                        </div>
                      </div>
                    </td>
                    <td>
                      <UBadge :tone="accountStatusTone(row.status)">
                        {{ accountStatusLabel(row.status) }}
                      </UBadge>
                    </td>
                    <td class="cell-date">{{ formatDate(row.created_at) }}</td>
                    <td class="cell-date">{{ formatDate(row.last_login_at) }}</td>
                    <td class="cell-actions">
                      <div class="row-actions">
                        <UButton size="small" outline @click="openEditor(row)">修改</UButton>
                      </div>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
            <UEmptyState v-else plain description="没有符合条件的用户。" />

            <div v-if="users.length" class="table-footer">
              <span>
                {{
                  userQuery.trim() || userFilter
                    ? `筛选出 ${filteredUsers.length} 位，共 ${userCount} 位用户`
                    : `共 ${userCount} 位用户`
                }}
                <template v-if="unverifiedCount"> · {{ unverifiedCount }} 位未验证</template>
              </span>
            </div>
          </Card>
        </template>

        <MailPanel v-else-if="activeView === 'mail'" />
        <PostModerationPanel v-else-if="activeView === 'post-moderation'" />
        <PostCategoryPanel v-else-if="activeView === 'post-categories'" />
        <AuditLogPanel v-else-if="activeView === 'audit-logs'" />
      </main>
    </div>

    <template v-if="editing">
      <div class="drawer-mask" @click="closeEditor"></div>
      <aside
        class="user-drawer"
        role="dialog"
        aria-modal="true"
        aria-label="编辑用户"
      >
        <header class="user-drawer__head">
          <div>
            <h2>编辑用户</h2>
            <p>{{ editing.display_name }} · {{ editing.email ?? '—' }}</p>
          </div>
          <button class="user-drawer__close" type="button" aria-label="关闭" @click="closeEditor">
            ×
          </button>
        </header>

        <div class="user-drawer__body" tabindex="-1" @keydown="onEscape">
          <UAlert v-if="drawerError" variant="error">{{ drawerError }}</UAlert>
          <UAlert v-if="drawerNotice" variant="success">{{ drawerNotice }}</UAlert>
          <ULoading v-if="drawerLoading" text="正在读取用户权限…" />

          <template v-else>
            <section class="user-drawer__section">
              <h3>角色</h3>
              <UField label="用户角色" for-id="edit-role">
                <select
                  id="edit-role"
                  v-model="editRole"
                  :disabled="!canManageAuthorization || !canUpdateRole || !assignableRoles.includes(editRole)"
                >
                  <option v-for="role in roleChoices" :key="role" :value="role">
                    {{ roleLabel(role) }}（{{ role }}）
                  </option>
                </select>
              </UField>
              <p v-if="!canUpdateRole" class="drawer-hint">
                当前账户没有修改角色的权限，仅可调整个人权限覆盖。
              </p>
            </section>

            <section class="user-drawer__section">
              <div class="drawer-section-head">
                <h3>个人权限覆盖</h3>
                <UButton
                  size="small"
                  type="danger"
                  outline
                  :disabled="!canManageAuthorization || profileSaving || !editOverrides.length"
                  @click="clearOverrides"
                >
                  清空全部
                </UButton>
              </div>
              <p class="drawer-hint">有效权限 = 角色继承权限 ∪ allow − deny；deny 始终优先。</p>

              <ul v-if="editOverrides.length" class="override-list">
                <li v-for="item in editOverrides" :key="item.permission">
                  <UBadge :tone="item.effect === 'deny' ? 'danger' : 'success'">
                    {{ item.effect === 'deny' ? '拒绝' : '允许' }}
                  </UBadge>
                  <code>{{ item.permission }}</code>
                  <UButton
                    size="small"
                    outline
                    :disabled="!canManageAuthorization || profileSaving"
                    @click="removeOverride(item.permission)"
                  >
                    移除
                  </UButton>
                </li>
              </ul>
              <UEmptyState v-else plain description="该用户没有个人权限覆盖。" />

              <div class="override-add">
                <select v-model="newPermission" aria-label="选择权限" :disabled="!canManageAuthorization || profileSaving">
                  <option value="" disabled>选择权限…</option>
                  <option v-for="item in availablePermissions" :key="item.permission" :value="item.permission">
                    {{ item.permission }} — {{ item.description }}
                  </option>
                </select>
                <select v-model="newEffect" aria-label="覆盖方式" :disabled="!canManageAuthorization || profileSaving">
                  <option value="allow">allow</option>
                  <option value="deny">deny</option>
                </select>
                <UButton
                  size="small"
                  :disabled="!canManageAuthorization || profileSaving || !newPermission"
                  @click="addOverride"
                >
                  添加
                </UButton>
              </div>
            </section>

            <section class="user-drawer__section">
              <h3>账户信息</h3>
              <dl class="drawer-info">
                <div><dt>用户 ID</dt><dd>{{ editing.id }}</dd></div>
                <div><dt>状态</dt><dd>{{ accountStatusLabel(editing.status) }}</dd></div>
                <div><dt>注册时间</dt><dd>{{ formatDate(editing.created_at) }}</dd></div>
                <div><dt>最近登录</dt><dd>{{ formatDate(editing.last_login_at) }}</dd></div>
              </dl>
            </section>

            <div class="user-drawer__actions">
              <UButton
                :disabled="!canManageAuthorization || profileSaving"
                @click="saveAuthorization"
              >
                {{ profileSaving ? '保存中…' : '保存修改' }}
              </UButton>
              <UButton outline @click="closeEditor">关闭</UButton>
            </div>
          </template>
        </div>
      </aside>
    </template>
  </div>
</template>

<style scoped>
.console-root { width: 100%; }
.console-shell { display: flex; align-items: stretch; }

.sidebar {
  position: sticky;
  top: 64px;
  flex: 0 0 240px;
  width: 240px;
  height: calc(100vh - 64px);
  display: flex;
  flex-direction: column;
  padding: 16px 12px;
  border-right: 1px solid var(--border);
  background: var(--sidebar-bg, var(--surface));
  overflow-y: auto;
  transition: width 0.2s ease, flex-basis 0.2s ease;
}
.console-shell.is-collapsed .sidebar { flex-basis: 72px; width: 72px; }

.sidebar__nav { flex: 1; display: flex; flex-direction: column; gap: 18px; padding-top: 16px; }
.sidebar__group-title {
  padding: 0 10px 6px;
  color: var(--text-muted);
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.5px;
}
.sidebar__item {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 9px 10px;
  border: 0;
  border-radius: 10px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
  transition: background-color 0.2s ease, color 0.2s ease;
}
.sidebar__item svg { width: 18px; height: 18px; flex: 0 0 18px; }
.sidebar__item:hover { background: var(--accent-10); color: var(--accent); }
.sidebar__item.active { background: var(--accent-10); color: var(--accent); font-weight: 600; }
.sidebar__label { white-space: nowrap; }

.sidebar__footer {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding-top: 14px;
  border-top: 1px solid var(--border);
  font-size: 12px;
}
.sidebar__footer small { color: var(--text-muted); font-size: 11px; }
.console-shell.is-collapsed .sidebar__footer { align-items: center; }
.sidebar__profile {
  display: flex;
  align-items: center;
  gap: 10px;
  padding-bottom: 10px;
  margin-bottom: 4px;
  border-bottom: 1px solid var(--border);
}
.sidebar__avatar {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  flex: 0 0 34px;
  border-radius: 50%;
  background: var(--success);
  color: #fff;
  font-size: 13px;
  font-weight: 700;
}
.sidebar__profile strong { display: block; color: var(--text); font-size: 13px; }
.sidebar__profile small { display: block; color: var(--text-muted); font-size: 11px; }

.console-main { flex: 1; min-width: 0; padding: 24px 28px 40px; }
.console__alert { margin-bottom: 12px; }
.console__actions { display: flex; align-items: center; gap: 12px; white-space: nowrap; }

.stats-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 14px; }
.stat__icon {
  display: inline-flex; align-items: center; justify-content: center;
  width: 34px; height: 34px; border-radius: 10px;
  background: var(--accent-10); color: var(--accent);
}
.stat__icon svg { width: 18px; height: 18px; }
.stat__icon--success { color: var(--success); background: var(--success-10); }
.stat__icon--warning { color: var(--warning); background: var(--warning-10); }
.stat__label { color: var(--text); font-size: 13px; font-weight: 600; }
.stat__value { margin-top: 6px; color: var(--text); font-size: 28px; font-weight: 700; line-height: 1.2; }

.overview-grid { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(240px, 1fr); gap: 14px; margin-top: 16px; }
.overview-grid--single { grid-template-columns: minmax(0, 1fr); }
.recent-head, .recent li {
  display: grid;
  grid-template-columns: minmax(0, 1.6fr) minmax(140px, 1fr);
  align-items: center;
  gap: 12px;
  padding: 8px 0;
  border-bottom: 1px solid var(--border);
}
.recent-head { color: var(--text-muted); font-size: 11px; font-weight: 600; padding-top: 0; }
.recent { display: flex; flex-direction: column; list-style: none; }
.recent li:last-child { border-bottom: 0; }
.recent-user { min-width: 0; }
.recent strong { display: block; color: var(--text); font-size: 13px; }
.recent small { display: block; color: var(--text-muted); font-size: 11px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.recent-date { color: var(--text-muted); font-size: 12px; white-space: nowrap; }
.quick { display: flex; flex-direction: column; gap: 8px; }

.user-card { width: 100%; }
.console-main .page-header { margin-bottom: 18px; }
.users-table { min-width: 700px; }
.cell-date { white-space: nowrap; color: var(--text-muted); font-size: 12px; }
.intro { font-size: 13px; }

/* 编辑用户：遮罩 + 右侧抽屉 */
.drawer-mask {
  position: fixed;
  inset: 0;
  z-index: 40;
  background: rgba(0, 0, 0, .55);
  backdrop-filter: blur(2px);
}
.user-drawer {
  position: fixed;
  top: 0;
  right: 0;
  bottom: 0;
  z-index: 41;
  width: min(460px, 100vw);
  display: flex;
  flex-direction: column;
  border-left: 1px solid var(--border);
  background: var(--surface-strong);
  box-shadow: -12px 0 40px rgba(0, 0, 0, .3);
}
.user-drawer__head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  padding: 20px;
  border-bottom: 1px solid var(--border);
}
.user-drawer__head h2 { font-size: 20px; }
.user-drawer__head p { margin-top: 2px; font-size: 12px; overflow-wrap: anywhere; }
.user-drawer__close {
  border: 0;
  background: transparent;
  color: var(--text-muted);
  font-size: 28px;
  line-height: 1;
  cursor: pointer;
}
.user-drawer__close:hover { color: var(--text); }
.user-drawer__body {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 20px;
  overflow-y: auto;
}
.user-drawer__section { padding-bottom: 16px; border-bottom: 1px solid var(--border); }
.user-drawer__section h3 { margin-bottom: 10px; font-size: 15px; }
.drawer-section-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.drawer-hint { color: var(--text-muted); font-size: 12px; }
.user-drawer__section .u-field + .u-field { margin-top: 12px; }
.user-drawer__section select {
  width: 100%;
  padding: 9px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  font-size: 13px;
  outline: 0;
}
.user-drawer__section select:focus { border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-10); }
.user-drawer__section select:disabled { opacity: .65; cursor: not-allowed; }
.override-list { display: flex; flex-direction: column; gap: 8px; margin: 12px 0; list-style: none; }
.override-list li {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: 10px;
}
.override-list code { flex: 1; color: var(--text); font-size: 12px; overflow-wrap: anywhere; }
.override-add { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 12px; }
.override-add select { flex: 1; min-width: 160px; }
.drawer-info { display: flex; flex-direction: column; gap: 8px; }
.drawer-info div { padding: 8px 10px; border-radius: 10px; background: var(--accent-10); }
.drawer-info dt { color: var(--text-muted); font-size: 12px; }
.drawer-info dd { color: var(--text); font-size: 13px; overflow-wrap: anywhere; }
.user-drawer__actions { display: flex; flex-wrap: wrap; gap: 10px; }

@media (max-width: 900px) {
  .overview-grid { grid-template-columns: 1fr; }
}
@media (max-width: 760px) {
  .sidebar { flex-basis: 64px; width: 64px; }
  .sidebar__group-title, .sidebar__label, .sidebar__footer { display: none; }
  .sidebar__item { justify-content: center; }
  .console__actions .u-link { display: none; }
  .recent-head, .recent li { grid-template-columns: minmax(0, 1fr); }
  .recent-date { display: none; }
}
</style>
