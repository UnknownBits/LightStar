<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import Card from '@/components/Card.vue'
import UButton from '@/components/u-button.vue'
import ULink from '@/components/u-link.vue'
import { ApiError, api, type PublicUser } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
type Role = 'user' | 'moderator' | 'admin'
type ViewKey = 'overview' | 'users' | 'permissions'

const users = ref<Array<PublicUser & { last_login_at?: string | null }>>([])
const activeView = ref<ViewKey>('overview')
const sidebarCollapsed = ref(false)
const editingId = ref('')
const editName = ref('')
const editEmail = ref('')
const overrides = ref<Array<{ permission: string; effect: 'allow' | 'deny' }>>([])
const newPermission = ref('')
const newEffect = ref<'allow' | 'deny'>('allow')
const error = ref('')
const notice = ref('')
const loading = ref(false)
const confirmingDelete = ref(false)

const PERMISSION_OPTIONS = [
  'note:read',
  'note:write:any',
  'passkey:manage:any',
  'user:ban',
  'user:set_role',
  'console:access',
  'admin:panel',
]

const PERMISSION_INFO: Record<string, string> = {
  'note:read': '读取所有用户的笔记',
  'note:write:any': '修改任意用户的笔记',
  'passkey:manage:any': '管理任意用户的通行密钥',
  'user:ban': '删除用户账户',
  'user:set_role': '修改用户角色与资料',
  'console:access': '访问管理控制台',
  'admin:panel': '查看管理面板与用户列表',
}

const navGroups = [
  {
    title: '工作台',
    items: [{ key: 'overview' as ViewKey, label: '概览', icon: 'grid' }],
  },
  {
    title: '账户体系',
    items: [
      { key: 'users' as ViewKey, label: '用户管理', icon: 'users' },
      { key: 'permissions' as ViewKey, label: '权限说明', icon: 'shield' },
    ],
  },
]

const VIEW_META: Record<ViewKey, { title: string; subtitle: string }> = {
  overview: { title: '概览', subtitle: '账户体系的关键指标与近期动态。' },
  users: { title: '用户管理', subtitle: '管理账户、角色、资料与通行密钥。' },
  permissions: { title: '权限说明', subtitle: '系统内置权限标识及其作用范围。' },
}

const viewMeta = computed(() => VIEW_META[activeView.value])
const editing = computed(() => users.value.find((u) => u.id === editingId.value) ?? null)
const canManage = computed(() => auth.can('user:set_role'))

const adminCount = computed(() => users.value.filter((u) => u.role === 'admin').length)
const moderatorCount = computed(() => users.value.filter((u) => u.role === 'moderator').length)
const userCount = computed(() => users.value.filter((u) => u.role === 'user').length)
const recentUsers = computed(() => users.value.slice(0, 6))

const overviewCards = computed(() => [
  { label: '总用户数', value: users.value.length, tone: 'accent', icon: 'users' },
  { label: '管理员', value: adminCount.value, tone: 'success', icon: 'shield' },
  { label: '版主', value: moderatorCount.value, tone: 'info', icon: 'star' },
  { label: '普通用户', value: userCount.value, tone: 'warning', icon: 'user' },
])

function formatDate(value?: string | null) {
  return value ? new Date(value).toLocaleString() : '—'
}

async function load() {
  error.value = ''
  loading.value = true
  try {
    users.value = (await api.adminUsers()).users
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '加载失败'
  } finally {
    loading.value = false
  }
}

async function openEditor(row: PublicUser) {
  editingId.value = row.id
  editName.value = row.display_name
  editEmail.value = row.email
  notice.value = ''
  error.value = ''
  await loadOverrides()
}

function closeEditor() {
  editingId.value = ''
  overrides.value = []
  newPermission.value = ''
  confirmingDelete.value = false
}

async function loadOverrides() {
  if (!editingId.value) {
    overrides.value = []
    return
  }
  try {
    overrides.value = (await api.userPermissions(editingId.value)).permissions
  } catch {
    overrides.value = []
  }
}

