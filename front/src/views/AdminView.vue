<script setup lang="ts">
import { onMounted, ref } from 'vue'
import Card from '@/components/Card.vue'
import UButton from '@/components/u-button.vue'
import ULink from '@/components/u-link.vue'
import { ApiError, api, type PublicUser } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const users = ref<Array<PublicUser & { last_login_at?: string | null }>>([])
const error = ref('')
const notice = ref('')
const loading = ref(false)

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

async function changeRole(row: PublicUser, role: 'user' | 'moderator' | 'admin') {
  notice.value = ''
  error.value = ''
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

onMounted(() => {
  if (auth.can('admin:panel')) void load()
})
</script>

<template>
  <div class="admin">
    <Card title="用户管理" icon="🛡️">
      <p v-if="!auth.can('admin:panel')" class="denied">
        你没有访问管理面板的权限。<ULink to="/console">返回控制台</ULink>
      </p>

      <template v-else>
        <div v-if="error" class="alert" role="alert">{{ error }}</div>
        <div v-if="notice" class="notice" role="status">{{ notice }}</div>

        <div class="toolbar">
          <p>共 {{ users.length }} 位用户</p>
          <UButton size="small" outline :disabled="loading" @click="load">刷新</UButton>
        </div>

        <div class="table-wrap">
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
                <td>{{ row.display_name }}</td>
                <td>{{ row.email }}</td>
                <td><span class="badge" :class="`badge--${row.role}`">{{ row.role }}</span></td>
                <td>{{ formatDate(row.last_login_at) }}</td>
                <td>
                  <div class="actions">
                    <UButton
                      v-for="option in ['user', 'moderator', 'admin'] as const"
                      :key="option"
                      size="small"
                      :outline="row.role !== option"
                      :disabled="loading || !auth.can('user:set_role') || row.role === option"
                      @click="changeRole(row, option)"
                    >
                      {{ option }}
                    </UButton>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </template>
    </Card>
  </div>
</template>

<style scoped>
.admin :deep(.u-card) {
  width: min(1000px, 100%);
  margin: 0 auto;
}

.denied {
  font-size: 14px;
}

.alert,
.notice {
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 13px;
}

.toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  margin-bottom: 12px;
}

.table-wrap {
  overflow-x: auto;
}

table {
  width: 100%;
  border-collapse: collapse;
  font-size: 13px;
}

th,
td {
  padding: 10px 12px;
  border-bottom: 1px solid var(--border);
  text-align: left;
  color: var(--text);
}

th {
  color: var(--text-muted);
  font-size: 12px;
  font-weight: 600;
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

.actions {
  display: flex;
  gap: 6px;
}
</style>
