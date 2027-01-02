<script setup lang="ts">
import { computed, onBeforeUnmount, reactive, ref } from 'vue'
import type { EChartsCoreOption } from 'echarts/core'
import Card from '@/components/ui/Card.vue'
import PageHeader from '@/components/ui/PageHeader.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UAvatar from '@/components/ui/UAvatar.vue'
import UBadge from '@/components/ui/UBadge.vue'
import UButton from '@/components/ui/UButton.vue'
import UChart from '@/components/ui/UChart.vue'
import UDescriptions from '@/components/ui/UDescriptions.vue'
import UDivider from '@/components/ui/UDivider.vue'
import UDrawer from '@/components/ui/UDrawer.vue'
import UEmptyState from '@/components/ui/UEmptyState.vue'
import UField from '@/components/ui/UField.vue'
import UFloatingMenu from '@/components/ui/UFloatingMenu.vue'
import UInput from '@/components/ui/UInput.vue'
import ULink from '@/components/ui/ULink.vue'
import ULoading from '@/components/ui/ULoading.vue'
import UModal from '@/components/ui/UModal.vue'
import UProgress from '@/components/ui/UProgress.vue'
import USegmented from '@/components/ui/USegmented.vue'
import USelect from '@/components/ui/USelect.vue'
import UShareInvite from '@/components/ui/UShareInvite.vue'
import UStatistic from '@/components/ui/UStatistic.vue'
import UStatusPicker from '@/components/ui/UStatusPicker.vue'
import USwitch from '@/components/ui/USwitch.vue'
import UTable from '@/components/ui/UTable.vue'
import UTextarea from '@/components/ui/UTextarea.vue'
import Bar from '@/components/layout/Bar.vue'
import MenuItem from '@/components/layout/MenuItem.vue'
import SearchBox from '@/components/layout/SearchBox.vue'
import PostCard from '@/components/posts/PostCard.vue'
import MarkdownContent from '@/components/posts/MarkdownContent.vue'
import StatCard from '@/components/console/StatCard.vue'
import ConsoleOverview from '@/components/console/ConsoleOverview.vue'
import AuditLogPanel from '@/components/console/AuditLogPanel.vue'
import MailPanel from '@/components/console/MailPanel.vue'
import OAuthPanel from '@/components/console/OAuthPanel.vue'
import PostModerationPanel from '@/components/console/PostModerationPanel.vue'
import PostCategoryPanel from '@/components/console/PostCategoryPanel.vue'
import FriendsView from '@/views/FriendsView.vue'
import ExampleBlock from '@/dev/ExampleBlock.vue'
import {
  DEMO_MARKDOWN_HTML,
  DEMO_POSTS,
  DEMO_POST_DELETED,
  DEMO_POST_FEATURED_PINNED,
  DEMO_POST_HIDDEN,
  DEMO_POST_NORMAL,
  DEMO_USERS,
  installExampleApiMock,
  type ConsoleScenario,
} from '@/dev/example-fixtures'
import { STATUS_PICKER_LABELS } from '@/utils/status-picker-motion'
import type {
  BadgeTone,
  FloatingMenuItem,
  ShareInviteLocale,
  ShareInviteMember,
  StatusPickerStatus,
} from '@/utils/ui'

/* ------------------------------ 导航与布局 ------------------------------ */

const tocGroups = [
  {
    title: '通用 UI',
    links: [
      { id: 'example-card', label: 'Card' },
      { id: 'example-page-header', label: 'PageHeader' },
      { id: 'example-u-alert', label: 'UAlert' },
      { id: 'example-u-avatar', label: 'UAvatar' },
      { id: 'example-u-badge', label: 'UBadge' },
      { id: 'example-u-button', label: 'UButton' },
      { id: 'example-u-descriptions', label: 'UDescriptions' },
      { id: 'example-u-divider', label: 'UDivider' },
      { id: 'example-u-drawer', label: 'UDrawer' },
      { id: 'example-u-empty-state', label: 'UEmptyState' },
      { id: 'example-u-field', label: 'UField' },
      { id: 'example-u-floating-menu', label: 'UFloatingMenu' },
      { id: 'example-u-input', label: 'UInput' },
      { id: 'example-u-link', label: 'ULink' },
      { id: 'example-u-loading', label: 'ULoading' },
      { id: 'example-u-modal', label: 'UModal' },
      { id: 'example-u-progress', label: 'UProgress' },
      { id: 'example-u-segmented', label: 'USegmented' },
      { id: 'example-u-select', label: 'USelect' },
      { id: 'example-u-share-invite', label: 'UShareInvite' },
      { id: 'example-u-statistic', label: 'UStatistic' },
      { id: 'example-u-status-picker', label: 'UStatusPicker' },
      { id: 'example-u-switch', label: 'USwitch' },
      { id: 'example-u-table', label: 'UTable' },
      { id: 'example-u-textarea', label: 'UTextarea' },
      { id: 'example-u-chart', label: 'UChart' },
    ],
  },
  {
    title: '布局',
    links: [
      { id: 'example-bar', label: 'Bar' },
      { id: 'example-menu-item', label: 'MenuItem' },
      { id: 'example-search-box', label: 'SearchBox' },
    ],
  },
  {
    title: '帖子',
    links: [
      { id: 'example-post-card', label: 'PostCard' },
      { id: 'example-markdown-content', label: 'MarkdownContent' },
    ],
  },
  {
    title: '社交',
    links: [{ id: 'example-friends-view', label: 'FriendsView' }],
  },
  {
    title: '控制台',
    links: [
      { id: 'example-console-overview', label: 'ConsoleOverview' },
      { id: 'example-stat-card', label: 'StatCard' },
      { id: 'example-audit-log-panel', label: 'AuditLogPanel' },
      { id: 'example-mail-panel', label: 'MailPanel' },
      { id: 'example-oauth-panel', label: 'OAuthPanel' },
      { id: 'example-post-moderation-panel', label: 'PostModerationPanel' },
      { id: 'example-post-category-panel', label: 'PostCategoryPanel' },
    ],
  },
]

/* --------------------------- 控制台模拟场景 --------------------------- */

const scenario = ref<ConsoleScenario>('data')
const restoreExampleApi = installExampleApiMock(() => scenario.value)
onBeforeUnmount(restoreExampleApi)

const scenarioOptions: Array<{ value: ConsoleScenario; label: string }> = [
  { value: 'data', label: '示例数据' },
  { value: 'loading', label: '加载中' },
  { value: 'empty', label: '空数据' },
  { value: 'error', label: '请求错误' },
]
const scenarioLabel = computed(
  () => scenarioOptions.find((option) => option.value === scenario.value)?.label ?? scenario.value,
)

/* ------------------------------- UI 示例 ------------------------------- */

const buttonClicks = ref(0)
function recordButtonClick() {
  buttonClicks.value += 1
}

const floatingMenuOpen = ref(false)
const floatingMenuLastAction = ref('尚未选择')
const floatingMenuItems: FloatingMenuItem[] = [
  { value: 'new-post', label: '发布新帖', icon: '✍️' },
  { value: 'search', label: '搜索社区', icon: '🔍' },
  { value: 'messages', label: '消息通知', icon: '🔔', disabled: true },
  { value: 'settings', label: '账户设置', icon: '⚙️' },
  { value: 'logout', label: '退出登录', icon: '🚪', danger: true },
]
function onFloatingMenuSelect(item: FloatingMenuItem) {
  floatingMenuLastAction.value = `${item.label}（${item.value}）`
}

const shareInviteLocale = ref<ShareInviteLocale>('en')
const shareInviteReducedMotion = ref(false)
const shareInviteEvents = ref('尚未触发事件')
const shareInviteKey = ref(0)

const shareInviteMembers: ShareInviteMember[] = [
  { name: 'Ava Chen', initials: 'AC', role: 'Owner', tone: 'sand', email: 'ava.chen@example.com' },
  {
    name: 'Marco Rossi',
    initials: 'MR',
    role: 'Editor',
    tone: 'sage',
    email: 'marco.rossi@example.com',
  },
  { name: 'Lena Park', initials: 'LP', role: 'Viewer', tone: 'lilac', email: 'lena.park@example.com' },
]

function onShareInviteOpen() {
  shareInviteEvents.value = 'open：面板已展开'
}

function onShareInviteClose() {
  shareInviteEvents.value = 'close：面板已收起'
}

function onShareInviteInvite(members: ShareInviteMember[]) {
  shareInviteEvents.value = `invite：本地模拟添加 ${members.map((member) => member.name).join('、')}`
}

function onShareInviteCopied(url: string) {
  shareInviteEvents.value = `copied：已写入 ${url}`
}

function resetShareInvite() {
  shareInviteKey.value += 1
  shareInviteEvents.value = '已重置演示'
}

const statusPickerStatus = ref<StatusPickerStatus>('online')
const statusPickerOpen = ref(false)
const statusPickerReducedMotion = ref(false)
const statusPickerEvents = ref('尚未触发事件')
const statusPickerKey = ref(0)
const statusPickerStatusOptions: Array<{ value: StatusPickerStatus; label: string }> = [
  { value: 'online', label: STATUS_PICKER_LABELS.online },
  { value: 'focus', label: STATUS_PICKER_LABELS.focus },
  { value: 'dnd', label: STATUS_PICKER_LABELS.dnd },
]

function onStatusPickerChange(status: StatusPickerStatus) {
  statusPickerEvents.value = `statusChange：${status}（${STATUS_PICKER_LABELS[status]}）`
}

function resetStatusPicker() {
  statusPickerStatus.value = 'online'
  statusPickerOpen.value = false
  statusPickerReducedMotion.value = false
  statusPickerEvents.value = '尚未触发事件'
  statusPickerKey.value += 1
}

