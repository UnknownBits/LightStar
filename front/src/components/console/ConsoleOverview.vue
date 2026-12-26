<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { EChartsCoreOption } from 'echarts/core'
import StatCard from '@/components/console/StatCard.vue'
import UChart from '@/components/ui/UChart.vue'
import UBadge from '@/components/ui/UBadge.vue'
import UEmptyState from '@/components/ui/UEmptyState.vue'
import ULink from '@/components/ui/ULink.vue'
import ULoading from '@/components/ui/ULoading.vue'
import USegmented from '@/components/ui/USegmented.vue'
import {
  ApiError,
  api,
  type AccountStatus,
  type AuditLogEntry,
  type Role,
} from '@/api'
import { useAuthStore } from '@/stores/auth'
import { accountStatusLabel, accountStatusTone } from '@/utils/account-status'
import { auditEventLabel } from '@/utils/audit'

type ViewTarget = 'users' | 'post-moderation' | 'post-categories' | 'audit-logs'
type ChartTab = 'registrations' | 'total' | 'active'

interface OverviewUser {
  id: string
  display_name: string
  email?: string | null
  status: AccountStatus
  role: Role
  created_at?: string | null
  last_login_at?: string | null
  passkey_count: number
}

const props = defineProps<{
  users: OverviewUser[]
  loading: boolean
  /** 覆盖当前登录态权限，仅用于组件示例/测试；省略时读取 auth store。 */
  permissions?: string[]
}>()

const emit = defineEmits<{
  navigate: [view: ViewTarget]
  refresh: []
}>()

const auth = useAuthStore()

/** 权限判定：传入 permissions 时按覆盖值计算，否则沿用当前会话权限。 */
function can(permission: string): boolean {
  if (props.permissions) return props.permissions.includes(permission)
  return auth.can(permission)
}

const DAY_MS = 24 * 60 * 60 * 1000
const WEEK_MS = 7 * DAY_MS

const ROLE_LABELS: Record<Role, string> = {
  user: '普通用户',
  moderator: '版主',
  admin: '管理员',
  super: '超级管理员',
}

const chartTabs: Array<{ value: ChartTab; label: string }> = [
  { value: 'registrations', label: '新增注册' },
  { value: 'total', label: '累计用户' },
  { value: 'active', label: '启用账户' },
]
const chartTab = ref<ChartTab>('registrations')

function dateMs(value?: string | null): number | null {
  if (!value) return null
  const ms = new Date(value).getTime()
  return Number.isNaN(ms) ? null : ms
}

