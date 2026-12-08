<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import Card from '@/components/Card.vue'
import UButton from '@/components/u-button.vue'
import ULink from '@/components/u-link.vue'
import { ApiError, api, type PublicUser } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
type Role = 'user' | 'moderator' | 'admin'

const users = ref<Array<PublicUser & { last_login_at?: string | null }>>([])
const selectedId = ref('')
const overrides = ref<Array<{ permission: string; effect: 'allow' | 'deny' }>>([])
const newPermission = ref('')
const newEffect = ref<'allow' | 'deny'>('allow')
const error = ref('')
const notice = ref('')
const loading = ref(false)

const PERMISSION_OPTIONS = [
  'note:read',
  'note:write:any',
  'passkey:manage:any',
  'user:ban',
  'user:set_role',
  'console:access',
  'admin:panel',
]

const selected = computed(() => users.value.find((u) => u.id === selectedId.value) ?? null)
const canManageRoles = computed(() => auth.can('user:set_role'))

function formatDate(value?: string | null) {
  return value ? new Date(value).toLocaleString() : '—'
}

async function load() {
  error.value = ''
  loading.value = true
  try {
    users.value = (await api.adminUsers()).users
    if (!users.value.some((u) => u.id === selectedId.value)) {
      selectedId.value = users.value[0]?.id ?? ''
    }
    await loadOverrides()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '加载失败'
  } finally {
    loading.value = false
  }
}

async function loadOverrides() {
  if (!selectedId.value) {
    overrides.value = []
    return
  }
  try {
    overrides.value = (await api.userPermissions(selectedId.value)).permissions
  } catch {
    overrides.value = []
  }
}

async function selectUser(id: string) {
  selectedId.value = id
  notice.value = ''
  await loadOverrides()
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

async function addOverride() {
  if (!selectedId.value || !newPermission.value.trim()) return
  error.value = ''
  try {
    await api.setUserPermission(selectedId.value, {
      permission: newPermission.value.trim(),
      effect: newEffect.value,
    })
    notice.value = '权限覆盖已保存'
    newPermission.value = ''
    await loadOverrides()
    if (selectedId.value === auth.user?.id) await auth.loadMe()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '保存失败'
  }
}

async function removeOverride(permission: string) {
  if (!selectedId.value) return
  error.value = ''
  try {
    await api.deleteUserPermission(selectedId.value, permission)
    notice.value = '权限覆盖已移除'
    await loadOverrides()
    if (selectedId.value === auth.user?.id) await auth.loadMe()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '删除失败'
  }
}

onMounted(() => {
  if (auth.can('admin:panel')) void load()
})
</script>

<template>
  <div class="console">
    <div class="console__head">
      <div>
        <h1>管理控制台</h1>
        <p>管理账户、角色与权限。仅管理员可访问。</p>
      </div>
      <div class="console__links">
        <ULink to="/account">我的账户 →</ULink>
      </div>
    </div>

    <div v-if="!auth.can('admin:panel')" class="denied">
      <Card title="无访问权限" icon="🔒">
        <p>你的账户没有管理员权限。</p>
        <template #footer><p><ULink to="/account">返回我的账户</ULink></p></template>
      </Card>
    </div>

    <template v-else>
      <div v-if="error" class="alert" role="alert">{{ error }}</div>
      <div v-if="notice" class="notice" role="status">{{ notice }}</div>

      <div class="console__grid">
        <div class="table-wrap">
          <Card title="账户列表" icon="👥">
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
                  <tr
                    v-for="row in users"
                    :key="row.id"
                    :class="{ selected: row.id === selectedId }"
                    @click="selectUser(row.id)"
                  >
                    <td class="cell-name">{{ row.display_name }}</td>
                    <td class="cell-email" :title="row.email">{{ row.email }}</td>
                    <td><span class="badge" :class="`badge--${row.role}`">{{ row.role }}</span></td>
                    <td class="cell-date">{{ formatDate(row.last_login_at) }}</td>
                    <td @click.stop>
                      <select
                        class="role-select"
                        :value="row.role"
                        :disabled="loading || !canManageRoles"
                        aria-label="设置角色"
                        @change="onRoleChange(row, $event)"
                      >
                        <option value="user">user</option>
                        <option value="moderator">moderator</option>
                        <option value="admin">admin</option>
                      </select>
                    </td>
                  </tr>
                </tbody>
              </table>
            </div>
          </Card>
        </div>

        <Card :title="selected ? `权限覆盖 · ${selected.display_name}` : '权限覆盖'" icon="🔐">
          <p class="intro">在角色基础权限之上追加或回收单个权限；deny 优先于 allow。</p>
          <p v-if="!selected" class="intro">请先在左侧选择一个用户。</p>

          <template v-if="selected">
            <ul v-if="overrides.length" class="overrides">
              <li v-for="item in overrides" :key="item.permission">
                <span class="badge" :class="`badge--${item.effect}`">{{ item.effect }}</span>
                <code>{{ item.permission }}</code>
                <UButton size="small" type="danger" outline @click="removeOverride(item.permission)">
                  移除
                </UButton>
              </li>
            </ul>
            <p v-else class="intro">该用户没有个人权限覆盖。</p>

            <div class="add-permission">
              <select v-model="newPermission" aria-label="选择权限">
                <option value="" disabled>选择权限…</option>
                <option v-for="option in PERMISSION_OPTIONS" :key="option" :value="option">{{ option }}</option>
              </select>
              <select v-model="newEffect" aria-label="覆盖方式">
                <option value="allow">allow</option>
                <option value="deny">deny</option>
              </select>
              <UButton size="small" :disabled="!newPermission || loading" @click="addOverride">添加</UButton>
            </div>
          </template>
        </Card>
      </div>
    </template>
  </div>
</template>

<style scoped>
.console {
  display: flex;
  flex-direction: column;
  gap: 20px;
}

.console__head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.console__head h1 { font-size: 28px; }
.console__head p { margin-top: 4px; }

.console__grid {
  display: grid;
  grid-template-columns: minmax(0, 1.6fr) minmax(280px, 1fr);
  gap: 16px;
  align-items: start;
}

.table-wrap { min-width: 0; }
.table-wrap :deep(.u-card) { width: 100%; }

.toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 12px;
}