const buttonLoading = ref(false)
function startButtonLoading() {
  if (buttonLoading.value) return
  buttonLoading.value = true
  setTimeout(() => {
    buttonLoading.value = false
  }, 1800)
}

const buttonVariants = ['solid', 'outlined', 'dashed', 'filled', 'text', 'link'] as const
const buttonColorRows = ['primary', 'danger', 'default'] as const
const buttonPresetColors = ['blue', 'purple', 'cyan', 'green', 'pink', 'orange', 'gold', 'red'] as const

const alertInstanceKey = ref(0)
const alertVisible = ref(true)
const alertEvent = ref('尚未关闭')
function onAlertClose() {
  alertVisible.value = false
  alertEvent.value = 'close 已触发，等待 after-close…'
}
function onAlertAfterClose() {
  alertEvent.value = 'close → after-close 已完成'
}
function reopenAlert() {
  alertInstanceKey.value += 1
  alertVisible.value = true
  alertEvent.value = '已重新显示（尚未关闭）'
}

const badgeVariants: Array<{ tone: BadgeTone; label: string }> = [
  { tone: 'accent', label: 'accent' },
  { tone: 'success', label: 'success' },
  { tone: 'warning', label: 'warning' },
  { tone: 'danger', label: 'danger' },
  { tone: 'neutral', label: 'neutral' },
]

const buttonTypes: Array<'primary' | 'info' | 'success' | 'warning' | 'danger'> = [
  'primary',
  'info',
  'success',
  'warning',
  'danger',
]

type SolidSegment = 'latest' | 'hot' | 'featured'
const solidSegment = ref<SolidSegment>('latest')
const solidOptions: Array<{ value: SolidSegment; label: string }> = [
  { value: 'latest', label: '最新' },
  { value: 'hot', label: '热门' },
  { value: 'featured', label: '精华' },
]
const solidLabel = computed(
  () => solidOptions.find((option) => option.value === solidSegment.value)?.label ?? '',
)

type PillSegment = 'all' | 'published' | 'hidden'
const pillSegment = ref<PillSegment>('published')
const pillOptions: Array<{ value: PillSegment; label: string }> = [
  { value: 'all', label: '全部' },
  { value: 'published', label: '已发布' },
  { value: 'hidden', label: '已隐藏' },
]
const pillLabel = computed(
  () => pillOptions.find((option) => option.value === pillSegment.value)?.label ?? '',
)

const demoLineOption: EChartsCoreOption = {
  animationDuration: 500,
  grid: { left: 8, right: 16, top: 18, bottom: 6, containLabel: true },
  tooltip: {
    trigger: 'axis',
    backgroundColor: 'rgba(15, 23, 42, 0.9)',
    borderWidth: 0,
    textStyle: { color: '#f8fafc', fontSize: 12 },
  },
  xAxis: {
    type: 'category',
    boundaryGap: false,
    data: ['周一', '周二', '周三', '周四', '周五', '周六', '周日'],
    axisTick: { show: false },
    axisLine: { lineStyle: { color: 'rgba(148, 163, 184, 0.45)' } },
    axisLabel: { color: '#8a99ad', fontSize: 11 },
  },
  yAxis: {
    type: 'value',
    minInterval: 1,
    axisLine: { show: false },
    axisTick: { show: false },
    splitLine: { lineStyle: { color: 'rgba(148, 163, 184, 0.22)', type: 'dashed' } },
    axisLabel: { color: '#8a99ad', fontSize: 11 },
  },
  series: [
    {
      name: '新增注册',
      type: 'line',
      smooth: 0.42,
      symbol: 'circle',
      symbolSize: 6,
      showSymbol: false,
      data: [12, 18, 15, 22, 20, 26, 31],
      lineStyle: { width: 2.5, color: '#22c55e' },
      itemStyle: { color: '#22c55e' },
      areaStyle: {
        color: {
          type: 'linear',
          x: 0,
          y: 0,
          x2: 0,
          y2: 1,
          colorStops: [
            { offset: 0, color: 'rgba(34, 197, 94, 0.28)' },
            { offset: 1, color: 'rgba(34, 197, 94, 0)' },
          ],
        },
      },
    },
  ],
}

const pieLegend = [
  { name: '公告', value: 24, color: '#309ef2' },
  { name: '闲聊', value: 46, color: '#22c55e' },
  { name: '攻略', value: 18, color: '#f59e0b' },
  { name: '活动', value: 12, color: '#ef4444' },
]

const demoPieOption: EChartsCoreOption = {
  animationDuration: 500,
  tooltip: {
    trigger: 'item',
    formatter: '{b}: {c} 篇（{d}%）',
    backgroundColor: 'rgba(15, 23, 42, 0.9)',
    borderWidth: 0,
    textStyle: { color: '#f8fafc', fontSize: 12 },
  },
  series: [
    {
      name: '板块帖子',
      type: 'pie',
      radius: ['58%', '82%'],
      center: ['50%', '50%'],
      avoidLabelOverlap: false,
      label: { show: false },
      labelLine: { show: false },
      emphasis: { scale: false },
      data: pieLegend.map((item) => ({
        name: item.name,
        value: item.value,
        itemStyle: { color: item.color },
      })),
    },
  ],
}

/* --------------------------- 新增通用组件示例 --------------------------- */

const avatarTones = [
  'accent',
  'green',
  'teal',
  'blue',
  'amber',
  'purple',
  'pink',
  'neutral',
] as const

const descriptionItems = [
  { key: 'name', label: '显示名称', value: '星野' },
  { key: 'email', label: '邮箱', value: 'xingye@example.com' },
  { key: 'role', label: '角色', value: 'admin' },
  { key: 'login', label: '最近登录', value: null },
]

const verticalDescriptionItems = [
  { key: 'id', label: '用户 ID', value: '10000000-0000-4000-8000-000000000001' },
  { key: 'status', label: '账户状态', value: '正常' },
  { key: 'note', label: '备注', value: '' },
]

const inputDemo = ref('LightStar 社区')
const inputSearch = ref('')

const selectOptions = [
  { value: 'announcement', label: '公告' },
  { value: 'chat', label: '闲聊' },
  { value: 'guide', label: '攻略' },
]
const selectDemo = ref('')
const selectSmall = ref('guide')
const selectLabel = computed(
  () => selectOptions.find((option) => option.value === selectDemo.value)?.label ?? '（未选择）',
)

const fieldName = ref('')
const fieldEmail = ref('')
const fieldChannel = ref('announcement')
const fieldLabel = ref('')
const fieldBio = ref('')

const textareaDemo = ref('支持多行输入，\n并透传 rows / maxlength / placeholder 等原生属性。')
const textareaDisabled = ref('禁用状态的多行文本域')

const switchDemo = ref(true)
const switchScoped = ref(false)

const progressSteps = [25, 50, 75, 100]

const drawerOpen = ref(false)
const drawerNote = ref('')
const drawerCloseCount = ref(0)

function openDrawer() {
  drawerOpen.value = true
}

function closeDrawer() {
  if (!drawerOpen.value) return
  drawerOpen.value = false
  drawerCloseCount.value += 1
}

const confirmModalOpen = ref(false)
const contentModalOpen = ref(false)
const modalNote = ref('')
const modalResult = ref('尚未操作')

function openConfirmModal() {
  confirmModalOpen.value = true
}

function cancelConfirmModal() {
  if (!confirmModalOpen.value) return
  confirmModalOpen.value = false
  modalResult.value = '已取消确认弹窗'
}

function acceptConfirmModal() {
  confirmModalOpen.value = false
  modalResult.value = '已确认（演示操作）'
}

function openContentModal() {
  contentModalOpen.value = true
}

function closeContentModal() {
  if (!contentModalOpen.value) return
  contentModalOpen.value = false
  modalResult.value = '已关闭内容弹窗'
}

function saveContentModal() {
  contentModalOpen.value = false
  const note = modalNote.value.trim()
  modalResult.value = note ? `已保存备注：${note}` : '已保存（空备注）'
}

interface ExampleTableRow {
  id: string
  name: string
  role: string
  status: string
  statusTone: BadgeTone
  notes?: string | null
  posts: number
}

const tableColumns = [
  { key: 'name', label: '成员', className: 'cell-strong' },
  { key: 'role', label: '角色', className: 'cell-muted' },
  { key: 'status', label: '状态' },
  { key: 'notes', label: '备注', className: 'cell-muted' },
  { key: 'posts', label: '帖子', align: 'right' as const, className: 'cell-number' },
  { key: 'actions', label: '操作', align: 'right' as const, className: 'cell-actions' },
]

const tableRows: ExampleTableRow[] = [
  {
    id: 'example-user-1',
    name: '星野',
    role: 'admin',
    status: '正常',
    statusTone: 'success',
    notes: '社区管理员',
    posts: 128,
  },
  {
    id: 'example-user-2',
    name: '林间',
    role: 'user',
    status: '未验证',
    statusTone: 'warning',
    notes: null,
    posts: 6,
  },
  {
    id: 'example-user-3',
    name: '晨光',
    role: 'moderator',
    status: '正常',
    statusTone: 'success',
    notes: '',
    posts: 54,
  },
  {
    id: 'example-user-4',
    name: '白夜',
    role: 'user',
    status: '已禁用',
    statusTone: 'danger',
    notes: '违规操作，暂停使用',
    posts: 0,
  },
]
const tablePicked = ref('尚未点击')

/* ------------------------------ 布局示例 ------------------------------ */

