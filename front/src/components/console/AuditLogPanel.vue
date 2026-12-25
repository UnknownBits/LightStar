<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import Card from '@/components/ui/Card.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UBadge from '@/components/ui/UBadge.vue'
import UButton from '@/components/ui/UButton.vue'
import UEmptyState from '@/components/ui/UEmptyState.vue'
import ULoading from '@/components/ui/ULoading.vue'
import { ApiError, api, type AuditLogEntry } from '@/api'
import type { BadgeTone } from '@/utils/ui'

const PAGE_SIZE = 30

const EVENT_OPTIONS: Array<{ value: string; label: string }> = [
  { value: '', label: '全部事件' },
  { value: 'passkey_registered', label: '通行密钥注册' },
  { value: 'passkey_deleted', label: '通行密钥删除' },
  { value: 'passkey_counter_regression', label: '通行密钥计数器回退' },
  { value: 'account_status_changed', label: '账户状态变更' },
  { value: 'email_verified', label: '邮箱已验证' },
  { value: 'email_changed', label: '邮箱已变更' },
  { value: 'authorization_updated', label: '角色与权限变更' },
  { value: 'authorization_overrides_cleared', label: '清除个人权限覆盖' },
  { value: 'post_moderated', label: '帖子版务操作' },
  { value: 'post_deleted', label: '帖子删除' },
  { value: 'post_comment_moderated', label: '评论版务操作' },
  { value: 'post_category_managed', label: '帖子板块变更' },
]

const EVENT_LABELS: Record<string, string> = Object.fromEntries(
  EVENT_OPTIONS.filter((option) => option.value).map((option) => [option.value, option.label]),
)

const logs = ref<AuditLogEntry[]>([])
const nextCursor = ref<string | null>(null)
const loading = ref(true)
const loadingMore = ref(false)
const error = ref('')

const filters = reactive({
  event: '',
  userId: '',
})
const applied = reactive({
  event: '',
  userId: '',
})

let requestGeneration = 0

const hasAppliedFilters = computed(() => Boolean(applied.event || applied.userId))

function eventLabel(event: string): string {
  return EVENT_LABELS[event] ?? event
}

function eventTone(event: string): BadgeTone {
  if (event === 'passkey_counter_regression') return 'danger'
  if (
    event === 'passkey_registered' ||
    event === 'email_verified'
  ) {
    return 'success'
  }
  if (
    event === 'passkey_deleted' ||
    event === 'account_status_changed' ||
    event === 'email_changed' ||
    event === 'authorization_updated' ||
    event === 'authorization_overrides_cleared' ||
    event === 'post_deleted'
  ) {
    return 'warning'
  }
  return 'neutral'
}

function formatTime(value: string): string {
  return value ? new Date(value).toLocaleString() : '—'
}

function formatDetail(detail: Record<string, unknown>): string {
  if (!detail || !Object.keys(detail).length) return '—'
  return JSON.stringify(detail)
}

async function load(reset: boolean) {
  if (!reset && !nextCursor.value) return

  const generation = reset ? ++requestGeneration : requestGeneration
  if (reset) {
    loading.value = true
    error.value = ''
  } else {
    loadingMore.value = true
  }

  try {
    const data = await api.auditLogs({
      event: applied.event || undefined,
      user_id: applied.userId || undefined,
      limit: PAGE_SIZE,
      cursor: reset ? undefined : (nextCursor.value ?? undefined),
    })
    if (generation !== requestGeneration) return
    logs.value = reset ? data.logs : [...logs.value, ...data.logs]
    nextCursor.value = data.next_cursor
  } catch (err) {
    if (generation !== requestGeneration) return
    if (reset) {
      logs.value = []
      nextCursor.value = null
    }
    error.value = err instanceof ApiError ? err.message : '加载审计日志失败'
  } finally {
    if (generation === requestGeneration) {
      loading.value = false
      loadingMore.value = false
    }
  }
}

function applyFilters() {
  applied.event = filters.event
  applied.userId = filters.userId.trim()
  void load(true)
}

function resetFilters() {
  filters.event = ''
  filters.userId = ''
  applied.event = ''
  applied.userId = ''
  void load(true)
}

onMounted(() => {
  void load(true)
})
</script>

