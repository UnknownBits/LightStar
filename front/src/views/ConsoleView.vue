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

const editing = computed(() => users.value.find((u) => u.id === editingId.value) ?? null)
const canManage = computed(() => auth.can('user:set_role'))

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
                <td>
                  <UButton size="small" outline @click="openEditor(row)">修改</UButton>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </Card>
    </template>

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
            <div><dt>密码登录</dt><dd>{{ editing.has_password ? '已启用' : '未设置' }}</dd></div>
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

      <!-- 二次确认 -->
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
  </div>
</template>

<style scoped>
.console { display: flex; flex-direction: column; gap: 20px; }
.console__head {
  display: flex; align-items: center; justify-content: space-between; gap: 16px;
}
.console__head h1 { font-size: 28px; }
.console__head p { margin-top: 4px; }

.user-card { width: 100%; }
.toolbar { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }
.table-scroll { overflow-x: auto; }
table { width: 100%; min-width: 560px; border-collapse: collapse; font-size: 13px; }
th, td { padding: 8px 10px; border-bottom: 1px solid var(--border); text-align: left; color: var(--text); }
th { color: var(--text-muted); font-size: 12px; font-weight: 600; }
.cell-name { white-space: nowrap; }
.cell-email { max-width: 260px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cell-date { white-space: nowrap; }

.badge {
  display: inline-block; padding: 2px 8px; border-radius: 999px;
background: var(--accent-10); color: var(--accent); font-size: 12px;
}
.badge--moderator { color: #0ea5e9; background: rgba(14, 165, 233, .12); }
.badge--admin { color: #10b981; background: rgba(16, 185, 129, .12); }
.badge--deny { color: #ef4444; background: rgba(239, 68, 68, .12); }

.alert, .notice {
  padding: 10px 14px; border-radius: 10px;
 background: var(--accent-10); color: var(--accent); font-size: 13px;
}
.denied :deep(.u-card) { width: min(480px, 100%); margin: 0 auto; }

/* 右侧抽屉 */
.drawer-mask {
  position: fixed; inset: 0; z-index: 40;
  background: rgba(0, 0, 0, .55); backdrop-filter: blur(2px);
}
.drawer {
  position: fixed; top: 0; right: 0; bottom: 0; z-index: 41;
  width: min(460px, 100vw);
  display: flex; flex-direction: column;
background: var(--surface-strong);
  border-left: 1px solid var(--border);
  box-shadow: -12px 0 40px rgba(0, 0, 0, .3);
}
.drawer__head {
  display: flex; align-items: flex-start; justify-content: space-between;
  gap: 16px; padding: 20px;
border-bottom: 1px solid var(--border);
}
.drawer__head h2 { font-size: 20px; }
.drawer__head p { margin-top: 2px; font-size: 12px; overflow-wrap: anywhere; }
.drawer__close {
  border: 0; background: transparent; color: var(--text-muted);
  font-size: 28px; line-height: 1; cursor: pointer;
}
.drawer__close:hover { color: var(--text); }
.drawer__body { flex: 1; overflow-y: auto; padding: 20px; display: flex; flex-direction: column; gap: 16px; }
.drawer__section { padding-bottom: 16px; border-bottom: 1px solid var(--border); }
.drawer__section h3 { font-size: 15px; margin-bottom: 12px; }

.profile-actions { display: flex; flex-wrap: wrap; gap: 8px; }

.confirm-mask {
  position: absolute; inset: 0; z-index: 2;
  display: flex; align-items: center; justify-content: center;
background: rgba(0, 0, 0, .6);
}
.confirm {
  width: min(360px, calc(100% - 32px));
  padding: 20px;
border: 1px solid var(--border);
  border-radius: 14px;
background: var(--surface-strong);
  box-shadow: 0 12px 40px rgba(0, 0, 0, .35);
}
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
.intro { font-size: 13px; }

.overrides { display: flex; flex-direction: column; gap: 8px; list-style: none; margin-bottom: 14px; }
.overrides li {
  display: flex; align-items: center; gap: 10px;
  padding: 8px 10px; border: 1px solid var(--border); border-radius: 10px;
}
.overrides code { flex: 1; color: var(--text); font-size: 12px; }
.add-permission { display: flex; gap: 8px; flex-wrap: wrap; }
.add-permission select { width: auto; flex: 1; min-width: 130px; }

.info { display: flex; flex-direction: column; gap: 8px; }
.info div { padding: 8px 10px; border-radius: 10px; background: var(--accent-10); }
.info dt { font-size: 12px; color: var(--text-muted); }
.info dd { font-size: 13px; color: var(--text); overflow-wrap: anywhere; }
</style>