const lastSearch = ref('')
const searchCount = ref(0)
const lastSearchLabel = computed(() => {
  if (searchCount.value === 0) return '（尚未提交）'
  return lastSearch.value ? `「${lastSearch.value}」` : '（空关键词）'
})

function onSearch(keyword: string) {
  lastSearch.value = keyword
  searchCount.value += 1
}

/* ------------------------------ 帖子示例 ------------------------------ */

const postCardCases = [
  { label: '置顶 + 精华 + 评论锁定', post: DEMO_POST_FEATURED_PINNED },
  { label: '普通已发布', post: DEMO_POST_NORMAL },
  { label: '已隐藏（附版务说明）', post: DEMO_POST_HIDDEN },
  { label: '已删除 + 已注销作者 + 无摘要', post: DEMO_POST_DELETED },
]

/* ---------------------------- 控制台概览示例 ---------------------------- */

const ADMIN_PERMISSIONS = [
  'user:read',
  'user:email:read',
  'audit:read',
  'post:moderate',
  'post:category:manage',
  'user:permission:update',
  'user:role:update',
  'mail:settings:read',
]
const READER_PERMISSIONS = ['user:read', 'user:email:read']
const MODERATOR_PERMISSIONS = ['post:moderate']
const GUEST_PERMISSIONS: string[] = []

const overviewLoading = computed(() => scenario.value === 'loading')
const overviewUsers = computed(() =>
  scenario.value === 'loading' || scenario.value === 'empty' ? [] : DEMO_USERS,
)

type OverviewEventKey = 'admin' | 'reader' | 'moderator' | 'guest'
const overviewEvents = reactive<Record<OverviewEventKey, string>>({
  admin: '尚未触发事件',
  reader: '尚未触发事件',
  moderator: '尚未触发事件',
  guest: '尚未触发事件',
})

function handleNavigate(key: OverviewEventKey, view: string) {
  overviewEvents[key] = `navigate → ${view}`
}

function handleRefresh(key: OverviewEventKey) {
  overviewEvents[key] = 'refresh'
}
</script>