<template>
  <Card title="审计日志" icon="🛡️">
    <p class="intro">
      只读查看安全审计事件。可按事件与用户（操作者或目标 ID）筛选，记录按时间倒序分页加载。
    </p>

    <div class="table-toolbar audit-toolbar">
      <form class="filters" @submit.prevent="applyFilters">
        <select v-model="filters.event" aria-label="事件筛选">
          <option v-for="option in EVENT_OPTIONS" :key="option.value" :value="option.value">
            {{ option.label }}
          </option>
        </select>
        <input
          v-model="filters.userId"
          type="text"
          placeholder="用户 / 目标 UUID（可选）"
          aria-label="用户或目标 ID"
          autocomplete="off"
        >
        <UButton size="small" native-type="submit" :disabled="loading">查询</UButton>
        <UButton size="small" outline :disabled="loading" @click="resetFilters">重置</UButton>
      </form>
      <UButton size="small" outline :disabled="loading" @click="load(true)">刷新</UButton>
    </div>

    <UAlert v-if="error" variant="error" class="panel-alert">{{ error }}</UAlert>

    <ULoading v-if="loading" text="正在加载审计日志…" />
    <template v-else>
      <div v-if="logs.length" class="table-scroll">
        <table class="data-table audit-table">
          <thead>
            <tr>
              <th scope="col">时间</th>
              <th scope="col">事件</th>
              <th scope="col">操作者</th>
              <th scope="col">目标</th>
              <th scope="col">详情</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="log in logs" :key="log.id">
              <td class="cell-time">
                <span>{{ formatTime(log.created_at) }}</span>
                <small>#{{ log.id }}</small>
              </td>
              <td class="cell-event">
                <UBadge :tone="eventTone(log.event)">{{ eventLabel(log.event) }}</UBadge>
                <code v-if="eventLabel(log.event) !== log.event">{{ log.event }}</code>
              </td>
              <td class="cell-id" :title="log.actor_id ?? undefined">
                <code v-if="log.actor_id">{{ log.actor_id }}</code>
                <span v-else class="cell-muted-text">系统 / 数据库</span>
              </td>
              <td class="cell-id" :title="log.target_id ?? undefined">
                <code v-if="log.target_id">{{ log.target_id }}</code>
                <span v-else class="cell-muted-text">—</span>
              </td>
              <td class="cell-detail">
                <code>{{ formatDetail(log.detail) }}</code>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <UEmptyState
        v-else
        plain
        :description="hasAppliedFilters ? '没有符合筛选条件的审计日志。' : '暂无审计日志。'"
      />

      <div v-if="logs.length" class="table-footer">
        <span>已加载 {{ logs.length }} 条{{ nextCursor ? '，还有更早的记录' : '' }}</span>
        <div v-if="nextCursor" class="table-footer__actions">
          <UButton size="small" outline :disabled="loadingMore" @click="load(false)">
            {{ loadingMore ? '加载中…' : '加载更多' }}
          </UButton>
        </div>
      </div>
    </template>
  </Card>
</template>

<style scoped>
.intro {
  font-size: 13px;
}

.filters {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.filters select,
.filters input {
  height: 34px;
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  font-size: 13px;
  outline: 0;
  transition: border-color 0.2s ease, box-shadow 0.2s ease;
}

.filters input {
  width: 260px;
  max-width: 100%;
}

.filters select:focus,
.filters input:focus {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-10);
}

.panel-alert {
  margin: 10px 0;
}

.audit-table {
  min-width: 1080px;
}

.cell-time {
  white-space: nowrap;
  color: var(--text-muted);
  font-size: 12px;
}

.cell-time small {
  display: block;
  margin-top: 2px;
  color: var(--text-muted);
  font-size: 11px;
}

.cell-event {
  min-width: 170px;
}

.cell-event code {
  display: block;
  margin-top: 4px;
  color: var(--text-muted);
  font-size: 11px;
}

.cell-id {
  max-width: 240px;
  font-size: 11px;
}

.cell-id code {
  display: inline-block;
  max-width: 100%;
  color: var(--text);
  overflow-wrap: anywhere;
}

.cell-muted-text {
  color: var(--text-muted);
  font-size: 12px;
}

.cell-detail {
  min-width: 260px;
  max-width: 440px;
}

.cell-detail code {
  display: block;
  color: var(--text-muted);
  font-size: 11px;
  line-height: 1.5;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
