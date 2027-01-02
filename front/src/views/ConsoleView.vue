<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import PageHeader from '@/components/ui/PageHeader.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UAvatar from '@/components/ui/UAvatar.vue'
import UBadge from '@/components/ui/UBadge.vue'
import Card from '@/components/ui/Card.vue'
import UButton from '@/components/ui/UButton.vue'
import UDescriptions from '@/components/ui/UDescriptions.vue'
import UDrawer from '@/components/ui/UDrawer.vue'
import UEmptyState from '@/components/ui/UEmptyState.vue'
import UField from '@/components/ui/UField.vue'
import UInput from '@/components/ui/UInput.vue'
import ULink from '@/components/ui/ULink.vue'
import ULoading from '@/components/ui/ULoading.vue'
import USegmented from '@/components/ui/USegmented.vue'
import USelect from '@/components/ui/USelect.vue'
import UTable from '@/components/ui/UTable.vue'
import SiteFooter from '@/components/layout/SiteFooter.vue'
import AuditLogPanel from '@/components/console/AuditLogPanel.vue'
import ConsoleOverview from '@/components/console/ConsoleOverview.vue'
import MailPanel from '@/components/console/MailPanel.vue'
import OAuthPanel from '@/components/console/OAuthPanel.vue'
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
  | 'oauth'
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