<template>
  <div class="example-view">
    <div class="example-hero">
      <PageHeader
        title="组件示例"
        description="展示 front/src/components 下的全部组件与主要变体，便于开发时快速核对样式、状态与交互。"
      >
        <template #actions>
          <UBadge tone="warning">仅 DEBUG 可用</UBadge>
        </template>
      </PageHeader>

      <UAlert variant="info" show-icon>
        <p>
          本页仅在 Vite 开发模式（<code>import.meta.env.DEV</code>）注册，生产构建不包含
          <code>/example</code>
          路由与示例代码。控制台面板的接口由本地 mock 提供，不会请求真实后端。
        </p>
      </UAlert>
    </div>

    <nav class="example-toc" aria-label="组件示例目录">
      <div v-for="group in tocGroups" :key="group.title" class="example-toc__group">
        <span class="example-toc__title">{{ group.title }}</span>
        <div class="example-toc__links">
          <a
            v-for="link in group.links"
            :key="link.id"
            class="example-toc__link"
            :href="`#${link.id}`"
          >
            {{ link.label }}
          </a>
        </div>
      </div>
    </nav>

    <!-- ------------------------------------------------------------ UI -->
    <section class="example-group" aria-label="通用 UI 组件示例">
      <header class="example-group__head">
        <h2>通用 UI</h2>
        <span>front/src/components/ui · 26 个组件</span>
      </header>

      <div class="example-grid">
        <ExampleBlock
          id="example-card"
          title="Card"
          path="components/ui/Card.vue"
          wide
          description="通用卡片容器：默认插槽 + 可选 head / footer 插槽，支持 title 与 icon 快捷标题。"
        >
          <div class="demo-three-col">
            <Card>
              <p>默认卡片：只有默认插槽内容，hover 会轻微上浮。</p>
            </Card>
            <Card title="带标题与图标" icon="✨">
              通过 title 与 icon 快速渲染卡片头部，适合首页功能入口与设置分组。
            </Card>
            <Card>
              <template #head>
                <div class="demo-card-head">
                  <span class="demo-card-head__icon" aria-hidden="true">🧩</span>
                  <div>
                    <h3>自定义 head 与 footer</h3>
                    <p>head 插槽会替代默认标题</p>
                  </div>
                </div>
              </template>
              <p>Card 默认提供 head、默认内容与 footer 三个插槽，并按需渲染。</p>
              <template #footer>footer 插槽：最后更新于刚刚</template>
            </Card>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-page-header"
          title="PageHeader"
          path="components/ui/PageHeader.vue"
          wide
          description="页面标题区：标题 + 描述，支持 description / actions 插槽，窄屏下纵向排列。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">基础（仅 title）</span>
              <div class="variant-demo variant-demo--plain">
                <PageHeader title="区块标题" />
              </div>
            </div>
            <div class="variant-row">
              <span class="variant-label">description + actions 插槽</span>
              <div class="variant-demo variant-demo--plain">
                <PageHeader title="帖子管理" description="审核帖子与评论，支持置顶、精华、锁定与隐藏。">
                  <template #actions>
                    <UButton outline>次要操作</UButton>
                    <UButton>主要操作</UButton>
                  </template>
                </PageHeader>
              </div>
            </div>
            <div class="variant-row">
              <span class="variant-label">自定义 description 插槽</span>
              <div class="variant-demo variant-demo--plain">
                <PageHeader title="自定义描述">
                  <template #description>
                    <span class="demo-inline-badge">
                      <UBadge tone="success">在线</UBadge>
                      通过 description 插槽放置徽章与任意说明
                    </span>
                  </template>
                </PageHeader>
              </div>
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-alert"
          title="UAlert"
          path="components/ui/UAlert.vue"
          description="对齐 Ant Design Alert：variant（兼容 type 别名）语义、message / description / 默认插槽、showIcon / icon、action、closable 与 close / after-close 事件、banner 通栏；error 默认 role=alert，其余 status。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">variant / type（info / success / warning / error）</span>
              <div class="variant-stack">
                <UAlert variant="info">
                  信息（info）：用于不会打断操作的补充说明。
                </UAlert>
                <UAlert variant="success">
                  成功（success）：设置已保存。
                </UAlert>
                <UAlert variant="warning">
                  警告（warning）：请确认当前操作的影响。
                </UAlert>
                <UAlert variant="error">
                  错误（error）：演示带操作按钮的错误提示。
                  <template #action>
                    <UButton outline @click="recordButtonClick">重新尝试</UButton>
                  </template>
                </UAlert>
              </div>
            </div>

            <div class="variant-row">
              <span class="variant-label">show-icon + message / description</span>
              <div class="variant-stack">
                <UAlert
                  variant="success"
                  show-icon
                  message="邮箱验证成功"
                  description="验证链接已生效，账户状态已更新为启用。"
                />
                <UAlert
                  type="warning"
                  show-icon
                  message="配额即将用尽"
                  description="本月测试邮件额度剩余 2 次；type 可作为 variant 的别名。"
                />
                <UAlert
                  variant="info"
                  show-icon
                  icon="📌"
                  message="icon 属性"
                  description="传入字符串即可自定义图标；#icon 插槽可渲染任意节点。"
                />
                <UAlert
                  variant="info"
                  show-icon
                  message="action 属性"
                  description="右侧操作也可以直接通过 action 属性传入文本。"
                  action="稍后处理"
                />
              </div>
            </div>

            <div class="variant-row">
              <span class="variant-label">icon / action / closeIcon 插槽</span>
              <UAlert
                variant="info"
                show-icon
                closable
                close-label="关闭自定义图标提示"
                message="自定义图标与插槽"
                description="图标、操作与关闭按钮均可通过插槽替换。"
              >
                <template #icon>
                  <span aria-hidden="true">★</span>
                </template>
                <template #action>
                  <UButton outline @click="recordButtonClick">知道了</UButton>
                </template>
                <template #closeIcon>
                  <span aria-hidden="true">✕</span>
                </template>
              </UAlert>
            </div>

            <div class="variant-row">
              <span class="variant-label">closable + close / after-close 事件</span>
              <div class="variant-stack">
                <UAlert
                  :key="alertInstanceKey"
                  variant="info"
                  show-icon
                  closable
                  close-label="关闭可关闭提示"
                  message="可关闭提示"
                  :description="`点击右侧关闭按钮；当前状态：${alertEvent}`"
                  @close="onAlertClose"
                  @after-close="onAlertAfterClose"
                />
                <div class="variant-demo">
                  <UButton outline :disabled="alertVisible" @click="reopenAlert">
                    重新显示
                  </UButton>
                  <span class="variant-label">{{ alertEvent }}</span>
                </div>
              </div>
            </div>

            <div class="variant-row">
              <span class="variant-label">banner（无圆角通栏公告）</span>
              <UAlert
                type="success"
                banner
                show-icon
                message="banner 公告模式"
                description="无圆角、通栏铺展，适合页面顶部通知。"
              />
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-avatar"
          title="UAvatar"
          path="components/ui/UAvatar.vue"
          description="首字母头像：small / medium / large 或数值尺寸，circle / square，8 种 tone 与 solid 实色；name 为空时回退为 ?，默认插槽可覆盖内容。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">size（small / medium / large / 数值 56）</span>
              <div class="variant-demo">
                <UAvatar name="星野" size="small" />
                <UAvatar name="晨光" />
                <UAvatar name="青柠" size="large" />
                <UAvatar name="木木" :size="56" />
              </div>
            </div>
            <div class="variant-row">
              <span class="variant-label">shape（circle / square）与 8 种 tone</span>
              <div class="variant-demo">
                <UAvatar
                  v-for="tone in avatarTones"
                  :key="tone"
                  :name="tone"
                  :tone="tone"
                />
                <UAvatar name="方" tone="purple" shape="square" size="large" />
              </div>
            </div>
            <div class="variant-row">
              <span class="variant-label">solid、空 name 回退与自定义插槽</span>
              <div class="variant-demo">
                <UAvatar
                  v-for="tone in avatarTones"
                  :key="`solid-${tone}`"
                  :name="tone"
                  :tone="tone"
                  solid
                />
                <UAvatar />
                <UAvatar name="星" tone="amber" solid>★</UAvatar>
              </div>
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-badge"
          title="UBadge"
          path="components/ui/UBadge.vue"
          description="5 种 tone 色调；传入 to 时渲染为 RouterLink 徽章。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">tone（默认 accent）</span>
              <div class="variant-demo">
                <UBadge v-for="variant in badgeVariants" :key="variant.tone" :tone="variant.tone">
                  {{ variant.label }}
                </UBadge>
              </div>
            </div>
            <div class="variant-row">
              <span class="variant-label">to（渲染为 RouterLink）</span>
              <div class="variant-demo">
                <UBadge tone="accent" to="/posts">前往社区帖子 →</UBadge>
                <UBadge tone="neutral" to="/example">当前页面</UBadge>
              </div>
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-button"
          title="UButton"
          path="components/ui/UButton.vue"
          description="对齐 Ant Design Button：type 语法糖与 color × variant 变体矩阵、shape / size、icon / iconPlacement、loading（含 delay 与自定义图标）、danger / ghost / disabled、href / target、htmlType、block、autoInsertSpace；保留 outline / nativeType / 语义色等旧属性兼容。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">type 语法糖（primary / default / dashed / text / link）</span>
              <div class="variant-demo">
                <UButton type="primary">Primary</UButton>
                <UButton type="default">Default</UButton>
                <UButton type="dashed">Dashed</UButton>
                <UButton type="text">Text</UButton>
                <UButton type="link">Link</UButton>
              </div>
            </div>

            <div class="variant-row">
              <span class="variant-label">兼容旧语义 type（info / success / warning / danger）与 outline</span>
              <div class="variant-demo">
                <UButton v-for="type in buttonTypes" :key="type" :type="type">
                  {{ type }}
                </UButton>
                <UButton
                  v-for="type in buttonTypes"
                  :key="`${type}-outline`"
                  :type="type"
                  outline
                >
                  {{ type }}
                </UButton>
              </div>
            </div>

            <div class="variant-row">
              <span class="variant-label">color × variant（color / variant 优先于 type）</span>
              <div class="variant-stack">
                <div v-for="color in buttonColorRows" :key="color" class="variant-demo">
                  <UButton
                    v-for="variant in buttonVariants"
                    :key="`${color}-${variant}`"
                    :color="color"
                    :variant="variant"
                  >
                    {{ color }} / {{ variant }}
                  </UButton>
                </div>
                <div class="variant-demo">
                  <UButton
                    v-for="color in buttonPresetColors"
                    :key="color"
                    :color="color"
                    variant="filled"
                  >
                    {{ color }}
                  </UButton>
                </div>
              </div>
            </div>

            <div class="variant-row">
              <span class="variant-label">shape（default / round / circle）与 icon / iconPlacement</span>
              <div class="variant-demo">
                <UButton shape="round" type="primary">Round</UButton>
                <UButton shape="circle" type="primary" icon="🔍" />
                <UButton shape="circle" type="dashed" icon="＋" />
                <UButton type="primary" icon="🔍">搜索</UButton>
                <UButton icon="🔍" icon-placement="end">搜索</UButton>
                <UButton type="text">
                  <template #icon>★</template>
                  插槽图标
                </UButton>
              </div>
            </div>

            <div class="variant-row">
              <span class="variant-label">size（small 24px / medium 32px / large 40px）</span>
              <div class="variant-demo">
                <UButton size="small">small</UButton>
                <UButton size="medium">medium</UButton>
                <UButton size="large">large</UButton>
              </div>
            </div>

            <div class="variant-row">
              <span class="variant-label">loading（boolean / delay / 自定义图标 / 点击加载）</span>
              <div class="variant-demo">
                <UButton type="primary" loading>加载中</UButton>
                <UButton type="primary" :loading="{ delay: 400 }">延迟显示</UButton>
                <UButton type="primary" :loading="{ icon: '⏳' }">自定义图标</UButton>
                <UButton type="primary" :loading="buttonLoading" @click="startButtonLoading">
                  点击触发加载
                </UButton>
                <UButton shape="circle" type="primary" loading />
              </div>
            </div>

            <div class="variant-row">
              <span class="variant-label">danger / ghost / disabled / autoInsertSpace</span>
              <div class="variant-stack">
                <div class="variant-demo">
                  <UButton type="primary" danger>Primary Danger</UButton>
                  <UButton type="dashed" danger>Dashed Danger</UButton>
                  <UButton type="link" danger>Link Danger</UButton>
                  <UButton disabled>禁用</UButton>
                  <UButton type="danger" outline disabled>禁用 outline</UButton>
                  <UButton @click="recordButtonClick">点击次数：{{ buttonClicks }}</UButton>
                </div>
                <div class="variant-demo" style="padding: 12px; border-radius: 10px; background: #243447;">
                  <UButton ghost>Ghost</UButton>
                  <UButton type="primary" ghost>Ghost Primary</UButton>
                  <UButton type="danger" ghost>Ghost Danger</UButton>
                  <UButton ghost disabled>Ghost Disabled</UButton>
                </div>
                <div class="variant-demo">
                  <UButton type="primary">确定</UButton>
                  <UButton type="primary" :auto-insert-space="false">确定（关闭空格）</UButton>
                </div>
              </div>
            </div>

            <div class="variant-row">
              <span class="variant-label">block / href / htmlType</span>
              <div class="variant-demo variant-demo--stack">
                <UButton block @click="recordButtonClick">block 占满整行</UButton>
                <div class="demo-row">
                  <UButton outline html-type="button" @click="recordButtonClick">
                    htmlType=button
                  </UButton>
                  <UButton outline html-type="submit" @click="recordButtonClick">
                    htmlType=submit
                  </UButton>
                  <UButton outline native-type="button" @click="recordButtonClick">
                    nativeType=button
                  </UButton>
                  <UButton type="link" href="/posts" target="_self">链接按钮（href）</UButton>
                </div>
              </div>
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-descriptions"
          title="UDescriptions"
          path="components/ui/UDescriptions.vue"
          wide
          description="描述列表：horizontal / vertical 布局、bordered 边框分隔、空值回退为 —，支持 #value-<key> 插槽自定义值。"
        >
          <div class="demo-desc-grid">
            <div class="demo-desc-card">
              <span class="variant-label">horizontal（默认）</span>
              <UDescriptions :items="descriptionItems" />
            </div>
            <div class="demo-desc-card">
              <span class="variant-label">vertical</span>
              <UDescriptions :items="verticalDescriptionItems" layout="vertical" />
            </div>
            <div class="demo-desc-card demo-desc-card--wide">
              <span class="variant-label">bordered + #value-role 插槽</span>
              <UDescriptions :items="descriptionItems" bordered>
                <template #value-role>
                  <UBadge tone="accent">管理员</UBadge>
                </template>
              </UDescriptions>
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-divider"
          title="UDivider"
          path="components/ui/UDivider.vue"
          description="分隔线：纯分割线、text 属性、默认插槽文字与 dashed 虚线样式。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">默认（纯分割线）</span>
              <UDivider />
            </div>
            <div class="variant-row">
              <span class="variant-label">text / 默认插槽 / dashed</span>
              <div class="demo-divider-stack">
                <UDivider text="使用 text 属性" />
                <UDivider>使用默认插槽</UDivider>
                <UDivider dashed />
                <UDivider dashed>虚线分隔</UDivider>
              </div>
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-drawer"
          title="UDrawer"
          path="components/ui/UDrawer.vue"
          description="右侧抽屉：Teleport 到 body，支持 title / subtitle / 默认插槽 / footer 插槽，内置关闭按钮、遮罩与 Esc 关闭。"
        >
          <div class="variant-stack">
            <div class="variant-demo">
              <UButton @click="openDrawer">打开编辑抽屉</UButton>
              <span class="demo-note">
                状态：{{ drawerOpen ? '已打开' : '已关闭' }} · 累计关闭 {{ drawerCloseCount }} 次
              </span>
            </div>
            <p class="demo-note">
              抽屉挂载在 body 上，点击遮罩、右上角关闭按钮或按 Esc 都会触发 close 事件。
            </p>
            <UDrawer
              :open="drawerOpen"
              title="编辑成员"
              subtitle="演示抽屉：副标题、正文与 footer 插槽"
              @close="closeDrawer"
            >
              <UDescriptions :items="descriptionItems" bordered />
              <UField label="备注" for-id="example-drawer-note">
                <UInput
                  id="example-drawer-note"
                  v-model="drawerNote"
                  placeholder="输入一些备注…"
                />
              </UField>
              <template #footer>
                <UButton @click="closeDrawer">保存并关闭</UButton>
                <UButton outline @click="closeDrawer">取消</UButton>
              </template>
            </UDrawer>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-empty-state"
          title="UEmptyState"
          path="components/ui/UEmptyState.vue"
          description="默认边框空态与 plain 紧凑空态；支持默认插槽自定义正文与 action 插槽。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">description（默认边框）</span>
              <UEmptyState description="还没有内容，稍后再来看看。" />
            </div>
            <div class="variant-row">
              <span class="variant-label">plain</span>
              <UEmptyState plain description="没有符合筛选条件的帖子。" />
            </div>
            <div class="variant-row">
              <span class="variant-label">默认插槽 + action</span>
              <UEmptyState>
                自定义空状态正文，可通过默认插槽覆盖 description。
                <template #action>
                  <UButton outline @click="recordButtonClick">新建内容</UButton>
                </template>
              </UEmptyState>
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-floating-menu"
          title="UFloatingMenu"
          path="components/ui/UFloatingMenu.vue"
          description="悬浮展开菜单：圆形按钮点击后展开操作列表，支持图标、危险项、禁用项、四角定位、v-model 与键盘操作（方向键 / Home / End / Esc）。"
        >
          <div class="variant-stack">
            <div class="demo-floating-stage">
              <div class="demo-floating-stage__hint">
                <strong>悬浮操作菜单</strong>
                <span>点击右下角按钮展开，点击空白处或按 Esc 收起。</span>
              </div>
              <UFloatingMenu
                v-model="floatingMenuOpen"
                :items="floatingMenuItems"
                :fixed="false"
                position="bottom-right"
                :offset="20"
                label="社区快捷操作"
                @select="onFloatingMenuSelect"
              />
            </div>
            <p class="demo-note">
              菜单状态：{{ floatingMenuOpen ? '已展开' : '已收起' }} · 最近选择：{{ floatingMenuLastAction }}
            </p>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-field"
          title="UField"
          path="components/ui/UField.vue"
          description="表单字段布局：label / optional / hint / hintAlign / 自定义 label 插槽；通过默认插槽组合 UInput / USelect / UTextarea 等控件。"
        >
          <div class="demo-field-grid">
            <UField label="显示名称" for-id="example-field-name">
              <UInput
                id="example-field-name"
                v-model="fieldName"
                type="text"
                placeholder="例如 LightStar"
              />
            </UField>
            <UField
              label="邮箱"
              for-id="example-field-email"
              optional
              hint="用于接收通知，不会公开展示"
            >
              <UInput
                id="example-field-email"
                v-model="fieldEmail"
                type="email"
                placeholder="name@example.com"
              />
            </UField>
            <UField
              label="所属板块"
              for-id="example-field-channel"
              hint="hintAlign=end"
              hint-align="end"
            >
              <USelect id="example-field-channel" v-model="fieldChannel">
                <option value="announcement">公告</option>
                <option value="chat">综合</option>
                <option value="guide">攻略</option>
              </USelect>
            </UField>
            <UField>
              <template #label>
                自定义 label 插槽
                <UBadge tone="warning">新</UBadge>
              </template>
              <UInput v-model="fieldLabel" type="text" placeholder="label 插槽可放任意内容" />
            </UField>
            <UField label="禁用输入" hint="disabled 状态">
              <UInput model-value="不可编辑" disabled aria-label="禁用输入示例" />
            </UField>
            <UField label="多行内容" class="demo-field-wide">
              <UTextarea
                v-model="fieldBio"
                rows="3"
                placeholder="支持多行输入与纵向调整大小"
              />
            </UField>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-input"
          title="UInput"
          path="components/ui/UInput.vue"
          description="输入框封装：基于 defineModel 绑定原生 input（不打断中文 IME 组合输入），支持 size、disabled、type、prefix / suffix 插槽与属性透传。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">v-model + prefix / suffix 插槽</span>
              <div class="variant-demo">
                <UInput v-model="inputDemo" class="demo-input-grow" aria-label="社区名称示例">
                  <template #prefix>
                    <span aria-hidden="true">🏷️</span>
                  </template>
                  <template #suffix>
                    <button
                      type="button"
                      class="demo-input-suffix"
                      @click="inputDemo = ''"
                    >
                      清空
                    </button>
                  </template>
                </UInput>
                <span class="demo-note">绑定值：{{ inputDemo || '（空）' }}</span>
              </div>
            </div>
            <div class="variant-row">
              <span class="variant-label">size=&quot;small&quot; / 禁用 / password 类型</span>
              <div class="variant-demo">
                <UInput
                  v-model="inputSearch"
                  size="small"
                  type="search"
                  placeholder="搜索示例…"
                  aria-label="small 搜索输入示例"
                >
                  <template #prefix>
                    <span aria-hidden="true">🔍</span>
                  </template>
                </UInput>
                <UInput model-value="不可编辑" disabled aria-label="禁用输入示例" />
                <UInput
                  model-value="passkey-secret"
                  type="password"
                  aria-label="密码输入示例"
                />
              </div>
            </div>
            <p class="demo-note">small 搜索框绑定值：{{ inputSearch || '（空）' }}</p>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-link"
          title="ULink"
          path="components/ui/ULink.vue"
          description="primary / muted 两种颜色，支持内部 RouterLink（to）与外部 href。"
        >
          <div class="variant-demo">
            <ULink to="/example">RouterLink · primary</ULink>
            <ULink to="/example" type="muted">RouterLink · muted</ULink>
            <ULink href="https://example.com">外部 href · primary</ULink>
            <ULink href="https://example.com" type="muted">外部 href · muted</ULink>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-loading"
          title="ULoading"
          path="components/ui/ULoading.vue"
          description="带 role=status 的加载文案，支持自定义 text。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">默认文案</span>
              <UEmptyState plain><ULoading /></UEmptyState>
            </div>
            <div class="variant-row">
              <span class="variant-label">自定义 text</span>
              <UEmptyState plain><ULoading text="正在加载审计日志…" /></UEmptyState>
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-modal"
          title="UModal"
          path="components/ui/UModal.vue"
          description="确认 / 内容弹窗：Teleport 到 body，支持 role=alertdialog、size=small/medium、description 与 footer 插槽；Esc、遮罩、关闭按钮均触发 close。"
        >
          <div class="variant-stack">
            <div class="variant-demo">
              <UButton type="danger" outline @click="openConfirmModal">
                确认弹窗（small / alertdialog）
              </UButton>
              <UButton outline @click="openContentModal">
                内容弹窗（medium / dialog）
              </UButton>
            </div>
            <p class="demo-note">
              最近事件：{{ modalResult }}；弹窗挂载在 body 上，按 Esc、点击遮罩或关闭按钮都会触发 close。
            </p>
          </div>
          <UModal
            :open="confirmModalOpen"
            title="确认删除示例"
            description="此操作不可撤销，请确认是否继续。"
            role="alertdialog"
            @close="cancelConfirmModal"
          >
            <p>这里可以放置确认弹窗的正文说明。</p>
            <template #footer>
              <UButton outline @click="cancelConfirmModal">取消</UButton>
              <UButton type="danger" @click="acceptConfirmModal">确认</UButton>
            </template>
          </UModal>
          <UModal
            :open="contentModalOpen"
            title="编辑备注"
            description="medium 宽度适合放置表单类内容。"
            size="medium"
            @close="closeContentModal"
          >
            <UField label="备注" for-id="example-modal-note">
              <UInput
                id="example-modal-note"
                v-model="modalNote"
                placeholder="输入备注后保存…"
              />
            </UField>
            <template #footer>
              <UButton outline @click="closeContentModal">取消</UButton>
              <UButton @click="saveContentModal">保存</UButton>
            </template>
          </UModal>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-progress"
          title="UProgress"
          path="components/ui/UProgress.vue"
          description="进度条：连续与分段（steps > 1）两种形态，支持 percent、color、height、ariaLabel；分段模式按每段阈值逐段点亮。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">连续进度条（percent / height / color）</span>
              <div class="variant-demo variant-demo--stack">
                <UProgress :percent="32" aria-label="示例进度 32%" />
                <UProgress
                  :percent="68"
                  height="10px"
                  color="#f59e0b"
                  aria-label="示例进度 68%"
                />
                <UProgress :percent="100" color="#22c55e" aria-label="示例进度 100%" />
              </div>
            </div>
            <div class="variant-row">
              <span class="variant-label">
                分段进度条（steps=4：percent = 25 / 50 / 75 / 100）
              </span>
              <div class="variant-demo variant-demo--stack">
                <UProgress
                  v-for="step in progressSteps"
                  :key="step"
                  :percent="step"
                  :steps="4"
                  height="4px"
                  aria-label="密码强度示例"
                />
              </div>
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-segmented"
          title="USegmented"
          path="components/ui/USegmented.vue"
          description="泛型分段控件：solid 与 pill 两种外观，支持 v-model 双向绑定。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">
                appearance=&quot;solid&quot;（当前：{{ solidLabel }} / {{ solidSegment }}）
              </span>
              <div class="variant-demo">
                <USegmented
                  v-model="solidSegment"
                  :options="solidOptions"
                  aria-label="solid 分段控件示例"
                />
              </div>
            </div>
            <div class="variant-row">
              <span class="variant-label">
                appearance=&quot;pill&quot;（当前：{{ pillLabel }} / {{ pillSegment }}）
              </span>
              <div class="variant-demo">
                <USegmented
                  v-model="pillSegment"
                  :options="pillOptions"
                  appearance="pill"
                  aria-label="pill 分段控件示例"
                />
              </div>
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-select"
          title="USelect"
          path="components/ui/USelect.vue"
          description="原生 select 封装：defineModel 双向绑定，支持 size=small / medium、disabled 与原生属性透传。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">v-model 与占位选项</span>
              <div class="variant-demo">
                <USelect v-model="selectDemo" aria-label="板块选择示例">
                  <option value="" disabled>请选择板块</option>
                  <option v-for="option in selectOptions" :key="option.value" :value="option.value">
                    {{ option.label }}
                  </option>
                </USelect>
                <span class="demo-note">
                  绑定值：{{ selectLabel }}（{{ selectDemo || '空字符串' }}）
                </span>
              </div>
            </div>
            <div class="variant-row">
              <span class="variant-label">small 与 disabled</span>
              <div class="variant-demo">
                <USelect v-model="selectSmall" size="small" aria-label="small 尺寸选择示例">
                  <option v-for="option in selectOptions" :key="option.value" :value="option.value">
                    {{ option.label }}
                  </option>
                </USelect>
                <USelect model-value="chat" disabled aria-label="禁用下拉示例">
                  <option value="chat">禁用状态</option>
                </USelect>
                <span class="demo-note">small 绑定值：{{ selectSmall }}</span>
              </div>
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-share-invite"
          title="UShareInvite"
          path="components/ui/UShareInvite.vue"
          wide
          description="分享邀请面板：展开 / 收起阻尼弹簧形变，同一标题按钮在标题胶囊与深色 Share 按钮间移动缩放；支持邮箱标签批量粘贴、Editor / Viewer 权限弹层、本地模拟邀请与复制链接反馈，以及 en / zh 与 reduced-motion。"
        >
          <div class="variant-stack">
            <div class="demo-share-toolbar">
              <USegmented
                v-model="shareInviteLocale"
                :options="[
                  { value: 'en', label: 'English' },
                  { value: 'zh', label: '中文' },
                ]"
              />
              <USwitch
                v-model="shareInviteReducedMotion"
                checked-label="减少动态效果：开"
                unchecked-label="减少动态效果：关"
              />
              <UButton outline @click="resetShareInvite">重置演示</UButton>
              <span class="demo-note">{{ shareInviteEvents }}</span>
            </div>
            <UShareInvite
              :key="shareInviteKey"
              :locale="shareInviteLocale"
              :reduced-motion="shareInviteReducedMotion"
              :members="shareInviteMembers"
              :height="500"
              @open="onShareInviteOpen"
              @close="onShareInviteClose"
              @invite="onShareInviteInvite"
              @copied="onShareInviteCopied"
            />
            <p class="demo-note">
              演示仅在本地生效，不会发送邮件或真实权限请求；邀请成员后收起可见叠加头像与 +N 计数，复制链接会写入带 hash=q4-plan 的当前页面地址。
            </p>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-statistic"
          title="UStatistic"
          path="components/ui/UStatistic.vue"
          wide
          description="统计数值卡片：title + value + 可选 description，支持 description 插槽覆盖说明。"
        >
          <div class="demo-stat-grid">
            <UStatistic title="社区成员" :value="DEMO_USERS.length" description="示例用户数据" />
            <UStatistic title="示例帖子" :value="DEMO_POSTS.length" description="覆盖各状态与板块" />
            <UStatistic title="自定义描述" value="99.9%">
              <template #description>通过 <code>description</code> 插槽渲染</template>
            </UStatistic>
            <UStatistic title="无描述" value="—" />
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-status-picker"
          title="UStatusPicker"
          path="components/ui/UStatusPicker.vue"
          wide
          description="头像状态选择器：玻璃状态圆点展开为 在线 / 专注 / 请勿打扰 三个状态选项，弹性提示气泡跟随当前选项移动；支持 status / open / height / scale / expandedScale（默认 1 = 100%）/ reducedMotion，用户选中不同状态时触发 statusChange。"
        >
          <div class="variant-stack">
            <div class="demo-share-toolbar">
              <USegmented
                v-model="statusPickerStatus"
                :options="statusPickerStatusOptions"
                aria-label="外部切换头像状态"
              />
              <UButton outline @click="statusPickerOpen = !statusPickerOpen">
                {{ statusPickerOpen ? '收起（open=false）' : '展开（open=true）' }}
              </UButton>
              <USwitch
                v-model="statusPickerReducedMotion"
                checked-label="减少动态效果：开"
                unchecked-label="减少动态效果：关"
              />
              <UButton outline @click="resetStatusPicker">重置演示</UButton>
              <span class="demo-note">{{ statusPickerEvents }}</span>
            </div>
            <UStatusPicker
              :key="statusPickerKey"
              v-model:status="statusPickerStatus"
              v-model:open="statusPickerOpen"
              :reduced-motion="statusPickerReducedMotion"
              :height="270"
              @status-change="onStatusPickerChange"
            />
            <p class="demo-note">
              点击头像右上角玻璃圆点展开，悬停选项查看弹性气泡；外部切换 status 不会触发
              statusChange，点击空白处或按 Esc 收起。
            </p>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-switch"
          title="USwitch"
          path="components/ui/USwitch.vue"
          description="开关：role=switch + aria-checked，v-model 绑定 boolean；支持 checkedLabel / uncheckedLabel、作用域默认插槽与 disabled。"
        >
          <div class="variant-stack">
            <div class="variant-demo">
              <USwitch
                v-model="switchDemo"
                checked-label="通知已开启"
                unchecked-label="通知已关闭"
              />
              <USwitch v-model="switchScoped">
                <template #default="{ checked }">
                  {{ checked ? '自定义插槽：开' : '自定义插槽：关' }}
                </template>
              </USwitch>
              <USwitch :model-value="true" disabled checked-label="禁用（开启）" />
              <USwitch :model-value="false" disabled unchecked-label="禁用（关闭）" />
            </div>
            <p class="demo-note">绑定值：{{ switchDemo }} / {{ switchScoped }}</p>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-table"
          title="UTable"
          path="components/ui/UTable.vue"
          wide
          description="数据表格：columns 支持 align / width / className，rowKey 支持字段或函数，#cell-<key> 插槽自定义单元格；空值默认显示 —，配合全局 .table-scroll / .data-table 样式。"
        >
          <div class="variant-stack">
            <UTable :columns="tableColumns" :rows="tableRows" row-key="id" min-width="640px">
              <template #cell-name="{ row, index }">
                <div class="cell-identity">
                  <UAvatar
                    :name="row.name"
                    size="small"
                    :tone="avatarTones[index % avatarTones.length]"
                  />
                  <span class="cell-identity__title">{{ row.name }}</span>
                </div>
              </template>
              <template #cell-status="{ row }">
                <UBadge :tone="row.statusTone">{{ row.status }}</UBadge>
              </template>
              <template #cell-actions="{ row }">
                <div class="row-actions">
                  <UButton size="small" outline @click="tablePicked = row.name">查看</UButton>
                </div>
              </template>
            </UTable>
            <p class="demo-note">备注为空时回退为 —；最近点击：{{ tablePicked }}</p>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-textarea"
          title="UTextarea"
          path="components/ui/UTextarea.vue"
          description="多行文本域：defineModel 直绑原生 textarea，支持 disabled 与 rows / maxlength / placeholder 等属性透传。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">v-model（rows=4 / maxlength=200）</span>
              <UTextarea
                v-model="textareaDemo"
                rows="4"
                maxlength="200"
                placeholder="写下你的内容…"
                aria-label="多行文本示例"
              />
              <small class="demo-note">{{ textareaDemo.length }} / 200 字符</small>
            </div>
            <div class="variant-row">
              <span class="variant-label">disabled</span>
              <UTextarea
                v-model="textareaDisabled"
                rows="2"
                disabled
                aria-label="禁用文本域示例"
              />
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-u-chart"
          title="UChart"
          path="components/ui/UChart.vue"
          wide
          description="ECharts 容器封装：按需注册 LineChart / PieChart，支持 option 响应式更新、ResizeObserver 自适应与卸载销毁。"
        >
          <div class="demo-chart-grid">
            <div class="demo-chart-card">
              <div class="demo-chart-head">
                <h4>折线图（line + 渐变面积）</h4>
                <span>height=&quot;240px&quot;</span>
              </div>
              <UChart
                :option="demoLineOption"
                height="240px"
                aria-label="示例折线图：近 7 天新增注册"
              />
            </div>
            <div class="demo-chart-card">
              <div class="demo-chart-head">
                <h4>环形图（pie）</h4>
                <span>height=&quot;200px&quot;</span>
              </div>
              <UChart
                :option="demoPieOption"
                height="200px"
                aria-label="示例环形图：板块帖子占比"
              />
              <ul class="demo-chart-legend" aria-label="环形图图例">
                <li v-for="item in pieLegend" :key="item.name">
                  <span class="demo-chart-dot" :style="{ background: item.color }" />
                  <span class="demo-chart-name">{{ item.name }}</span>
                  <strong>{{ item.value }} 篇</strong>
                </li>
              </ul>
            </div>
          </div>
        </ExampleBlock>
      </div>
    </section>

    <!-- ---------------------------------------------------------- 布局 -->
    <section class="example-group" aria-label="布局组件示例">
      <header class="example-group__head">
        <h2>布局</h2>
        <span>front/src/components/layout · 3 个组件</span>
      </header>

      <div class="example-grid">
        <ExampleBlock
          id="example-bar"
          title="Bar"
          path="components/layout/Bar.vue"
          wide
          description="顶部导航栏：包含品牌链接、SearchBox 与菜单插槽；预览容器内取消 sticky 以便嵌入展示。"
        >
          <div class="demo-bar-frame">
            <Bar title="LightStar">
              <MenuItem link="/example">组件</MenuItem>
              <MenuItem link="/posts">帖子</MenuItem>
              <MenuItem link="/account" variant="pill">账户</MenuItem>
            </Bar>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-menu-item"
          title="MenuItem"
          path="components/layout/MenuItem.vue"
          description="基于 RouterLink 的导航项：text 与 pill 两种 variant，当前路由自动高亮。"
        >
          <div class="variant-stack">
            <div class="variant-row">
              <span class="variant-label">variant=&quot;text&quot;（active / 默认）</span>
              <div class="variant-demo">
                <MenuItem link="/example">组件（active）</MenuItem>
                <MenuItem link="/posts">帖子</MenuItem>
              </div>
            </div>
            <div class="variant-row">
              <span class="variant-label">variant=&quot;pill&quot;（active / 默认）</span>
              <div class="variant-demo">
                <MenuItem link="/example" variant="pill">组件（active）</MenuItem>
                <MenuItem link="/posts" variant="pill">帖子</MenuItem>
              </div>
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-search-box"
          title="SearchBox"
          path="components/layout/SearchBox.vue"
          description="只派发 search 事件的搜索框；提交或点击搜索按钮时触发，关键词会 trim。"
        >
          <div class="variant-stack">
            <SearchBox @search="onSearch" />
            <p class="demo-note">
              search 事件已触发 {{ searchCount }} 次，最近一次{{ lastSearchLabel }}。
            </p>
          </div>
        </ExampleBlock>
      </div>
    </section>

    <!-- ---------------------------------------------------------- 帖子 -->
    <section class="example-group" aria-label="帖子组件示例">
      <header class="example-group__head">
        <h2>帖子</h2>
        <span>front/src/components/posts · 2 个组件</span>
      </header>

      <div class="example-grid">
        <ExampleBlock
          id="example-post-card"
          title="PostCard"
          path="components/posts/PostCard.vue"
          wide
          description="帖子卡片：分类、置顶 / 精华 / 评论锁定 / 状态徽章、作者链接、摘要、时间与评论数。"
        >
          <div class="demo-post-grid">
            <div v-for="item in postCardCases" :key="item.post.id" class="demo-post-case">
              <span class="variant-label">{{ item.label }}</span>
              <PostCard :post="item.post" />
            </div>
          </div>
        </ExampleBlock>

        <ExampleBlock
          id="example-markdown-content"
          title="MarkdownContent"
          path="components/posts/MarkdownContent.vue"
          wide
          description="渲染服务端按白名单清洗后的 Markdown HTML（v-html）；覆盖标题、列表、引用、代码、表格、分隔线、图片与链接。"
        >
          <div class="demo-markdown-shell">
            <MarkdownContent :html="DEMO_MARKDOWN_HTML" />
          </div>
        </ExampleBlock>
      </div>
    </section>

    <!-- ---------------------------------------------------------- 社交 -->
    <section class="example-group" aria-label="社交组件示例">
      <header class="example-group__head">
        <h2>社交</h2>
        <span>views/FriendsView.vue · 关注与好友</span>
      </header>

      <div class="example-grid">
        <ExampleBlock
          id="example-friends-view"
          title="FriendsView"
          path="views/FriendsView.vue"
          wide
          plain
          description="好友与关注页面：好友 / 收到与已发送申请 / 黑名单 / 我的关注五个视图，支持添加好友（UID 或主页链接）、接受（默认互关）、拒绝、撤回、删除好友、拉黑/解除拉黑、取关与隐私设置；示例页由 mock 提供状态，跟随顶部「控制台模拟场景」切换空态 / 加载 / 错误。"
        >
          <FriendsView :key="`example-friends-${scenario}`" />
        </ExampleBlock>
      </div>
    </section>

    <!-- -------------------------------------------------------- 控制台 -->
    <section class="example-group example-group--console" aria-label="控制台组件示例">
      <header class="example-group__head">
        <h2>控制台</h2>
        <span>front/src/components/console · 7 个组件</span>
      </header>

      <div class="demo-console-toolbar">
        <div class="demo-console-toolbar__text">
          <strong>控制台模拟场景：{{ scenarioLabel }}</strong>
          <span>
            以下控制台面板与管理员概览共用本地 mock；切换场景会重新挂载面板，用于展示加载中、空数据与请求错误态。
          </span>
        </div>
        <USegmented
          v-model="scenario"
          :options="scenarioOptions"
          appearance="pill"
          aria-label="切换控制台面板模拟场景"
        />
      </div>

      <ExampleBlock
        id="example-console-overview"
        title="ConsoleOverview"
        path="components/console/ConsoleOverview.vue"
        wide
        plain
        description="控制台概览仪表盘：统计卡、ECharts 趋势/环形图、关键指标、近期用户与审计动态。通过可选 permissions 属性注入权限组合，便于独立预览权限变体。"
      >
        <div class="variant-stack">
          <div class="demo-variant-panel">
            <header class="demo-variant-head">
              <strong>完整管理员权限</strong>
              <UBadge tone="accent">user:read · audit:read · post:*</UBadge>
              <span>受模拟场景影响，当前：{{ scenarioLabel }}</span>
            </header>
            <div class="demo-dashboard-frame">
              <ConsoleOverview
                :key="`overview-admin-${scenario}`"
                :users="overviewUsers"
                :loading="overviewLoading"
                :permissions="ADMIN_PERMISSIONS"
                @navigate="handleNavigate('admin', $event)"
                @refresh="handleRefresh('admin')"
              />
            </div>
            <p class="demo-event-line">emit 事件：{{ overviewEvents.admin }}</p>
          </div>

          <div class="demo-variant-panel">
            <header class="demo-variant-head">
              <strong>仅 user:read（无 audit:read）</strong>
              <UBadge tone="success">user:read</UBadge>
              <span>右下角由「近期动态」回退为「快捷操作」</span>
            </header>
            <div class="demo-dashboard-frame">
              <ConsoleOverview
                :users="DEMO_USERS"
                :loading="false"
                :permissions="READER_PERMISSIONS"
                @navigate="handleNavigate('reader', $event)"
                @refresh="handleRefresh('reader')"
              />
            </div>
            <p class="demo-event-line">emit 事件：{{ overviewEvents.reader }}</p>
          </div>

          <div class="demo-variant-panel">
            <header class="demo-variant-head">
              <strong>仅 post:moderate（无 user:read / audit:read）</strong>
              <UBadge tone="warning">post:moderate</UBadge>
              <span>无用户统计，仅显示快捷操作入口</span>
            </header>
            <div class="demo-dashboard-frame">
              <ConsoleOverview
                :users="[]"
                :loading="false"
                :permissions="MODERATOR_PERMISSIONS"
                @navigate="handleNavigate('moderator', $event)"
                @refresh="handleRefresh('moderator')"
              />
            </div>
            <p class="demo-event-line">emit 事件：{{ overviewEvents.moderator }}</p>
          </div>

          <div class="demo-variant-panel">
            <header class="demo-variant-head">
              <strong>无管理权限（普通用户）</strong>
              <UBadge tone="neutral">permissions: []</UBadge>
              <span>快捷操作空状态</span>
            </header>
            <div class="demo-dashboard-frame">
              <ConsoleOverview
                :users="[]"
                :loading="false"
                :permissions="GUEST_PERMISSIONS"
                @navigate="handleNavigate('guest', $event)"
                @refresh="handleRefresh('guest')"
              />
            </div>
            <p class="demo-event-line">emit 事件：{{ overviewEvents.guest }}</p>
          </div>
        </div>
      </ExampleBlock>

      <ExampleBlock
        id="example-stat-card"
        title="StatCard"
        path="components/console/StatCard.vue"
        wide
        plain
        description="控制台统计卡：4 种 tone / icon、changeTone（positive / negative / neutral）、hint 与省略 series 时的兜底折线。"
      >
        <div class="demo-stat-stack">
          <div class="demo-stat-grid">
            <StatCard
              title="总用户数"
              :value="18"
              change="+12.5%"
              change-label="较上月"
              change-tone="positive"
              tone="green"
              icon="users"
              :series="[2, 3, 4, 5, 7, 9, 12, 18]"
            />
            <StatCard
              title="近 7 天注册"
              :value="4"
              change="+33.3%"
              change-label="较上周"
              change-tone="positive"
              tone="teal"
              icon="user-plus"
              :series="[1, 2, 2, 3, 3, 5, 4, 4]"
            />
            <StatCard
              title="通行密钥账户"
              value="9"
              change="50%"
              change-label="账户覆盖率"
              change-tone="neutral"
              tone="blue"
              icon="shield"
              :series="[1, 2, 3, 4, 5, 6, 8, 9]"
            />
            <StatCard
              title="启用账户"
              :value="14"
              change="77.8%"
              change-label="占全部账户"
              change-tone="neutral"
              tone="amber"
              icon="activity"
              :series="[4, 6, 7, 9, 10, 11, 13, 14]"
            />
          </div>
          <div class="demo-stat-grid">
            <StatCard
              title="近 7 天注册（下降）"
              :value="4"
              change="-8.3%"
              change-label="较上周"
              change-tone="negative"
              tone="teal"
              icon="user-plus"
              :series="[5, 4, 6, 4, 7, 6, 3, 4]"
            />
            <StatCard
              title="通行密钥覆盖率（持平）"
              value="38%"
              change="0%"
              change-label="与上周持平"
              change-tone="neutral"
              tone="blue"
              icon="shield"
              :series="[3, 3, 4, 4, 4, 4, 5, 5]"
            />
            <StatCard
              title="仅 hint"
              :value="86"
              hint="未传 change 时只显示 hint"
              tone="amber"
              icon="activity"
              :series="[60, 64, 68, 70, 76, 80, 82, 86]"
            />
            <StatCard
              title="默认 series"
              :value="0"
              hint="省略 series 时以 0 序列兜底"
              tone="green"
              icon="users"
            />
          </div>
        </div>
      </ExampleBlock>

      <ExampleBlock
        id="example-audit-log-panel"
        title="AuditLogPanel"
        path="components/console/AuditLogPanel.vue"
        wide
        plain
        description="只读审计日志面板：按事件与用户（操作者或目标 ID）筛选、倒序游标分页与加载更多；mock 每页限制 4 条以展示分页。"
      >
        <AuditLogPanel :key="`example-audit-${scenario}`" />
      </ExampleBlock>

      <ExampleBlock
        id="example-mail-panel"
        title="MailPanel"
        path="components/console/MailPanel.vue"
        wide
        plain
        description="邮件通道设置面板：SMTP / 服务商 API 表单切换、密钥已保存占位提示、保存设置与发送测试邮件。"
      >
        <MailPanel :key="`example-mail-${scenario}`" />
      </ExampleBlock>

      <ExampleBlock
        id="example-oauth-panel"
        title="OAuthPanel"
        path="components/console/OAuthPanel.vue"
        wide
        plain
        description="第三方登录配置面板：Microsoft 客户端 ID、只写不回显的客户端密钥、租户范围、回调地址与允许租户白名单。"
      >
        <OAuthPanel :key="`example-oauth-${scenario}`" />
      </ExampleBlock>

      <ExampleBlock
        id="example-post-moderation-panel"
        title="PostModerationPanel"
        path="components/console/PostModerationPanel.vue"
        wide
        plain
        description="帖子管理面板：状态分段筛选、板块 / 作者筛选、置顶 / 精华 / 锁定 / 隐藏 / 恢复 / 删除等操作与空态。"
      >
        <PostModerationPanel :key="`example-moderation-${scenario}`" />
      </ExampleBlock>

      <ExampleBlock
        id="example-post-category-panel"
        title="PostCategoryPanel"
        path="components/console/PostCategoryPanel.vue"
        wide
        plain
        description="帖子板块面板：创建板块、行内编辑、启用 / 停用切换与板块表格；包含启用与停用板块示例。"
      >
        <PostCategoryPanel :key="`example-categories-${scenario}`" />
      </ExampleBlock>
    </section>
  </div>