async function changeRole(row: PublicUser, role: Role) {
  error.value = ''
  notice.value = ''
  loading.value = true
  try {
    await api.setUserRole(row.id, role)
    notice.value = `已将 ${row.display_name} 设为 ${role}`
    await load()
    if (row.id === auth.user?.id) await auth.loadMe()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '操作失败'
  } finally {
    loading.value = false
  }
}

function onRoleChange(row: PublicUser, event: Event) {
  const role = (event.target as HTMLSelectElement).value as Role
  if (role !== row.role) void changeRole(row, role)
}

async function saveProfile() {
  if (!editing.value) return
  error.value = ''
  loading.value = true
  try {
    await api.updateUser(editing.value.id, {
      display_name: editName.value.trim() || undefined,
      email: editEmail.value.trim() || undefined,
    })
    notice.value = '资料已保存'
    await load()
    if (editing.value.id === auth.user?.id) await auth.loadMe()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '保存失败'
  } finally {
    loading.value = false
  }
}

async function deleteAccount() {
  if (!editing.value || editing.value.id === auth.user?.id) return
  confirmingDelete.value = false
  error.value = ''
  loading.value = true
  try {
    await api.deleteUser(editing.value.id)
    notice.value = `已删除账户 ${editing.value.display_name}`
    closeEditor()
    await load()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '删除失败'
  } finally {
    loading.value = false
  }
}

async function addOverride() {
  if (!editingId.value || !newPermission.value.trim()) return
  error.value = ''
  try {
    await api.setUserPermission(editingId.value, {
      permission: newPermission.value.trim(),
      effect: newEffect.value,
    })
    notice.value = '权限覆盖已保存'
    newPermission.value = ''
    await loadOverrides()
    if (editingId.value === auth.user?.id) await auth.loadMe()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '保存失败'
  }
}

async function removeOverride(permission: string) {
  if (!editingId.value) return
  error.value = ''
  try {
    await api.deleteUserPermission(editingId.value, permission)
    notice.value = '权限覆盖已移除'
    await loadOverrides()
    if (editingId.value === auth.user?.id) await auth.loadMe()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '删除失败'
  }
}

onMounted(() => {
  if (auth.can('admin:panel')) void load()
})
</script>