const userColumns = [
  { key: 'user', label: '用户' },
  { key: 'status', label: '状态' },
  { key: 'created_at', label: '注册时间' },
  { key: 'last_login_at', label: '最近登录' },
  { key: 'actions', label: '操作', align: 'right' as const },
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
  if (auth.can('oauth:settings:read')) {
    accountItems.push({ key: 'oauth', label: '第三方登录', icon: 'key' })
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
  oauth: {
    title: '第三方登录',
    subtitle: '配置 Microsoft 账户 OAuth 登录参数。客户端密钥不会显示。',
  },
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
function formatDate(value?: string | null) {
  return value ? new Date(value).toLocaleString() : '—'
}

const editInfo = computed(() => {
  const user = editing.value
  if (!user) return []
  return [
    { key: 'id', label: '用户 ID', value: user.id },
    { key: 'status', label: '状态', value: accountStatusLabel(user.status) },
    { key: 'created', label: '注册时间', value: formatDate(user.created_at) },
    { key: 'login', label: '最近登录', value: formatDate(user.last_login_at) },
  ]
})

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

onMounted(() => {
  if (!auth.isAuthenticated) return
  void load()
  void loadCatalogs()
})
</script>

<template>
  <div class="console-root">
    <div class="console-shell" :class="{ 'is-collapsed': sidebarCollapsed }">
      <aside id="console-sidebar" class="sidebar">
        <button
          type="button"
          class="sidebar__collapse"
          :class="{ 'is-collapsed': sidebarCollapsed }"
          :aria-label="sidebarCollapsed ? '展开侧栏' : '收起侧栏'"
          :title="sidebarCollapsed ? '展开侧栏' : '收起侧栏'"
          :aria-expanded="!sidebarCollapsed"
          aria-controls="console-sidebar"
          @click="sidebarCollapsed = !sidebarCollapsed"
        >
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="m15 18-6-6 6-6" />
          </svg>
        </button>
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
                <template v-else-if="item.icon === 'key'">
                  <circle cx="8" cy="15" r="4"/><path d="m11 12 9-9M17 6l3 3M14 9l2 2"/>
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
              <UAvatar :name="auth.user?.display_name" tone="green" solid aria-hidden="true" />
              <div>
                <strong>{{ auth.user?.display_name }}</strong>
                <small>账户</small>
              </div>
            </div>
          </template>
          <UAvatar
            v-else
            :name="auth.user?.display_name"
            tone="green"
            solid
            title="我的账户"
          />
        </div>
      </aside>

      <div class="console-column">
        <main class="console-main">
          <PageHeader :title="viewMeta.title" :description="viewMeta.subtitle">
          <template #actions>
            <div class="console__actions">
              <ULink to="/account">我的账户 →</ULink>
            </div>
          </template>
        </PageHeader>

        <UAlert v-if="error" variant="error" class="console__alert">{{ error }}</UAlert>

        <ConsoleOverview
          v-if="activeView === 'overview'"
          :users="users"
          :loading="loading"
          @navigate="activeView = $event"
          @refresh="load"
        />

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
                <UInput
                  v-model="userQuery"
                  size="small"
                  class="user-search"
                  type="search"
                  placeholder="搜索昵称、邮箱或 ID…"
                  aria-label="搜索用户"
                >
                  <template #prefix>
                    <svg class="search-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
                      <circle cx="11" cy="11" r="7" />
                      <path d="m20 20-3.5-3.5" />
                    </svg>
                  </template>
                </UInput>
                <UButton outline :disabled="loading" @click="load">刷新</UButton>
              </div>
            </div>

            <ULoading v-if="loading && !users.length" text="正在加载用户…" />
            <UTable
              v-else-if="filteredUsers.length"
              :columns="userColumns"
              :rows="filteredUsers"
              row-key="id"
              min-width="700px"
            >
              <template #cell-user="{ row }">
                <div class="cell-identity">
                  <UAvatar size="small" :name="row.display_name" aria-hidden="true" />
                  <div class="cell-identity__text">
                    <ULink :to="`/user/${row.id}`" class="cell-identity__title">
                      {{ row.display_name }}
                    </ULink>
                    <div class="cell-identity__sub" :title="row.email">
                      {{ row.email ?? '—' }}
                    </div>
                  </div>
                </div>
              </template>
              <template #cell-status="{ row }">
                <UBadge :tone="accountStatusTone(row.status)">
                  {{ accountStatusLabel(row.status) }}
                </UBadge>
              </template>
              <template #cell-created_at="{ row }">
                <span class="cell-date">{{ formatDate(row.created_at) }}</span>
              </template>
              <template #cell-last_login_at="{ row }">
                <span class="cell-date">{{ formatDate(row.last_login_at) }}</span>
              </template>
              <template #cell-actions="{ row }">
                <div class="row-actions">
                  <UButton size="small" outline @click="openEditor(row)">修改</UButton>
                </div>
              </template>
            </UTable>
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
          <OAuthPanel v-else-if="activeView === 'oauth'" />
          <PostModerationPanel v-else-if="activeView === 'post-moderation'" />
          <PostCategoryPanel v-else-if="activeView === 'post-categories'" />
          <AuditLogPanel v-else-if="activeView === 'audit-logs'" />
        </main>

        <SiteFooter />
      </div>
    </div>

    <UDrawer
      v-if="editing"
      :open="true"
      title="编辑用户"
      :subtitle="`${editing.display_name} · ${editing.email ?? '—'}`"
      @close="closeEditor"
    >
      <UAlert v-if="drawerError" variant="error">{{ drawerError }}</UAlert>
      <UAlert v-if="drawerNotice" variant="success">{{ drawerNotice }}</UAlert>
      <ULoading v-if="drawerLoading" text="正在读取用户权限…" />

      <template v-else>
        <section class="user-drawer__section">
          <h3>角色</h3>
          <UField label="用户角色" for-id="edit-role">
            <USelect
              id="edit-role"
              v-model="editRole"
              class="drawer-select"
              :disabled="!canManageAuthorization || !canUpdateRole || !assignableRoles.includes(editRole)"
            >
              <option v-for="role in roleChoices" :key="role" :value="role">
                {{ roleLabel(role) }}（{{ role }}）
              </option>
            </USelect>
          </UField>
          <p v-if="!canUpdateRole" class="drawer-hint">
            当前账户没有修改角色的权限，仅可调整个人权限覆盖。
          </p>
        </section>

        <section class="user-drawer__section">
          <div class="drawer-section-head">
            <h3>个人权限覆盖</h3>
            <UButton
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
            <USelect
              v-model="newPermission"
              class="override-permission"
              aria-label="选择权限"
              :disabled="!canManageAuthorization || profileSaving"
            >
              <option value="" disabled>选择权限…</option>
              <option v-for="item in availablePermissions" :key="item.permission" :value="item.permission">
                {{ item.permission }} — {{ item.description }}
              </option>
            </USelect>
            <USelect
              v-model="newEffect"
              class="override-effect"
              aria-label="覆盖方式"
              :disabled="!canManageAuthorization || profileSaving"
            >
              <option value="allow">allow</option>
              <option value="deny">deny</option>
            </USelect>
            <UButton
              :disabled="!canManageAuthorization || profileSaving || !newPermission"
              @click="addOverride"
            >
              添加
            </UButton>
          </div>
        </section>

        <section class="user-drawer__section">
          <h3>账户信息</h3>
          <UDescriptions :items="editInfo" layout="vertical" class="drawer-info" />
        </section>
      </template>

      <template #footer>
        <UButton
          :disabled="!canManageAuthorization || profileSaving"
          @click="saveAuthorization"
        >
          {{ profileSaving ? '保存中…' : '保存修改' }}
        </UButton>
        <UButton outline @click="closeEditor">关闭</UButton>
      </template>
    </UDrawer>
  </div>
</template>

<style scoped>
.console-root { width: 100%; }
.console-shell {
  display: flex;
  align-items: stretch;
  min-height: calc(100vh - var(--bar-height));
  min-height: calc(100dvh - var(--bar-height));
}

.sidebar {
  position: sticky;
  top: var(--bar-height);
  flex: 0 0 240px;
  width: 240px;
  height: calc(100vh - var(--bar-height));
  height: calc(100dvh - var(--bar-height));
  display: flex;
  flex-direction: column;
  padding: 16px 12px;
  border-right: 1px solid var(--border);
  background: var(--sidebar-bg, var(--surface));
  overflow: visible;
  transition: width 0.2s ease, flex-basis 0.2s ease;
}
.console-shell.is-collapsed .sidebar { flex-basis: 64px; width: 64px; }

.sidebar__collapse {
  position: absolute;
  top: 80px;
  right: -12px;
  z-index: 5;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 1px solid var(--border);
  border-radius: 50%;
  background: var(--sidebar-bg, var(--surface-strong));
  color: var(--text-muted);
  box-shadow: 0 1px 3px rgba(15, 23, 42, 0.12);
  cursor: pointer;
  transition:
    background-color 0.2s ease,
    color 0.2s ease,
    border-color 0.2s ease,
    box-shadow 0.2s ease;
}

.sidebar__collapse:hover {
  border-color: var(--accent-30);
  background: var(--accent-10);
  color: var(--accent);
  box-shadow: 0 2px 6px rgba(15, 23, 42, 0.16);
}

.sidebar__collapse:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.sidebar__collapse svg {
  width: 14px;
  height: 14px;
  transition: transform 0.3s ease;
}

.sidebar__collapse.is-collapsed svg {
  transform: rotate(180deg);
}

.sidebar__nav {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 18px;
  padding-top: 16px;
  overflow-y: auto;
  scrollbar-width: thin;
}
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
.console-shell.is-collapsed .sidebar__item { justify-content: center; padding-inline: 0; }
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
}
.sidebar__profile strong { display: block; color: var(--text); font-size: 13px; }
.sidebar__profile small { display: block; color: var(--text-muted); font-size: 11px; }

.console-column { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.console-main { flex: 1; min-width: 0; padding: 24px 28px 32px; }
.console__alert { margin-bottom: 12px; }
.console__actions { display: flex; align-items: center; gap: 12px; white-space: nowrap; }

.user-card { width: 100%; }
.console-main .page-header { margin-bottom: 18px; }
.user-search { width: 220px; max-width: 100%; }
.search-icon { width: 15px; height: 15px; }
.cell-date { white-space: nowrap; color: var(--text-muted); font-size: 12px; }

/* 编辑用户抽屉内的分组与权限覆盖 */
.user-drawer__section { padding-bottom: 16px; border-bottom: 1px solid var(--border); }
.user-drawer__section h3 { margin-bottom: 10px; font-size: 15px; }
.drawer-section-head { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
.drawer-hint { margin: 8px 0; color: var(--text-muted); font-size: 12px; }
.user-drawer__section .u-field + .u-field { margin-top: 12px; }
.drawer-select { width: 100%; }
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
.override-permission { flex: 1; min-width: 160px; }
.drawer-info :deep(.u-descriptions__item) {
  padding: 8px 10px;
  border-radius: 10px;
  background: var(--accent-10);
}

@media (max-width: 760px) {
  .sidebar { flex-basis: 64px; width: 64px; }
  .sidebar__collapse { display: none; }
  .sidebar__group-title, .sidebar__label, .sidebar__footer { display: none; }
  .sidebar__item { justify-content: center; }
  .console__actions .u-link { display: none; }
}
</style>