</template>

<style scoped>
.example-view {
  display: flex;
  flex-direction: column;
  gap: 20px;
}

.example-view code {
  padding: 1px 6px;
  border-radius: 6px;
  background: var(--muted-10);
  font-size: 0.92em;
}

.example-hero {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 20px 22px;
  border: 1px solid var(--border);
  border-radius: 16px;
  background: var(--surface);
  box-shadow: var(--shadow);
  backdrop-filter: blur(14px);
}

/* ------------------------------ 目录 ------------------------------ */

.example-toc {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 14px 16px;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: var(--surface);
  box-shadow: var(--shadow);
  backdrop-filter: blur(14px);
}

.example-toc__group {
  display: flex;
  align-items: flex-start;
  gap: 10px;
}

.example-toc__title {
  flex: 0 0 64px;
  padding-top: 4px;
  color: var(--text-muted);
  font-size: 12px;
  font-weight: 600;
}

.example-toc__links {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.example-toc__link {
  padding: 4px 9px;
  border-radius: 999px;
  background: var(--muted-10);
  color: var(--text);
  font-size: 12px;
  text-decoration: none;
  transition: background-color 0.2s ease, color 0.2s ease;
}

.example-toc__link:hover {
  background: var(--accent-10);
  color: var(--accent);
}

/* ------------------------------ 分组与网格 ------------------------------ */

.example-group {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.example-group__head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: 6px 12px;
  padding: 6px 2px 0;
}

.example-group__head h2 {
  color: var(--text);
  font-size: 20px;
  font-weight: 700;
}

.example-group__head span {
  color: var(--text-muted);
  font-size: 12px;
}

.example-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 16px;
}