function monthLabel(date: Date): string {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}`
}

function countCreatedSince(from: number): number {
  return props.users.filter((user) => {
    const created = dateMs(user.created_at)
    return created !== null && created >= from
  }).length
}

function countCreatedBetween(from: number, to: number): number {
  return props.users.filter((user) => {
    const created = dateMs(user.created_at)
    return created !== null && created >= from && created < to
  }).length
}

function weeklySeries(
  predicate: (user: OverviewUser) => boolean,
  cumulative = false,
): number[] {
  const now = Date.now()
  return Array.from({ length: 8 }, (_, index) => {
    const end = now - (7 - index) * WEEK_MS
    const start = end - WEEK_MS
    return props.users.filter((user) => {
      if (!predicate(user)) return false
      const created = dateMs(user.created_at)
      if (created === null) return false
      return cumulative ? created <= end : created > start && created <= end
    }).length
  })
}

const prefersDark = ref(
  typeof window !== 'undefined' &&
    typeof window.matchMedia === 'function' &&
    window.matchMedia('(prefers-color-scheme: dark)').matches,
)
let themeQuery: MediaQueryList | null = null

function onThemeChange(event: MediaQueryListEvent) {
  prefersDark.value = event.matches
}

const palette = computed(() => {
  if (prefersDark.value) {
    return {
      text: '#9ca3af',
      strong: '#f3f4f6',
      grid: 'rgba(148, 163, 184, 0.12)',
      tooltipBg: 'rgba(17, 24, 39, 0.96)',
      tooltipBorder: 'rgba(148, 163, 184, 0.18)',
      green: '#22c55e',
      greenRgb: '34, 197, 94',
      teal: '#2dd4bf',
      blue: '#3b82f6',
      amber: '#f59e0b',
      red: '#ef4444',
      neutral: 'rgba(148, 163, 184, 0.22)',
    }
  }
  return {
    text: '#64748b',
    strong: '#0f172a',
    grid: 'rgba(15, 23, 42, 0.08)',
    tooltipBg: 'rgba(255, 255, 255, 0.98)',
    tooltipBorder: 'rgba(15, 23, 42, 0.12)',
    green: '#16a34a',
    greenRgb: '22, 163, 74',
    teal: '#0d9488',
    blue: '#309ef2',
    amber: '#d97706',
    red: '#dc2626',
    neutral: 'rgba(100, 116, 139, 0.18)',
  }
})

const totalUsers = computed(() => props.users.length)
const activeUsers = computed(
  () => props.users.filter((user) => user.status === 'active').length,
)
const unverifiedUsers = computed(
  () => props.users.filter((user) => user.status === 'unverified').length,
)
const disabledUsers = computed(
  () => props.users.filter((user) => user.status === 'disabled').length,
)
const passkeyUsers = computed(
  () => props.users.filter((user) => user.passkey_count > 0).length,
)

const recent7 = computed(() => countCreatedSince(Date.now() - 7 * DAY_MS))
const previous7 = computed(() => {
  const now = Date.now()
  return countCreatedBetween(now - 14 * DAY_MS, now - 7 * DAY_MS)
})
const recentLoginUsers = computed(() => {
  const cutoff = Date.now() - 30 * DAY_MS
  return props.users.filter((user) => {
    const seen = dateMs(user.last_login_at)
    return seen !== null && seen >= cutoff
  }).length
})

const totalGrowth = computed(() => {
  const newLast30 = countCreatedSince(Date.now() - 30 * DAY_MS)
  const base = totalUsers.value - newLast30
  if (base <= 0) return newLast30 > 0 ? 100 : 0
  return (newLast30 / base) * 100
})
const weeklyChange = computed(() => {
  if (previous7.value === 0) return recent7.value > 0 ? 100 : 0
  return ((recent7.value - previous7.value) / previous7.value) * 100
})

function signedPercent(value: number): string {
  const rounded = Math.round(value * 10) / 10
  return rounded > 0 ? `+${rounded}%` : `${rounded}%`
}

function trendTone(value: number): 'positive' | 'negative' | 'neutral' {
  if (value > 0) return 'positive'
  if (value < 0) return 'negative'
  return 'neutral'
}

function rate(part: number, total: number): number {
  return total > 0 ? Math.round((part / total) * 100) : 0
}

function formatNumber(value: number): string {
  return value.toLocaleString('zh-CN')
}

const totalSeries = computed(() => weeklySeries(() => true, true))
const newUsersSeries = computed(() => weeklySeries(() => true))
const passkeySeries = computed(() =>
  weeklySeries((user) => user.passkey_count > 0),
)
const activeSeries = computed(() =>
  weeklySeries((user) => user.status === 'active'),
)

const monthly = computed(() => {
  const now = new Date()
  return Array.from({ length: 12 }, (_, index) => {
    const start = new Date(now.getFullYear(), now.getMonth() - (11 - index), 1)
    const end = new Date(start.getFullYear(), start.getMonth() + 1, 1)
    const startMs = start.getTime()
    const endMs = end.getTime()
    let registrations = 0
    let total = 0
    let active = 0
    for (const user of props.users) {
      const created = dateMs(user.created_at)
      if (created === null) continue
      if (created >= startMs && created < endMs) registrations += 1
      if (created < endMs) {
        total += 1
        if (user.status === 'active') active += 1
      }
    }
    return { label: monthLabel(start), registrations, total, active }
  })
})

const chartValues = computed(() =>
  monthly.value.map((item) => item[chartTab.value]),
)
const chartSeriesName = computed(
  () => chartTabs.find((tab) => tab.value === chartTab.value)?.label ?? '用户数',
)

const overviewOption = computed<EChartsCoreOption>(() => {
  const colors = palette.value
  const values = chartValues.value
  return {
    animationDuration: 600,
    grid: { left: 8, right: 18, top: 20, bottom: 4, containLabel: true },
    tooltip: {
      trigger: 'axis',
      backgroundColor: colors.tooltipBg,
      borderColor: colors.tooltipBorder,
      borderWidth: 1,
      padding: [8, 12],
      textStyle: { color: colors.strong, fontSize: 12 },
      axisPointer: {
        type: 'line',
        lineStyle: { color: colors.grid, width: 1 },
      },
    },
    xAxis: {
      type: 'category',
      boundaryGap: false,
      data: monthly.value.map((item) => item.label),
      axisLine: { lineStyle: { color: colors.grid } },
      axisTick: { show: false },
      axisLabel: { color: colors.text, fontSize: 11, margin: 14 },
    },
    yAxis: {
      type: 'value',
      min: 0,
      minInterval: 1,
      splitLine: {
        lineStyle: { color: colors.grid, type: 'dashed' },
      },
      axisLabel: { color: colors.text, fontSize: 11 },
      axisLine: { show: false },
      axisTick: { show: false },
    },
    series: [
      {
        name: chartSeriesName.value,
        type: 'line',
        smooth: 0.45,
        symbol: 'circle',
        symbolSize: 6,
        showSymbol: false,
        data: values,
        lineStyle: { width: 2.5, color: colors.green },
        itemStyle: {
          color: colors.green,
          borderColor: colors.tooltipBg,
          borderWidth: 2,
        },
        emphasis: { scale: 1.4, focus: 'series' },
        areaStyle: {
          color: {
            type: 'linear',
            x: 0,
            y: 0,
            x2: 0,
            y2: 1,
            colorStops: [
              { offset: 0, color: `rgba(${colors.greenRgb}, 0.28)` },
              { offset: 0.65, color: `rgba(${colors.greenRgb}, 0.08)` },
              { offset: 1, color: `rgba(${colors.greenRgb}, 0)` },
            ],
          },
        },
      },
    ],
  }
})

const statusBreakdown = computed(() => [
  { label: '启用', value: activeUsers.value, color: palette.value.green },
  { label: '未验证', value: unverifiedUsers.value, color: palette.value.amber },
  { label: '禁用', value: disabledUsers.value, color: palette.value.red },
])

const statusPercent = computed(() => {
  const total = totalUsers.value
  return statusBreakdown.value.map((item) => ({
    ...item,
    percent: total > 0 ? Math.round((item.value / total) * 100) : 0,
  }))
})

const donutOption = computed<EChartsCoreOption>(() => {
  const colors = palette.value
  const hasData = totalUsers.value > 0
  const data = hasData
    ? statusBreakdown.value.map((item) => ({
        value: item.value,
        name: item.label,
        itemStyle: { color: item.color },
      }))
    : [
        {
          value: 1,
          name: '暂无账户',
          itemStyle: { color: colors.neutral },
        },
      ]
  return {
    animationDuration: 600,
    tooltip: hasData
      ? {
          trigger: 'item',
          backgroundColor: colors.tooltipBg,
          borderColor: colors.tooltipBorder,
          borderWidth: 1,
          padding: [8, 12],
          textStyle: { color: colors.strong, fontSize: 12 },
          formatter: '{b}<br/>{c} 个账户（{d}%）',
        }
      : { show: false },
    series: [
      {
        type: 'pie',
        radius: ['66%', '88%'],
        center: ['50%', '50%'],
        startAngle: 90,
        avoidLabelOverlap: false,
        label: { show: false },
        labelLine: { show: false },
        emphasis: { scale: false },
        silent: !hasData,
        data,
      },
    ],
  }
})

const goals = computed(() => {
  const total = totalUsers.value
  const colors = palette.value
  return [
    {
      label: '邮箱验证率',
      percent: rate(activeUsers.value, total),
      current: `${formatNumber(activeUsers.value)} / ${formatNumber(total)} 个账户`,
      target: '启用并验证邮箱',
      color: colors.green,
    },
    {
      label: '通行密钥覆盖率',
      percent: rate(passkeyUsers.value, total),
      current: `${formatNumber(passkeyUsers.value)} 个账户`,
      target: '已绑定通行密钥',
      color: colors.teal,
    },
    {
      label: '近 30 天登录率',
      percent: rate(recentLoginUsers.value, total),
      current: `${formatNumber(recentLoginUsers.value)} 个账户`,
      target: '近 30 天有登录',
      color: colors.blue,
    },
  ]
})

const recentUserRows = computed(() =>
  [...props.users]
    .sort((a, b) => (dateMs(b.created_at) ?? 0) - (dateMs(a.created_at) ?? 0))
    .slice(0, 6),
)

function avatarInitial(name: string): string {
  return (name || '?').slice(0, 1).toUpperCase()
}

function userSubtitle(user: OverviewUser): string {
  if (user.email) return user.email
  return `ID ${user.id.slice(0, 8)}`
}

const canAudit = computed(() => can('audit:read'))
const recentLogs = ref<AuditLogEntry[]>([])
const auditLoading = ref(false)
const auditError = ref('')

async function loadAudit() {
  if (!canAudit.value) {
    recentLogs.value = []
    auditError.value = ''
    return
  }
  auditLoading.value = true
  auditError.value = ''
  try {
    const data = await api.auditLogs({ limit: 6 })
    recentLogs.value = data.logs
  } catch (err) {
    recentLogs.value = []
    auditError.value = err instanceof ApiError ? err.message : '加载近期动态失败'
  } finally {
    auditLoading.value = false
  }
}

function refreshDashboard() {
  emit('refresh')
  void loadAudit()
}

function shortId(id: string | null): string {
  return id ? id.slice(0, 8) : '系统 / 数据库'
}

function activitySubtitle(log: AuditLogEntry): string {
  return `操作者 ${shortId(log.actor_id)}`
}

function relativeTime(value: string): string {
  const timestamp = dateMs(value)
  if (timestamp === null) return '—'
  const diff = Date.now() - timestamp
  if (diff < 60_000) return '刚刚'
  if (diff < 3_600_000) return `${Math.floor(diff / 60_000)} 分钟前`
  if (diff < DAY_MS) return `${Math.floor(diff / 3_600_000)} 小时前`
  if (diff < 7 * DAY_MS) return `${Math.floor(diff / DAY_MS)} 天前`
  return new Date(value).toLocaleDateString()
}

const quickActions = computed(() => {
  const actions: Array<{ label: string; description: string; target: ViewTarget }> = []
  if (can('user:read')) {
    actions.push({
      label: '用户列表',
      description: '查看与编辑账户角色权限',
      target: 'users',
    })
  }
  if (can('post:moderate')) {
    actions.push({
      label: '帖子管理',
      description: '审核帖子与评论',
      target: 'post-moderation',
    })
  }
  if (can('post:category:manage')) {
    actions.push({
      label: '帖子板块',
      description: '管理板块与发帖权限',
      target: 'post-categories',
    })
  }
  return actions
})

onMounted(() => {
  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    themeQuery = window.matchMedia('(prefers-color-scheme: dark)')
    themeQuery.addEventListener('change', onThemeChange)
  }
  void loadAudit()
})

watch(canAudit, (allowed) => {
  if (allowed) void loadAudit()
})

onBeforeUnmount(() => {
  themeQuery?.removeEventListener('change', onThemeChange)
  themeQuery = null
})
</script>

<template>
  <div v-if="loading && !users.length && can('user:read')" class="dashboard dashboard--loading">
    <ULoading text="正在加载概览数据…" />
  </div>

  <div v-else class="dashboard">
    <div v-if="can('user:read')" class="stats-grid">
      <StatCard
        title="总用户数"
        :value="formatNumber(totalUsers)"
        :change="signedPercent(totalGrowth)"
        change-label="较上月"
        :change-tone="trendTone(totalGrowth)"
        tone="green"
        icon="users"
        :series="totalSeries"
      />
      <StatCard
        title="近 7 天注册"
        :value="formatNumber(recent7)"
        :change="signedPercent(weeklyChange)"
        change-label="较上周"
        :change-tone="trendTone(weeklyChange)"
        tone="teal"
        icon="user-plus"
        :series="newUsersSeries"
      />
      <StatCard
        title="通行密钥账户"
        :value="formatNumber(passkeyUsers)"
        :change="`${rate(passkeyUsers, totalUsers)}%`"
        change-label="账户覆盖率"
        change-tone="neutral"
        tone="blue"
        icon="shield"
        :series="passkeySeries"
      />
      <StatCard
        title="启用账户"
        :value="formatNumber(activeUsers)"
        :change="`${rate(activeUsers, totalUsers)}%`"
        change-label="占全部账户"
        change-tone="neutral"
        tone="amber"
        icon="activity"
        :series="activeSeries"
      />
    </div>

    <div v-if="can('user:read')" class="dashboard-grid">
      <section class="dash-panel overview-panel">
        <header class="panel-head">
          <div>
            <h3>用户概览</h3>
            <p>近 12 个月注册与增长趋势（按当前账户数据统计）</p>
          </div>
          <USegmented
            v-model="chartTab"
            :options="chartTabs"
            appearance="pill"
            aria-label="切换用户趋势指标"
          />
        </header>
        <div class="overview-chart">
          <UChart
            :option="overviewOption"
            height="100%"
            aria-label="近 12 个月用户趋势折线图"
          />
        </div>
      </section>

      <div class="side-stack">
        <section class="dash-panel status-panel">
          <header class="panel-head">
            <div>
              <h3>账户状态分布</h3>
              <p>启用、未验证与禁用账户占比</p>
            </div>
          </header>
          <div class="donut-layout">
            <div class="donut-wrap">
              <UChart
                :option="donutOption"
                height="188px"
                aria-label="账户状态分布环形图"
              />
              <div class="donut-center" aria-hidden="true">
                <strong>{{ formatNumber(totalUsers) }}</strong>
                <span>账户</span>
              </div>
            </div>
            <ul class="donut-legend">
              <li v-for="item in statusPercent" :key="item.label">
                <span class="legend-dot" :style="{ background: item.color }" />
                <span class="legend-name">{{ item.label }}</span>
                <span class="legend-count">{{ formatNumber(item.value) }}</span>
                <strong class="legend-percent">{{ item.percent }}%</strong>
              </li>
            </ul>
          </div>
        </section>

        <section class="dash-panel goals-panel">
          <header class="panel-head">
            <div>
              <h3>关键指标</h3>
              <p>账户健康度与安全能力覆盖情况</p>
            </div>
          </header>
          <div class="goals-list">
            <div v-for="goal in goals" :key="goal.label" class="goal-item">
              <div class="goal-head">
                <strong>{{ goal.label }}</strong>
                <span>{{ goal.percent }}%</span>
              </div>
              <div
                class="goal-track"
                role="progressbar"
                :aria-label="goal.label"
                aria-valuemin="0"
                aria-valuemax="100"
                :aria-valuenow="goal.percent"
              >
                <div
                  class="goal-fill"
                  :style="{ width: `${Math.min(100, Math.max(0, goal.percent))}%`, background: goal.color }"
                />
              </div>
              <div class="goal-foot">
                <span>{{ goal.current }}</span>
                <span>{{ goal.target }}</span>
              </div>
            </div>
          </div>
        </section>
      </div>
    </div>

    <div class="dashboard-bottom" :class="{ 'dashboard-bottom--single': !can('user:read') }">
      <section v-if="can('user:read')" class="dash-panel recent-panel">
        <header class="panel-head">
          <div>
            <h3>近期用户</h3>
            <p>最新注册的社区账户</p>
          </div>
          <div class="panel-actions">
            <button
              type="button"
              class="panel-link"
              :disabled="loading"
              @click="refreshDashboard"
            >
              {{ loading ? '刷新中…' : '刷新' }}
            </button>
            <button type="button" class="panel-link" @click="emit('navigate', 'users')">
              查看全部 ↗
            </button>
          </div>
        </header>

        <div v-if="recentUserRows.length" class="table-scroll-x">
          <table class="dash-table">
            <thead>
              <tr>
                <th scope="col">用户</th>
                <th scope="col">角色</th>
                <th scope="col">状态</th>
                <th scope="col">注册时间</th>
                <th scope="col" class="cell-action">操作</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="(user, index) in recentUserRows" :key="user.id">
                <td>
                  <div class="user-cell">
                    <span
                      class="user-avatar"
                      :class="`user-avatar--${index % 6}`"
                      aria-hidden="true"
                    >
                      {{ avatarInitial(user.display_name) }}
                    </span>
                    <div class="user-cell__text">
                      <ULink :to="`/user/${user.id}`" class="user-name">
                        {{ user.display_name }}
                      </ULink>
                      <span class="user-sub" :title="user.email ?? undefined">
                        {{ userSubtitle(user) }}
                      </span>
                    </div>
                  </div>
                </td>
                <td class="cell-role">{{ ROLE_LABELS[user.role] ?? user.role }}</td>
                <td>
                  <UBadge :tone="accountStatusTone(user.status)">
                    {{ accountStatusLabel(user.status) }}
                  </UBadge>
                </td>
                <td class="cell-date">
                  {{ user.created_at ? new Date(user.created_at).toLocaleDateString() : '—' }}
                </td>
                <td class="cell-action">
                  <ULink :to="`/user/${user.id}`" class="table-action">查看</ULink>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <UEmptyState v-else plain description="暂无用户数据。" />
      </section>

      <section class="dash-panel activity-panel">
        <header class="panel-head">
          <div>
            <h3>{{ canAudit ? '近期动态' : '快捷操作' }}</h3>
            <p>{{ canAudit ? '最新安全审计事件' : '常用管理入口' }}</p>
          </div>
          <div v-if="canAudit" class="panel-actions">
            <button
              type="button"
              class="panel-link"
              :disabled="auditLoading"
              @click="loadAudit"
            >
              {{ auditLoading ? '刷新中…' : '刷新' }}
            </button>
            <button
              type="button"
              class="panel-link"
              @click="emit('navigate', 'audit-logs')"
            >
              查看全部 ↗
            </button>
          </div>
        </header>

        <template v-if="canAudit">
          <div v-if="recentLogs.length" class="activity-list">
            <div v-for="log in recentLogs" :key="log.id" class="activity-item">
              <span class="activity-icon" aria-hidden="true">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                  <path d="M3 12h4l2.5-6 5 12L17 12h4"/>
                </svg>
              </span>
              <div class="activity-body">
                <strong class="activity-title">{{ auditEventLabel(log.event) }}</strong>
                <span class="activity-sub">{{ activitySubtitle(log) }}</span>
                <time class="activity-time" :datetime="log.created_at">
                  {{ relativeTime(log.created_at) }}
                </time>
              </div>
            </div>
          </div>
          <p v-else-if="auditError" class="activity-empty">
            {{ auditError }}
            <button type="button" class="panel-link" @click="loadAudit">重试</button>
          </p>
          <p v-else-if="auditLoading" class="activity-empty">正在加载近期动态…</p>
          <p v-else class="activity-empty">暂无审计动态。</p>
        </template>

        <div v-else class="quick-actions">
          <div v-if="quickActions.length" class="activity-list">
            <button
              v-for="action in quickActions"
              :key="action.target"
              type="button"
              class="activity-item activity-item--button"
              @click="emit('navigate', action.target)"
            >
              <span class="activity-icon activity-icon--blue" aria-hidden="true">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                  <path d="M5 12h14M13 6l6 6-6 6"/>
                </svg>
              </span>
              <span class="activity-body">
                <strong class="activity-title">{{ action.label }}</strong>
                <span class="activity-sub">{{ action.description }}</span>
              </span>
            </button>
          </div>
          <p v-else class="activity-empty">暂无额外的管理入口。</p>
          <div class="quick-links">
            <ULink to="/posts">社区帖子广场 →</ULink>
          </div>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.dashboard {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.dashboard--loading {
  padding: 36px 0;
}

.stats-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 16px;
}

.dashboard-grid,
.dashboard-bottom {
  display: grid;
  grid-template-columns: minmax(0, 2.15fr) minmax(280px, 1fr);
  gap: 16px;
  align-items: stretch;
}

.dashboard-bottom--single {
  grid-template-columns: minmax(0, 1fr);
}

.side-stack {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.dash-panel {
  display: flex;
  flex-direction: column;
  min-width: 0;
  padding: 20px;
  border: 1px solid var(--border);
  border-radius: 16px;
  background: var(--surface);
  box-shadow: var(--shadow);
  backdrop-filter: blur(14px);
}

.panel-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 14px;
}

.panel-head h3 {
  margin: 0;
  color: var(--text);
  font-size: 16px;
  font-weight: 600;
}

.panel-head p {
  margin-top: 4px;
  color: var(--text-muted);
  font-size: 12px;
}

.panel-actions {
  display: flex;
  align-items: center;
  gap: 10px;
}

.panel-link {
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--accent);
  font: inherit;
  font-size: 12px;
  font-weight: 600;
  white-space: nowrap;
  cursor: pointer;
}

.panel-link:hover:not(:disabled) {
  text-decoration: underline;
}

.panel-link:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.overview-panel {
  min-height: 424px;
}

.overview-chart {
  position: relative;
  flex: 1 1 auto;
  min-height: 320px;
  margin-top: 4px;
}

.overview-chart :deep(.u-chart) {
  position: absolute;
  inset: 0;
}

.status-panel {
  flex: 0 0 auto;
}

.donut-layout {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
  gap: 12px 18px;
}

.donut-wrap {
  position: relative;
  flex: 0 0 188px;
  width: 188px;
  height: 188px;
}

.donut-center {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  pointer-events: none;
}

.donut-center strong {
  color: var(--text);
  font-size: 26px;
  font-weight: 700;
  line-height: 1.1;
}

.donut-center span {
  margin-top: 2px;
  color: var(--text-muted);
  font-size: 11px;
}

.donut-legend {
  flex: 1;
  min-width: 130px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.donut-legend li {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 13px;
}

.legend-dot {
  width: 8px;
  height: 8px;
  flex: 0 0 8px;
  border-radius: 50%;
}

.legend-name {
  flex: 1;
  color: var(--text);
}

.legend-count {
  color: var(--text-muted);
  font-size: 11px;
}

.legend-percent {
  width: 36px;
  color: var(--text);
  font-size: 12px;
  font-weight: 700;
  text-align: right;
}

.goals-panel {
  flex: 1 1 auto;
}

.goals-list {
  display: flex;
  flex-direction: column;
  gap: 18px;
}

.goal-item {
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.goal-head,
.goal-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.goal-head {
  font-size: 13px;
}

.goal-head strong {
  color: var(--text);
  font-weight: 600;
}

.goal-head span {
  color: var(--text-muted);
  font-size: 12px;
}

.goal-track {
  height: 6px;
  overflow: hidden;
  border-radius: 999px;
  background: var(--muted-10);
}

.goal-fill {
  height: 100%;
  border-radius: 999px;
  transition: width 0.4s ease;
}

.goal-foot {
  color: var(--text-muted);
  font-size: 11px;
}

.recent-panel {
  min-width: 0;
}

.recent-panel .panel-head {
  margin-bottom: 8px;
}

.table-scroll-x {
  overflow-x: auto;
  margin: 0 -4px;
}

.dash-table {
  width: 100%;
  min-width: 520px;
  border-collapse: collapse;
}

.dash-table th {
  padding: 10px 8px;
  border-bottom: 1px solid var(--border);
  color: var(--text-muted);
  font-size: 11px;
  font-weight: 600;
  text-align: left;
  white-space: nowrap;
}

.dash-table td {
  padding: 12px 8px;
  border-bottom: 1px solid var(--border);
  color: var(--text);
  font-size: 13px;
  vertical-align: middle;
}

.dash-table tbody tr:last-child td {
  border-bottom: 0;
}

.user-cell {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 180px;
}

.user-avatar {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 34px;
  height: 34px;
  flex: 0 0 34px;
  border-radius: 50%;
  color: #fff;
  font-size: 11px;
  font-weight: 700;
}

.user-avatar--0 { background: #22c55e; }
.user-avatar--1 { background: #309ef2; }
.user-avatar--2 { background: #f59e0b; }
.user-avatar--3 { background: #a855f7; }
.user-avatar--4 { background: #ec4899; }
.user-avatar--5 { background: #14b8a6; }

.user-cell__text {
  min-width: 0;
}

.user-name {
  display: block;
  max-width: 170px;
  overflow: hidden;
  color: var(--text);
  font-weight: 600;
  text-decoration: none;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.user-name:hover {
  color: var(--accent);
}

.user-sub {
  display: block;
  max-width: 190px;
  overflow: hidden;
  color: var(--text-muted);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.cell-role,
.cell-date {
  color: var(--text-muted) !important;
  font-size: 12px !important;
  white-space: nowrap;
}

.cell-action {
  text-align: right !important;
  white-space: nowrap;
}

.table-action {
  color: var(--accent);
  font-size: 12px;
  font-weight: 600;
  text-decoration: none;
}

.table-action:hover {
  text-decoration: underline;
}

.activity-panel {
  min-width: 0;
}

.activity-list {
  display: flex;
  flex-direction: column;
  gap: 0;
}

.activity-item {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  width: 100%;
  padding: 12px 0;
  border: 0;
  border-bottom: 1px solid var(--border);
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
}

.activity-item:first-child {
  padding-top: 2px;
}

.activity-item:last-child {
  padding-bottom: 0;
  border-bottom: 0;
}

.activity-item--button {
  cursor: pointer;
}

.activity-item--button:hover .activity-title {
  color: var(--accent);
}

.activity-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  flex: 0 0 32px;
  border-radius: 9px;
  background: var(--success-10);
  color: var(--success);
}

.activity-icon svg {
  width: 16px;
  height: 16px;
}

.activity-icon--blue {
  background: var(--accent-10);
  color: var(--accent);
}

.activity-body {
  min-width: 0;
  flex: 1;
}

.activity-title {
  display: block;
  overflow: hidden;
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.activity-sub {
  display: block;
  margin-top: 2px;
  overflow: hidden;
  color: var(--text-muted);
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.activity-time {
  display: block;
  margin-top: 2px;
  color: var(--text-muted);
  font-size: 10px;
}

.activity-empty {
  margin: 0;
  padding: 10px 0;
  color: var(--text-muted);
  font-size: 12px;
}

.quick-links {
  margin-top: 12px;
  font-size: 12px;
}

@media (max-width: 1180px) {
  .stats-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .dashboard-grid,
  .dashboard-bottom {
    grid-template-columns: minmax(0, 1fr);
  }

  .side-stack {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    align-items: stretch;
  }
}

@media (max-width: 760px) {
  .stats-grid,
  .side-stack {
    grid-template-columns: minmax(0, 1fr);
  }

  .dash-panel {
    padding: 16px;
  }

  .overview-panel .panel-head {
    flex-wrap: wrap;
  }
}
</style>