.table-scroll { overflow-x: auto; }

table {
  width: 100%;
  min-width: 620px;
  border-collapse: collapse;
  font-size: 13px;
}
th, td {
  padding: 8px 10px;
  border-bottom: 1px solid var(--border);
  text-align: left;
  color: var(--text);
}
th { color: var(--text-muted); font-size: 12px; font-weight: 600; }
tbody tr { cursor: pointer; transition: background-color 0.15s ease; }
tbody tr:hover { background: var(--accent-10); }
tbody tr.selected { background: var(--accent-20); }

.cell-name { white-space: nowrap; }
.cell-email {
  max-width: 200px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.cell-date { white-space: nowrap; }

.role-select {
  padding: 5px 8px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  font-size: 12px;
}

.badge {
  display: inline-block;
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 12px;
}
.badge--moderator { color: #0ea5e9; background: rgba(14, 165, 233, .12); }
.badge--admin { color: #10b981; background: rgba(16, 185, 129, .12); }
.badge--deny { color: #ef4444; background: rgba(239, 68, 68, .12); }

.intro { font-size: 13px; }

.overrides {
  display: flex;
  flex-direction: column;
  gap: 8px;
  list-style: none;
  margin-bottom: 14px;
}
.overrides li {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: 10px;
}
.overrides code { flex: 1; color: var(--text); font-size: 12px; }

.add-permission {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}
.add-permission select {
  padding: 6px 8px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  font-size: 13px;
}

.alert,
.notice {
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 13px;
}
.denied :deep(.u-card) { width: min(480px, 100%); margin: 0 auto; }

@media (max-width: 1100px) {
  .console__grid { grid-template-columns: 1fr; }
}
</style>