/* 控制台分组顶部有吸顶场景工具条，锚点滚动时留出工具条高度。 */
.example-group--console .example-block {
  scroll-margin-top: 168px;
}

/* ------------------------------ 变体展示 ------------------------------ */

.variant-stack {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.variant-row {
  display: flex;
  flex-direction: column;
  gap: 7px;
  min-width: 0;
}

.variant-label {
  color: var(--text-muted);
  font-size: 11px;
  font-weight: 600;
  letter-spacing: 0.02em;
}

.variant-demo {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
}

.variant-demo--plain {
  padding: 12px 14px;
  border: 1px dashed var(--border);
  border-radius: 12px;
  background: rgba(148, 163, 184, 0.04);
}

.variant-demo--stack {
  flex-direction: column;
  align-items: stretch;
}

.demo-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
}

.demo-note {
  margin: 0;
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.6;
}

.demo-inline-badge {
  display: inline-flex;
  align-items: center;
  gap: 6px;
}

/* ------------------------------ Card ------------------------------ */

.demo-three-col {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 14px;
}

.demo-three-col :deep(.u-card) {
  height: 100%;
}

.demo-card-head {
  display: flex;
  align-items: center;
  gap: 10px;
}

.demo-card-head__icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  flex: 0 0 36px;
  border-radius: 10px;
  background: var(--accent-10);
  font-size: 18px;
}