<template>
  <div class="console-root">
    <div v-if="!auth.can('admin:panel')" class="denied">
      <Card title="无访问权限" icon="🔒">
        <p>你的账户没有管理员权限。</p>
        <template #footer><p><ULink to="/account">返回我的账户</ULink></p></template>
      </Card>
    </div>

    <template v-else>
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
                  <template v-else-if="item.icon === 'users'">
                    <circle cx="9" cy="8" r="3.2"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6"/>
                    <path d="M16 5.5a3 3 0 0 1 0 5.6M18 14c2 .9 3 2.6 3 4.5"/>
                  </template>
                  <template v-else>
                    <path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z"/>
                    <path d="m9 12 2 2 4-4"/>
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
                  <small>Admin</small>
                </div>
              </div>
              <ULink to="/account">我的账户</ULink>
              <ULink to="/">返回首页</ULink>
            </template>
            <span v-else class="sidebar__avatar" title="管理员">A</span>
          </div>
        </aside>

        <main class="console-main">
          <div class="console__head">
            <div>
              <h1>{{ viewMeta.title }}</h1>
              <p>{{ viewMeta.subtitle }}</p>
            </div>
            <div class="console__actions">
              <UButton size="small" outline @click="sidebarCollapsed = !sidebarCollapsed">
                {{ sidebarCollapsed ? '展开侧栏' : '收起侧栏' }}
              </UButton>
              <ULink to="/account">我的账户 →</ULink>
            </div>
          </div>

          <div v-if="error" class="alert" role="alert">{{ error }}</div>
          <div v-if="notice" class="notice" role="status">{{ notice }}</div>

          <!-- 概览 -->
          <template v-if="activeView === 'overview'">
            <div class="stats-grid">
              <Card v-for="card in overviewCards" :key="card.label" class="stat">
                <template #head>
                  <span class="stat__icon" :class="`stat__icon--${card.tone}`" aria-hidden="true">
                    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round">
                      <template v-if="card.icon === 'users'">
                        <circle cx="9" cy="8" r="3.2"/><path d="M3 20c0-3.3 2.7-6 6-6s6 2.7 6 6"/>
                      </template>
                      <template v-else-if="card.icon === 'shield'">
                        <path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6z"/>
                      </template>
                      <template v-else-if="card.icon === 'star'">
                        <path d="m12 3 2.7 5.6 6.1.9-4.4 4.3 1 6.1-5.4-2.9-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z"/>
                      </template>
                      <template v-else>
                        <circle cx="12" cy="8" r="4"/><path d="M4 20c0-3.3 3.6-6 8-6s8 2.7 8 6"/>
                      </template>
                    </svg>
                  </span>
                  <span class="stat__label">{{ card.label }}</span>
                </template>
                <div class="stat__value">{{ card.value }}</div>
              </Card>
            </div>

            <div class="overview-grid">
              <Card title="近期用户" icon="🕘">
                <div class="recent-head">
                  <span>用户</span>
                  <span>注册时间</span>
                  <span>角色</span>
                </div>
                <ul class="recent">
                  <li v-for="row in recentUsers" :key="row.id">
                    <div class="recent-user">
                      <strong>{{ row.display_name }}</strong>
                      <small :title="row.email">{{ row.email }}</small>
                    </div>
                    <span class="recent-date">{{ formatDate(row.created_at) }}</span>
                    <span class="badge" :class="`badge--${row.role}`">{{ row.role }}</span>
                  </li>
                </ul>
                <p v-if="!recentUsers.length" class="intro">暂无用户数据。</p>
              </Card>

              <Card title="快捷操作" icon="⚡">
                <div class="quick">
                  <UButton size="small" @click="activeView = 'users'">管理用户</UButton>
                  <UButton size="small" outline @click="activeView = 'permissions'">查看权限</UButton>
                  <UButton size="small" outline @click="load" :disabled="loading">刷新数据</UButton>
                </div>
              </Card>
            </div>
          </template>

          <!-- 用户管理 -->
          <template v-else-if="activeView === 'users'">
            <Card title="账户列表" icon="👥" class="user-card">
              <div class="toolbar">
                <p>共 {{ users.length }} 位用户</p>
                <UButton size="small" outline :disabled="loading" @click="load">刷新</UButton>
              </div>
              <div class="table-scroll">
                <table>
                  <thead>
                    <tr>
                      <th>用户</th>
                      <th>邮箱</th>
                      <th>角色</th>
                      <th>最近登录</th>
                      <th>操作</th>
                    </tr>
                  </thead>
                  <tbody>
                    <tr v-for="row in users" :key="row.id">
                      <td class="cell-name">{{ row.display_name }}</td>
                      <td class="cell-email" :title="row.email">{{ row.email }}</td>
                      <td><span class="badge" :class="`badge--${row.role}`">{{ row.role }}</span></td>
                      <td class="cell-date">{{ formatDate(row.last_login_at) }}</td>
                      <td><UButton size="small" outline @click="openEditor(row)">修改</UButton></td>
                    </tr>
                  </tbody>
                </table>
              </div>
            </Card>
          </template>

          <!-- 权限说明 -->
          <template v-else>
            <Card title="权限标识" icon="🔐" class="permission-card">
              <p class="intro">角色自带基础权限；个人级 allow / deny 覆盖优先级更高，可在「用户管理」的编辑抽屉中配置。</p>
              <ul class="permission-list">
                <li v-for="option in PERMISSION_OPTIONS" :key="option">
                  <code>{{ option }}</code>
                  <span>{{ PERMISSION_INFO[option] }}</span>
                </li>
              </ul>
            </Card>
          </template>
        </main>
      </div>

      <!-- 遮罩 + 右侧抽屉 -->
      <div v-if="editing" class="drawer-mask" @click="closeEditor"></div>
      <aside v-if="editing" class="drawer" role="dialog" aria-label="编辑用户">
        <header class="drawer__head">
          <div>
            <h2>编辑用户</h2>
            <p>{{ editing.email }}</p>
          </div>
          <button class="drawer__close" aria-label="关闭" @click="closeEditor">×</button>
        </header>

        <div class="drawer__body">
          <div v-if="error" class="alert" role="alert">{{ error }}</div>
          <div v-if="notice" class="notice" role="status">{{ notice }}</div>

          <section class="drawer__section">
            <h3>账户详情</h3>
            <dl class="info">
              <div><dt>用户 ID</dt><dd>{{ editing.id }}</dd></div>
              <div><dt>注册时间</dt><dd>{{ formatDate(editing.created_at) }}</dd></div>
              <div><dt>最近登录</dt><dd>{{ formatDate(editing.last_login_at) }}</dd></div>
            </dl>
          </section>

          <section class="drawer__section">
            <h3>基本资料</h3>
            <div class="field">
              <label for="edit-name">昵称</label>
              <input id="edit-name" v-model="editName" type="text" maxlength="32" :disabled="!canManage">
            </div>
            <div class="field">
              <label for="edit-email">邮箱</label>
              <input id="edit-email" v-model="editEmail" type="email" :disabled="!canManage">
            </div>
            <div class="field">
              <label for="edit-role">角色</label>
              <select id="edit-role" :value="editing.role" :disabled="!canManage" @change="onRoleChange(editing, $event)">
                <option value="user">user</option>
                <option value="moderator">moderator</option>
                <option value="admin">admin</option>
              </select>
            </div>
            <div class="profile-actions">
              <UButton size="small" :disabled="!canManage || loading" @click="saveProfile">保存资料</UButton>
              <UButton
                type="danger"
                outline
                size="small"
                :disabled="!canManage || loading || editing.id === auth.user?.id"
                :title="editing.id === auth.user?.id ? '不能删除当前账户' : '删除账户'"
                @click="confirmingDelete = true"
              >
                删除账户
              </UButton>
            </div>
          </section>

          <section class="drawer__section">
            <h3>权限覆盖</h3>
            <p class="intro">角色基础权限之上追加或回收权限；deny 优先于 allow。</p>
            <ul v-if="overrides.length" class="overrides">
              <li v-for="item in overrides" :key="item.permission">
                <span class="badge" :class="`badge--${item.effect}`">{{ item.effect }}</span>
                <code>{{ item.permission }}</code>
                <UButton size="small" type="danger" outline :disabled="!canManage" @click="removeOverride(item.permission)">移除</UButton>
              </li>
            </ul>
            <p v-else class="intro">该用户没有个人权限覆盖。</p>
            <div class="add-permission">
              <select v-model="newPermission" aria-label="选择权限" :disabled="!canManage">
                <option value="" disabled>选择权限…</option>
                <option v-for="option in PERMISSION_OPTIONS" :key="option" :value="option">{{ option }}</option>
              </select>
              <select v-model="newEffect" aria-label="覆盖方式" :disabled="!canManage">
                <option value="allow">allow</option>
                <option value="deny">deny</option>
              </select>
              <UButton size="small" :disabled="!canManage || !newPermission || loading" @click="addOverride">添加</UButton>
            </div>
          </section>
        </div>

        <div v-if="confirmingDelete" class="confirm-mask">
          <div class="confirm" role="alertdialog" aria-label="确认删除">
            <h3>删除账户</h3>
            <p>确定要删除 <strong>{{ editing.display_name }}</strong> 吗？该用户的通行密钥、权限与笔记将被一并删除，且不可恢复。</p>
            <div class="confirm__actions">
              <UButton size="small" outline @click="confirmingDelete = false">取消</UButton>
              <UButton type="danger" size="small" :disabled="loading" @click="deleteAccount">确认删除</UButton>
            </div>
          </div>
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

