<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import Card from '@/components/ui/Card.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UBadge from '@/components/ui/UBadge.vue'
import UButton from '@/components/ui/UButton.vue'
import UEmptyState from '@/components/ui/UEmptyState.vue'
import UInput from '@/components/ui/UInput.vue'
import ULoading from '@/components/ui/ULoading.vue'
import USelect from '@/components/ui/USelect.vue'
import UTable from '@/components/ui/UTable.vue'
import { ApiError, api, type AuditLogEntry } from '@/api'
import { AUDIT_EVENT_OPTIONS, auditEventLabel, auditEventTone } from '@/utils/audit'

const PAGE_SIZE = 30

const auditColumns = [
  { key: 'created_at', label: '时间' },
  { key: 'event', label: '事件' },
  { key: 'actor_id', label: '操作者' },
  { key: 'target_id', label: '目标' },
  { key: 'detail', label: '详情' },
]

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
        <USelect v-model="filters.event" size="small" aria-label="事件筛选">
          <option v-for="option in AUDIT_EVENT_OPTIONS" :key="option.value" :value="option.value">
            {{ option.label }}
          </option>
        </USelect>
        <UInput
          v-model="filters.userId"
          size="small"
          class="filter-user"
          type="text"
          placeholder="用户 / 目标 UUID（可选）"
          aria-label="用户或目标 ID"
          autocomplete="off"
        />
        <UButton size="small" native-type="submit" :disabled="loading">查询</UButton>
        <UButton size="small" outline :disabled="loading" @click="resetFilters">重置</UButton>
      </form>
      <UButton size="small" outline :disabled="loading" @click="load(true)">刷新</UButton>
    </div>

    <UAlert v-if="error" variant="error" class="panel-alert">{{ error }}</UAlert>

    <ULoading v-if="loading" text="正在加载审计日志…" />
    <template v-else>
      <UTable
        v-if="logs.length"
        class="audit-table"
        :columns="auditColumns"
        :rows="logs"
        row-key="id"
        min-width="1080px"
      >
        <template #cell-created_at="{ row }">
          <span class="cell-time">
            {{ formatTime(row.created_at) }}
            <small>#{{ row.id }}</small>
          </span>
        </template>
        <template #cell-event="{ row }">
          <div class="cell-event">
            <UBadge :tone="auditEventTone(row.event)">{{ auditEventLabel(row.event) }}</UBadge>
            <code v-if="auditEventLabel(row.event) !== row.event">{{ row.event }}</code>
          </div>
        </template>
        <template #cell-actor_id="{ row }">
          <div class="cell-id" :title="row.actor_id ?? undefined">
            <code v-if="row.actor_id">{{ row.actor_id }}</code>
            <span v-else class="cell-muted">系统 / 数据库</span>
          </div>
        </template>
        <template #cell-target_id="{ row }">
          <div class="cell-id" :title="row.target_id ?? undefined">
            <code v-if="row.target_id">{{ row.target_id }}</code>
            <span v-else class="cell-muted">—</span>
          </div>
        </template>
        <template #cell-detail="{ row }">
          <code class="cell-detail">{{ formatDetail(row.detail) }}</code>
        </template>
      </UTable>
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

.filter-user {
  width: 260px;
  max-width: 100%;
}

.cell-time {
  display: inline-block;
  color: var(--text-muted);
  font-size: 12px;
  white-space: nowrap;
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

.cell-id .cell-muted {
  white-space: nowrap;
}

.cell-detail {
  display: block;
  min-width: 260px;
  max-width: 440px;
  color: var(--text-muted);
  font-size: 11px;
  line-height: 1.5;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