.demo-card-head h3 {
  color: var(--text);
  font-size: 15px;
  font-weight: 600;
}

.demo-card-head p {
  color: var(--text-muted);
  font-size: 11px;
}

/* -------------------------- UFloatingMenu -------------------------- */

.demo-floating-stage {
  position: relative;
  min-height: 390px;
  overflow: hidden;
  border: 1px dashed var(--border);
  border-radius: 14px;
  background:
    radial-gradient(circle at 18% 18%, var(--accent-10), transparent 55%),
    rgba(148, 163, 184, 0.04);
}

.demo-floating-stage__hint {
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-width: 240px;
  padding: 16px 18px;
}

.demo-floating-stage__hint strong {
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
}

.demo-floating-stage__hint span {
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.6;
}

/* ---------------------------- UShareInvite ---------------------------- */

.demo-share-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px 14px;
}

/* ------------------------------ UField ------------------------------ */

.demo-field-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px;
}

.demo-field-wide {
  grid-column: 1 / -1;
}

/* ------------------- UDescriptions / UDivider / UInput ------------------- */

.demo-desc-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px;
}

.demo-desc-card {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface-strong);
}

.demo-desc-card--wide {
  grid-column: 1 / -1;
}

.demo-divider-stack {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.demo-divider-stack :deep(.u-divider) {
  margin: 2px 0;
}

.demo-input-grow {
  width: min(280px, 100%);
}

.demo-input-suffix {
  padding: 2px 6px;
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--accent);
  font: inherit;
  font-size: 12px;
  cursor: pointer;
}