.sidebar__nav { flex: 1; display: flex; flex-direction: column; gap: 18px;}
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
  background: #10b981;
  color: #fff;
  font-size: 13px;
  font-weight: 700;
}
.sidebar__profile strong { display: block; color: var(--text); font-size: 13px; }
.sidebar__profile small { display: block; color: var(--text-muted); font-size: 11px; }

.console-main { flex: 1; min-width: 0; padding: 24px 28px 40px; }
.console__head { display: flex; align-items: center; justify-content: space-between; gap: 16px; margin-bottom: 18px; }
.console__head h1 { font-size: 26px; }
.console__head p { margin-top: 4px; }
.console__actions { display: flex; align-items: center; gap: 12px; white-space: nowrap; }

.alert, .notice {
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 13px;
  margin-bottom: 12px;
}

.stats-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 14px; }
.stat__icon {
  display: inline-flex; align-items: center; justify-content: center;
  width: 34px; height: 34px; border-radius: 10px;
  background: var(--accent-10); color: var(--accent);
}
.stat__icon svg { width: 18px; height: 18px; }
.stat__icon--success { color: #10b981; background: rgba(16, 185, 129, .12); }
.stat__icon--info { color: #0ea5e9; background: rgba(14, 165, 233, .12); }
.stat__icon--warning { color: #f59e0b; background: rgba(245, 158, 11, .12); }
.stat__label { color: var(--text); font-size: 13px; font-weight: 600; }
.stat__value { margin-top: 6px; color: var(--text); font-size: 28px; font-weight: 700; line-height: 1.2; }

.overview-grid { display: grid; grid-template-columns: minmax(0, 1.4fr) minmax(240px, 1fr); gap: 14px; margin-top: 16px; }
.recent-head, .recent li {
  display: grid;
  grid-template-columns: minmax(0, 1.6fr) minmax(140px, 1fr) 70px;
  align-items: center;
  gap: 12px;
  padding: 8px 0;
  border-bottom: 1px solid var(--border);
}
.recent-head {
  color: var(--text-muted);
  font-size: 11px;
  font-weight: 600;
  padding-top: 0;
}
.recent { display: flex; flex-direction: column; list-style: none; }
.recent li:last-child { border-bottom: 0; }
.recent-user { min-width: 0; }
.recent strong { display: block; color: var(--text); font-size: 13px; }
.recent small { display: block; color: var(--text-muted); font-size: 11px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.recent-date { color: var(--text-muted); font-size: 12px; white-space: nowrap; }
.quick { display: flex; flex-direction: column; gap: 8px; }

.user-card, .permission-card { width: 100%; }
.toolbar { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }
.table-scroll { overflow-x: auto; }
table { width: 100%; min-width: 560px; border-collapse: collapse; font-size: 13px; }
th, td { padding: 8px 10px; border-bottom: 1px solid var(--border); text-align: left; color: var(--text); }
th { color: var(--text-muted); font-size: 12px; font-weight: 600; }
.cell-name { white-space: nowrap; }
.cell-email { max-width: 260px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cell-date { white-space: nowrap; }

.badge {
  display: inline-block; width: fit-content; justify-self: start;
  padding: 2px 8px; border-radius: 999px;
  background: var(--accent-10); color: var(--accent); font-size: 12px;
  white-space: nowrap;
}
.badge--moderator { color: #0ea5e9; background: rgba(14, 165, 233, .12); }
.badge--admin { color: #10b981; background: rgba(16, 185, 129, .12); }
.badge--deny { color: #ef4444; background: rgba(239, 68, 68, .12); }

.intro { font-size: 13px; }
.permission-list { display: flex; flex-direction: column; gap: 8px; list-style: none; }
.permission-list li { display: flex; gap: 12px; align-items: center; padding: 9px 12px; border: 1px solid var(--border); border-radius: 10px; }
.permission-list code { min-width: 170px; color: var(--accent); font-size: 12px; }
.permission-list span { color: var(--text-muted); font-size: 13px; }
.denied :deep(.u-card) { width: min(480px, 100%); margin: 0 auto; }

/* 右侧抽屉 */
.drawer-mask { position: fixed; inset: 0; z-index: 40; background: rgba(0, 0, 0, .55); backdrop-filter: blur(2px); }
.drawer {
  position: fixed; top: 0; right: 0; bottom: 0; z-index: 41;
  width: min(460px, 100vw);
  display: flex; flex-direction: column;
  background: var(--surface-strong);
  border-left: 1px solid var(--border);
  box-shadow: -12px 0 40px rgba(0, 0, 0, .3);
}
.drawer__head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; padding: 20px; border-bottom: 1px solid var(--border); }
.drawer__head h2 { font-size: 20px; }
.drawer__head p { margin-top: 2px; font-size: 12px; overflow-wrap: anywhere; }
.drawer__close { border: 0; background: transparent; color: var(--text-muted); font-size: 28px; line-height: 1; cursor: pointer; }
.drawer__close:hover { color: var(--text); }
.drawer__body { flex: 1; overflow-y: auto; padding: 20px; display: flex; flex-direction: column; gap: 16px; }
.drawer__section { padding-bottom: 16px; border-bottom: 1px solid var(--border); }
.drawer__section h3 { font-size: 15px; margin-bottom: 12px; }

.profile-actions { display: flex; flex-wrap: wrap; gap: 8px; }
.confirm-mask { position: absolute; inset: 0; z-index: 2; display: flex; align-items: center; justify-content: center; background: rgba(0, 0, 0, .6); }
.confirm { width: min(360px, calc(100% - 32px)); padding: 20px; border: 1px solid var(--border); border-radius: 14px; background: var(--surface-strong); box-shadow: 0 12px 40px rgba(0, 0, 0, .35); }
.confirm h3 { font-size: 16px; margin-bottom: 8px; }
.confirm p { font-size: 13px; line-height: 1.6; }
.confirm strong { color: var(--text); }
.confirm__actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 18px; }

.field { display: flex; flex-direction: column; gap: 6px; margin-bottom: 12px; }
.field label { font-size: 13px; color: var(--text); font-weight: 600; }
.field input, .field select, .add-permission select {
  width: 100%; padding: 9px 12px;
  border: 1px solid var(--border); border-radius: 10px;
  background: var(--surface); color: var(--text); font: inherit; font-size: 13px;
}
.overrides { display: flex; flex-direction: column; gap: 8px; list-style: none; margin-bottom: 14px; }
.overrides li { display: flex; align-items: center; gap: 10px; padding: 8px 10px; border: 1px solid var(--border); border-radius: 10px; }
.overrides code { flex: 1; color: var(--text); font-size: 12px; }
.add-permission { display: flex; gap: 8px; flex-wrap: wrap; }
.add-permission select { width: auto; flex: 1; min-width: 130px; }
.info { display: flex; flex-direction: column; gap: 8px; }
.info div { padding: 8px 10px; border-radius: 10px; background: var(--accent-10); }
.info dt { font-size: 12px; color: var(--text-muted); }
.info dd { font-size: 13px; color: var(--text); overflow-wrap: anywhere; }

@media (max-width: 900px) {
  .overview-grid { grid-template-columns: 1fr; }
}
@media (max-width: 560px) {
  .recent-head, .recent li { grid-template-columns: minmax(0, 1fr) 70px; }
  .recent-head span:nth-child(2), .recent-date { display: none; }
}
@media (max-width: 760px) {
  .sidebar { flex-basis: 64px; width: 64px; }
  .sidebar__group-title, .sidebar__label, .sidebar__footer { display: none; }
  .sidebar__item { justify-content: center; }
  .console__actions .u-link { display: none; }
}
</style>