.demo-input-suffix:hover {
  background: var(--accent-10);
}

/* ------------------------------ UChart ------------------------------ */

.demo-chart-grid {
  display: grid;
  grid-template-columns: minmax(0, 1.45fr) minmax(0, 1fr);
  gap: 14px;
}

.demo-chart-card {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
  padding: 14px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface-strong);
}

.demo-chart-head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: 4px 10px;
}

.demo-chart-head h4 {
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
}

.demo-chart-head span {
  color: var(--text-muted);
  font-size: 11px;
}

.demo-chart-legend {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 14px;
  margin: 0;
  padding: 0;
  list-style: none;
  color: var(--text-muted);
  font-size: 12px;
}

.demo-chart-legend li {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.demo-chart-legend strong {
  color: var(--text);
  font-weight: 600;
}

.demo-chart-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
}

.demo-chart-name {
  color: var(--text);
}

/* ------------------------------ 布局 ------------------------------ */

.demo-bar-frame {
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: var(--page-bg);
}

.demo-bar-frame :deep(.bar) {
  position: static;
}

/* ------------------------------ 帖子 ------------------------------ */

.demo-post-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 16px;
}

.demo-post-case {
  display: flex;
  flex-direction: column;
  gap: 7px;
  min-width: 0;
}

.demo-post-case :deep(.post-card) {
  height: 100%;
}

.demo-markdown-shell {
  padding: 18px 20px;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: var(--surface-strong);
}

/* ------------------------------ 控制台 ------------------------------ */

.demo-console-toolbar {
  position: sticky;
  top: 76px;
  z-index: 12;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 10px 16px;
  padding: 12px 16px;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: var(--bar-bg);
  box-shadow: var(--shadow);
  backdrop-filter: blur(16px);
}

.demo-console-toolbar__text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.demo-console-toolbar__text strong {
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
}

.demo-console-toolbar__text span {
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.5;
}

.demo-variant-panel {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
}

.demo-variant-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  color: var(--text-muted);
  font-size: 12px;
}

.demo-variant-head strong {
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
}

.demo-dashboard-frame {
  padding: 14px;
  border: 1px dashed var(--border);
  border-radius: 16px;
  background: rgba(148, 163, 184, 0.04);
}

.demo-event-line {
  margin: 0;
  color: var(--text-muted);
  font-size: 11px;
}

.demo-stat-stack {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.demo-stat-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 12px;
}

/* ------------------------------ 响应式 ------------------------------ */

@media (max-width: 920px) {
  .example-grid {
    grid-template-columns: 1fr;
  }

  .demo-chart-grid {
    grid-template-columns: 1fr;
  }

  .example-group--console .example-block {
    scroll-margin-top: 190px;
  }
}

@media (max-width: 760px) {
  .demo-three-col,
  .demo-post-grid,
  .demo-desc-grid {
    grid-template-columns: 1fr;
  }

  .demo-desc-card--wide {
    grid-column: auto;
  }

  .demo-stat-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

@media (max-width: 560px) {
  .example-toc__group {
    flex-direction: column;
    gap: 4px;
  }

  .example-toc__title {
    flex: none;
    padding-top: 0;
  }

  .demo-field-grid {
    grid-template-columns: 1fr;
  }

  .demo-field-wide {
    grid-column: auto;
  }

  .demo-stat-grid {
    grid-template-columns: 1fr;
  }

  .demo-console-toolbar {
    top: 68px;
  }

  .example-group--console .example-block {
    scroll-margin-top: 210px;
  }
}
</style>
