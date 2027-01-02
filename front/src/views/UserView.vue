<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageHeader from '@/components/ui/PageHeader.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UBadge from '@/components/ui/UBadge.vue'
import Card from '@/components/ui/Card.vue'
import UButton from '@/components/ui/UButton.vue'
import UEmptyState from '@/components/ui/UEmptyState.vue'
import ULink from '@/components/ui/ULink.vue'
import ULoading from '@/components/ui/ULoading.vue'
import UStatusPicker from '@/components/ui/UStatusPicker.vue'
import UserRelationshipBar from '@/components/friends/UserRelationshipBar.vue'
import PostCard from '@/components/posts/PostCard.vue'
import { ApiError, api, type PostSummary, type UserProfile } from '@/api'
import { useAuthStore } from '@/stores/auth'
import { accountStatusLabel, accountStatusTone } from '@/utils/account-status'
import { STATUS_PICKER_LABELS, STATUS_PICKER_STATUSES } from '@/utils/status-picker-motion'
import type { StatusPickerStatus } from '@/utils/ui'

const ROLE_LABELS: Record<string, string> = {
  user: '社区成员',
  moderator: '版主',
  admin: '管理员',
  super: '超级管理员',
}

const STATUS_DETAILS: Record<StatusPickerStatus, string> = {
  online: '当前在线，欢迎随时交流。',
  focus: '专注中，消息可能回复得慢一些。',
  dnd: '暂时请勿打扰，稍后会处理消息。',
}

const STATUS_STORAGE_PREFIX = 'lightstar:user-status:'
const POST_PREVIEW_LIMIT = 4
const POST_FETCH_LIMIT = 50

const route = useRoute()
const router = useRouter()
const auth = useAuthStore()

const profile = ref<UserProfile | null>(null)
const profileError = ref('')
const profileLoading = ref(false)

const posts = ref<PostSummary[]>([])
const postsNextCursor = ref<string | null>(null)
const postsError = ref('')
const postsLoading = ref(false)

const refreshing = ref(false)
const status = ref<StatusPickerStatus>('online')
const statusHint = ref('')
const idCopied = ref(false)

let requestSeq = 0
let statusHintTimer: ReturnType<typeof setTimeout> | undefined
let copiedTimer: ReturnType<typeof setTimeout> | undefined

/** `/user` 看自己，`/user/:uid` 看指定用户。 */
const uid = computed(() => {
  const raw = route.params.uid
  return Array.isArray(raw) ? raw[0] : raw || auth.user?.id || ''
})
const isSelf = computed(() => !uid.value || uid.value === auth.user?.id)

const pageTitle = computed(() => (isSelf.value ? '个人主页' : '用户主页'))
const pageDescription = computed(() =>
  isSelf.value
    ? '这是你的公开名片，展示公开资料、在线状态与最近发布的帖子。'
    : '查看 LightStar 社区成员的公开资料与最新帖子。',
)

const displayName = computed(() => profile.value?.display_name?.trim() || '社区成员')
const roleLabel = computed(() => {
  if (!isSelf.value) return '社区成员'
  return ROLE_LABELS[auth.user?.role ?? 'user'] ?? '社区成员'
})
const accountStatus = computed(() => (isSelf.value ? (auth.user?.status ?? null) : null))

const postsRoute = computed(() =>
  isSelf.value ? '/posts/mine' : { path: '/posts', query: { author: uid.value } },
)
const previewPosts = computed(() => posts.value.slice(0, POST_PREVIEW_LIMIT))

const postCountLabel = computed(() => {
  if (postsLoading.value) return '…'
  if (postsError.value) return '—'
  return postsNextCursor.value ? `${posts.value.length}+` : String(posts.value.length)
})

const postsSubtitle = computed(() => {
  if (postsLoading.value) return '正在读取公开帖子…'
  if (postsError.value) return '帖子列表暂时无法加载'
  if (!posts.value.length) return '暂无公开帖子'
  if (postsNextCursor.value) {
    return `展示最新 ${previewPosts.value.length} 篇 · 共 ${posts.value.length}+ 篇`
  }
  return `共 ${posts.value.length} 篇公开帖子`
})

const emptyPostsText = computed(() =>
  isSelf.value
    ? '你还没有公开帖子，发布一篇和大家打个招呼吧。'
    : 'TA 还没有公开帖子。',
)

const joinedDays = computed(() => {
  const created = profile.value?.created_at
  if (!created) return null
  const time = new Date(created).getTime()
  if (Number.isNaN(time)) return null
  return Math.max(0, Math.floor((Date.now() - time) / 86_400_000))
})

const metrics = computed(() => {
  const current = profile.value
  const items = [
    {
      key: 'posts',
      icon: '📝',
      value: postCountLabel.value,
      label: '公开帖子',
      hint: postsNextCursor.value
        ? `共 ${posts.value.length}+ 篇，展示最新 ${previewPosts.value.length} 篇`
        : '社区可见的已发布帖子',
    },
    {
      key: 'joined',
      icon: '🌱',
      value: joinedDays.value === null ? '—' : String(joinedDays.value),
      label: '加入天数',
      hint: current?.created_at ? `${formatDateOnly(current.created_at)} 加入` : '暂无加入记录',
    },
    {
      key: 'active',
      icon: '🕒',
      value: formatRelative(current?.last_login_at),
      label: '最近登录',
      hint: current?.last_login_at ? formatDateTime(current.last_login_at) : '暂无登录记录',
    },
  ]
  return items
})

const infoItems = computed(() => {
  const current = profile.value
  if (!current) return []
  const items = [
    { key: 'id', label: '用户 ID', value: current.id, mono: true },
    { key: 'created', label: '加入时间', value: formatDateTime(current.created_at), mono: false },
    { key: 'login', label: '最近登录', value: formatDateTime(current.last_login_at), mono: false },
  ]
  if (isSelf.value) {
    items.push({
      key: 'status',
      label: '账户状态',
      value: accountStatusLabel(auth.user?.status),
      mono: false,
    })
  }
  return items
})

function formatDateTime(value?: string | null) {
  if (!value) return '—'
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return '—'
  return date.toLocaleString('zh-CN', { hour12: false })
}

function formatDateOnly(value?: string | null) {
  if (!value) return '—'
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return '—'
  return date.toLocaleDateString('zh-CN', { year: 'numeric', month: 'long', day: 'numeric' })
}

function formatRelative(value?: string | null) {
  if (!value) return '—'
  const date = new Date(value)
  const time = date.getTime()
  if (Number.isNaN(time)) return '—'
  const diff = Date.now() - time
  const minute = 60_000
  const hour = 60 * minute
  const day = 24 * hour
  if (diff < minute) return '刚刚'
  if (diff < hour) return `${Math.floor(diff / minute)} 分钟前`
  if (diff < day) return `${Math.floor(diff / hour)} 小时前`
  if (diff < 30 * day) return `${Math.floor(diff / day)} 天前`
  return date.toLocaleDateString('zh-CN')
}

function readStoredStatus(id: string): StatusPickerStatus {
  try {
    const raw = window.localStorage.getItem(`${STATUS_STORAGE_PREFIX}${id}`)
    if (raw && (STATUS_PICKER_STATUSES as readonly string[]).includes(raw)) {
      return raw as StatusPickerStatus
    }
  } catch {
    /* localStorage 不可用时回退默认状态 */
  }
  return 'online'
}

function onStatusChange(next: StatusPickerStatus) {
  status.value = next
  if (isSelf.value && uid.value) {
    try {
      window.localStorage.setItem(`${STATUS_STORAGE_PREFIX}${uid.value}`, next)
    } catch {
      /* 忽略隐私模式下的写入失败 */
    }
  }
  statusHint.value = `在线状态已更新为「${STATUS_PICKER_LABELS[next]}」`
  if (statusHintTimer) clearTimeout(statusHintTimer)
  statusHintTimer = setTimeout(() => {
    statusHint.value = ''
    statusHintTimer = undefined
  }, 2600)
}

async function copyUserId() {
  const id = profile.value?.id
  if (!id || !navigator.clipboard) return
  try {
    await navigator.clipboard.writeText(id)
    idCopied.value = true
    if (copiedTimer) clearTimeout(copiedTimer)
    copiedTimer = setTimeout(() => {
      idCopied.value = false
      copiedTimer = undefined
    }, 1800)
  } catch {
    /* 浏览器拒绝剪贴板权限时保持原按钮文案 */
  }
}

async function loadPostsFor(id: string, seq: number) {
  postsLoading.value = true
  postsError.value = ''
  try {
    const data = await api.listPosts({ author: id, limit: POST_FETCH_LIMIT, sort: 'latest' })
    if (seq !== requestSeq) return
    posts.value = data.posts
    postsNextCursor.value = data.next_cursor
  } catch (err) {
    if (seq !== requestSeq) return
    posts.value = []
    postsNextCursor.value = null
    postsError.value = err instanceof ApiError ? err.message : '加载帖子失败'
  } finally {
    if (seq === requestSeq) postsLoading.value = false
  }
}

async function loadPage() {
  const id = uid.value
  const seq = ++requestSeq
  statusHint.value = ''
  idCopied.value = false

  if (!id) {
    profile.value = null
    profileError.value = '请先登录后再访问用户主页'
    posts.value = []
    postsNextCursor.value = null
    profileLoading.value = false
    postsLoading.value = false
    return
  }

  profileLoading.value = true
  postsLoading.value = true
  profileError.value = ''
  postsError.value = ''
  status.value = isSelf.value ? readStoredStatus(id) : 'online'

  const profileTask = api.userProfile(id).then(
    (data) => {
      if (seq !== requestSeq) return
      profile.value = data
    },
    (err: unknown) => {
      if (seq !== requestSeq) return
      profile.value = null
      profileError.value = err instanceof ApiError ? err.message : '加载用户资料失败'
    },
  )
  await Promise.all([profileTask, loadPostsFor(id, seq)])
  if (seq !== requestSeq) return
  profileLoading.value = false
}

async function retryPosts() {
  if (!uid.value || postsLoading.value) return
  await loadPostsFor(uid.value, requestSeq)
}

async function refresh() {
  if (refreshing.value || profileLoading.value) return
  refreshing.value = true
  try {
    if (isSelf.value && auth.isAuthenticated) {
      try {
        await auth.loadMe()
      } catch {
        /* 账户统计刷新失败不阻塞页面重载 */
      }
    }
    await loadPage()
  } finally {
    refreshing.value = false
  }
}

watch(
  uid,
  () => {
    profile.value = null
    posts.value = []
    postsNextCursor.value = null
    void loadPage()
  },
  { immediate: true },
)

onBeforeUnmount(() => {
  requestSeq += 1
  if (statusHintTimer) clearTimeout(statusHintTimer)
  if (copiedTimer) clearTimeout(copiedTimer)
})
</script>

<template>
  <div class="user-page">
    <PageHeader :title="pageTitle">
      <template #description>{{ pageDescription }}</template>
      <template #actions>
        <UButton outline :loading="refreshing" @click="refresh">刷新数据</UButton>
        <UButton v-if="auth.canManage" outline @click="router.push('/console')">
          管理控制台
        </UButton>
      </template>
    </PageHeader>

    <UAlert v-if="profileError" variant="error">
      <span>{{ profileError }}</span>
      <template #action>
        <UButton outline :loading="profileLoading" @click="loadPage()">重试</UButton>
      </template>
    </UAlert>

    <div v-if="profileLoading && !profile" class="profile-skeleton" aria-hidden="true">
      <div class="skeleton skeleton--hero" />
      <div class="profile-metrics">
        <div v-for="n in 3" :key="n" class="skeleton skeleton--metric" />
      </div>
      <div class="profile-layout">
        <div class="skeleton skeleton--panel" />
        <div class="skeleton skeleton--side" />
      </div>
    </div>

    <template v-else-if="profile">
      <section class="profile-hero" aria-label="个人名片">
        <div class="profile-hero__cover" aria-hidden="true">
          <svg
            class="profile-hero__cover-art"
            viewBox="0 0 1200 200"
            preserveAspectRatio="xMidYMid slice"
            focusable="false"
          >
            <defs>
              <linearGradient id="up-hero-sky" x1="0" y1="0" x2="1" y2="1">
                <stop offset="0" stop-color="#081120" />
                <stop offset="0.52" stop-color="#10233d" />
                <stop offset="1" stop-color="#0b2b31" />
              </linearGradient>
              <radialGradient id="up-hero-glow" cx="0.72" cy="0.28" r="0.62">
                <stop offset="0" stop-color="#38bdf8" stop-opacity="0.48" />
                <stop offset="0.55" stop-color="#2dd4bf" stop-opacity="0.16" />
                <stop offset="1" stop-color="#2dd4bf" stop-opacity="0" />
              </radialGradient>
              <radialGradient id="up-hero-aurora" cx="0.14" cy="0.1" r="0.58">
                <stop offset="0" stop-color="#60a5fa" stop-opacity="0.36" />
                <stop offset="1" stop-color="#60a5fa" stop-opacity="0" />
              </radialGradient>
              <radialGradient id="up-hero-star-halo" cx="0.5" cy="0.5" r="0.5">
                <stop offset="0" stop-color="#7dd3fc" stop-opacity="0.5" />
                <stop offset="0.45" stop-color="#38bdf8" stop-opacity="0.16" />
                <stop offset="1" stop-color="#38bdf8" stop-opacity="0" />
              </radialGradient>
              <linearGradient id="up-hero-star" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0" stop-color="#ffffff" />
                <stop offset="1" stop-color="#7dd3fc" />
              </linearGradient>
              <linearGradient id="up-hero-horizon" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0" stop-color="#2dd4bf" stop-opacity="0" />
                <stop offset="0.65" stop-color="#2dd4bf" stop-opacity="0.12" />
                <stop offset="1" stop-color="#0b2b31" stop-opacity="0.24" />
              </linearGradient>
              <linearGradient id="up-hero-hill-far" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0" stop-color="#19425f" />
                <stop offset="1" stop-color="#0d2236" />
              </linearGradient>
              <linearGradient id="up-hero-hill-near" x1="0" y1="0" x2="0" y2="1">
                <stop offset="0" stop-color="#0f2a3f" />
                <stop offset="1" stop-color="#081522" />
              </linearGradient>
              <linearGradient id="up-hero-rim" x1="0" y1="0" x2="1" y2="0">
                <stop offset="0" stop-color="#38bdf8" stop-opacity="0.1" />
                <stop offset="0.5" stop-color="#5eead4" stop-opacity="0.6" />
                <stop offset="1" stop-color="#38bdf8" stop-opacity="0.1" />
              </linearGradient>
            </defs>

            <rect width="1200" height="200" fill="url(#up-hero-sky)" />
            <rect width="1200" height="200" fill="url(#up-hero-glow)" />
            <rect width="1200" height="200" fill="url(#up-hero-aurora)" />

            <g fill="#e0f2fe">
              <circle cx="54" cy="34" r="1.4" opacity="0.7" />
              <circle cx="118" cy="92" r="1.2" opacity="0.5" />
              <circle cx="176" cy="28" r="1.3" opacity="0.65" />
              <circle cx="236" cy="108" r="1.1" opacity="0.45" />
              <circle cx="304" cy="44" r="1.5" opacity="0.75" />
              <circle cx="368" cy="118" r="1.2" opacity="0.5" />
              <circle cx="412" cy="58" r="1.3" opacity="0.65" />
              <circle cx="468" cy="24" r="1.1" opacity="0.55" />
              <circle cx="548" cy="72" r="1.4" opacity="0.7" />
              <circle cx="608" cy="104" r="1.1" opacity="0.45" />
              <circle cx="652" cy="34" r="1.3" opacity="0.6" />
              <circle cx="708" cy="88" r="1.2" opacity="0.55" />
              <circle cx="760" cy="52" r="1.5" opacity="0.72" />
              <circle cx="800" cy="112" r="1.1" opacity="0.45" />
              <circle cx="958" cy="30" r="1.4" opacity="0.68" />
              <circle cx="1016" cy="78" r="1.2" opacity="0.5" />
              <circle cx="1086" cy="44" r="1.4" opacity="0.68" />
              <circle cx="1138" cy="104" r="1.2" opacity="0.48" />
              <circle cx="1178" cy="54" r="1.3" opacity="0.6" />
              <circle cx="330" cy="86" r="1" opacity="0.4" />
              <circle cx="590" cy="132" r="1" opacity="0.38" />
              <circle cx="930" cy="122" r="1.1" opacity="0.42" />
            </g>

            <g fill="none" stroke="#93c5fd" stroke-width="1" stroke-opacity="0.26">
              <path d="M104 70 L158 44 L210 66 L266 38" />
              <path d="M332 106 L382 82 L434 104" />
              <path d="M520 46 L566 28 L614 52 L660 34" />
              <path d="M1024 54 L1072 36 L1124 58" />
            </g>

            <g fill="#f0f9ff" class="profile-hero__twinkle">
              <circle cx="158" cy="44" r="2.1" />
              <circle cx="266" cy="38" r="1.8" />
              <circle cx="566" cy="28" r="2" />
              <circle cx="1072" cy="36" r="1.9" />
              <circle cx="760" cy="52" r="1.7" />
            </g>

            <circle cx="886" cy="64" r="118" fill="url(#up-hero-star-halo)" />
            <g class="profile-hero__star">
              <path
                d="M886 12 C893 45 907 59 940 66 C907 73 893 87 886 120 C879 87 865 73 832 66 C865 59 879 45 886 12Z"
                fill="url(#up-hero-star)"
              />
              <path
                d="M886 38 C890 56 898 64 916 67 C898 70 890 78 886 96 C882 78 874 70 856 67 C874 64 882 56 886 38Z"
                fill="#0b1b2e"
                opacity="0.38"
              />
            </g>
            <g fill="#bae6fd">
              <path
                d="M754 40 C757 50 761 54 771 57 C761 60 757 64 754 74 C751 64 747 60 737 57 C747 54 751 50 754 40Z"
                opacity="0.8"
              />
              <path
                d="M1008 88 C1010 95 1013 98 1020 100 C1013 102 1010 105 1008 112 C1006 105 1003 102 996 100 C1003 98 1006 95 1008 88Z"
                opacity="0.55"
              />
              <circle cx="972" cy="70" r="1.5" opacity="0.6" />
              <circle cx="812" cy="98" r="1.2" opacity="0.5" />
            </g>

            <rect y="146" width="1200" height="54" fill="url(#up-hero-horizon)" />

            <path
              d="M0 182 H70 V168 H132 V158 H196 V170 H258 V150 H326 V164 H392 V174 H458 V156 H526 V168 H594 V146 H662 V162 H728 V172 H798 V154 H870 V166 H938 V152 H1006 V166 H1076 V158 H1140 V170 H1200 V200 H0 Z"
              fill="url(#up-hero-hill-far)"
              opacity="0.92"
            />
            <path
              d="M0 190 H58 V176 H118 V184 H184 V170 H246 V188 H314 V180 H382 V192 H452 V182 H524 V194 H596 V178 H668 V190 H742 V182 H814 V194 H890 V180 H962 V190 H1038 V184 H1112 V192 H1200 V200 H0 Z"
              fill="url(#up-hero-hill-near)"
            />
            <path
              d="M0 190 H58 V176 H118 V184 H184 V170 H246 V188 H314 V180 H382 V192 H452 V182 H524 V194 H596 V178 H668 V190 H742 V182 H814 V194 H890 V180 H962 V190 H1038 V184 H1112 V192 H1200"
              fill="none"
              stroke="url(#up-hero-rim)"
              stroke-width="1.2"
            />
          </svg>
          <span class="profile-hero__cover-grid" />
          <span class="profile-hero__cover-mark">
            <i class="profile-hero__cover-dot" />
            LIGHTSTAR · MEMBER
          </span>
        </div>

        <div class="profile-hero__body">
          <div class="profile-hero__visual">
            <span class="profile-hero__halo" aria-hidden="true" />
            <UStatusPicker
              v-model:status="status"
              :height="244"
              @status-change="onStatusChange"
            />
          </div>

          <div class="profile-hero__main">
            <div class="profile-hero__eyebrow">
              <span class="profile-hero__eyebrow-dot" aria-hidden="true" />
              {{ isSelf ? '个人名片' : '社区成员' }}
            </div>
            <div class="profile-hero__title-row">
              <h2>{{ displayName }}</h2>
              <UBadge :tone="isSelf ? 'accent' : 'neutral'">{{ roleLabel }}</UBadge>
              <UBadge
                v-if="accountStatus && accountStatus !== 'active'"
                :tone="accountStatusTone(accountStatus)"
              >
                {{ accountStatusLabel(accountStatus) }}
              </UBadge>
            </div>

            <div class="profile-hero__presence">
              <span class="presence" :class="`presence--${status}`">
                <i class="presence__dot" aria-hidden="true" />
                {{ STATUS_PICKER_LABELS[status] }}
              </span>
              <span class="profile-hero__status">{{ STATUS_DETAILS[status] }}</span>
            </div>

            <div class="profile-hero__meta">
              <span v-if="profile.created_at" class="profile-chip">
                加入于 {{ formatDateOnly(profile.created_at) }}
              </span>
              <span
                class="profile-chip"
                :title="profile.last_login_at ? formatDateTime(profile.last_login_at) : undefined"
              >
                最近登录 {{ formatRelative(profile.last_login_at) }}
              </span>
            </div>

            <p
              v-if="isSelf"
              class="profile-hero__hint"
              :class="{ 'profile-hero__hint--active': Boolean(statusHint) }"
              role="status"
              aria-live="polite"
            >
              {{ statusHint || '点击头像右上角状态圆点切换状态，仅保存在当前浏览器。' }}
            </p>

            <div class="profile-hero__actions">
              <template v-if="isSelf">
                <UButton @click="router.push('/posts/mine')">我的帖子</UButton>
                <UButton v-if="auth.can('post:create')" outline @click="router.push('/posts/new')">
                  发布帖子
                </UButton>
                <UButton outline @click="router.push('/account')">编辑资料</UButton>
              </template>
              <template v-else>
                <UButton @click="router.push({ path: '/posts', query: { author: uid } })">
                  TA 的帖子
                </UButton>
                <UButton outline @click="router.push('/posts')">返回社区</UButton>
              </template>
            </div>
          </div>
        </div>
      </section>

      <section v-if="profile" class="profile-social" aria-label="社交关系">
        <UserRelationshipBar
          :target-id="uid || ''"
          :target-name="profile.display_name"
          :followers-count="profile.followers_count ?? 0"
          :following-count="profile.following_count ?? 0"
          :is-self="isSelf"
          @changed="refresh"
        />
      </section>

      <section class="profile-metrics" aria-label="个人数据">
        <article v-for="metric in metrics" :key="metric.key" class="metric">
          <span class="metric__icon" aria-hidden="true">{{ metric.icon }}</span>
          <div class="metric__body">
            <span class="metric__label">{{ metric.label }}</span>
            <strong class="metric__value">{{ metric.value }}</strong>
            <span class="metric__hint" :title="metric.hint">{{ metric.hint }}</span>
          </div>
        </article>
      </section>

      <div class="profile-layout">
        <div class="profile-main">
          <Card class="posts-panel">
            <template #head>
              <div class="panel-head">
                <div class="panel-head__title">
                  <span class="panel-head__icon" aria-hidden="true">📝</span>
                  <div>
                    <h3>{{ isSelf ? '最近发布' : 'TA 的公开帖子' }}</h3>
                    <p>{{ postsSubtitle }}</p>
                  </div>
                </div>
                <ULink v-if="posts.length" :to="postsRoute">
                  {{ isSelf ? '管理全部帖子 →' : '查看全部 →' }}
                </ULink>
              </div>
            </template>

            <UAlert v-if="postsError" variant="error">
              <span>{{ postsError }}</span>
              <template #action>
                <UButton outline @click="retryPosts">重试</UButton>
              </template>
            </UAlert>
            <ULoading v-else-if="postsLoading" text="正在加载公开帖子…" />
            <div v-else-if="previewPosts.length" class="post-list">
              <PostCard v-for="post in previewPosts" :key="post.id" :post="post" />
            </div>
            <UEmptyState v-else :description="emptyPostsText">
              <template #action>
                <ULink v-if="isSelf" to="/posts/new">去发布第一篇 →</ULink>
                <ULink v-else :to="postsRoute">浏览社区全部帖子 →</ULink>
              </template>
            </UEmptyState>
          </Card>
        </div>

        <aside class="profile-side">
          <Card title="资料卡" icon="🪪">
            <dl class="info-list">
              <div v-for="item in infoItems" :key="item.key" class="info-row">
                <dt>{{ item.label }}</dt>
                <dd :class="{ 'info-row__mono': item.mono }">
                  <span class="info-row__value" :title="item.value">{{ item.value }}</span>
                  <button
                    v-if="item.key === 'id'"
                    type="button"
                    class="copy-btn"
                    :aria-label="idCopied ? '已复制用户 ID' : '复制用户 ID'"
                    @click="copyUserId"
                  >
                    {{ idCopied ? '已复制' : '复制' }}
                  </button>
                </dd>
              </div>
            </dl>
          </Card>

          <Card v-if="isSelf" title="我的数据" icon="📊">
            <div class="account-stats">
              <div class="account-stat">
                <strong>{{ auth.stats.notes }}</strong>
                <span>笔记</span>
              </div>
              <div class="account-stat">
                <strong>{{ auth.stats.pinned }}</strong>
                <span>置顶笔记</span>
              </div>
              <div class="account-stat">
                <strong>{{ auth.stats.passkeys }}</strong>
                <span>通行密钥</span>
              </div>
            </div>
            <template #footer>
              <ULink to="/account">前往账户设置管理通行密钥与数据 →</ULink>
            </template>
          </Card>

          <Card v-else title="隐私说明" icon="🔒">
            出于隐私考虑，其他用户的邮箱、通行密钥、账户设置与未公开帖子不会展示在这里。本页仅展示公开昵称、加入时间、最近登录、关注 / 粉丝数与已发布帖子。
          </Card>
        </aside>
      </div>
    </template>
  </div>
</template>

<style scoped>
.user-page {
  display: flex;
  flex-direction: column;
  gap: 18px;
  max-width: 1080px;
  margin: 0 auto;
}

/* ------------------------------ 加载骨架 ------------------------------ */

.profile-skeleton {
  display: flex;
  flex-direction: column;
  gap: 18px;
}

.skeleton {
  position: relative;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: 18px;
  background: var(--muted-10);
}

.skeleton::after {
  content: '';
  position: absolute;
  inset: 0;
  transform: translateX(-100%);
  background: linear-gradient(100deg, transparent 20%, rgba(255, 255, 255, 0.32) 50%, transparent 80%);
  animation: user-skeleton-shimmer 1.5s ease-in-out infinite;
}

.skeleton--hero {
  height: 272px;
  border-radius: 24px;
}

.skeleton--metric {
  height: 96px;
  border-radius: 16px;
}

.skeleton--panel {
  height: 340px;
  border-radius: 16px;
}

.skeleton--side {
  height: 260px;
  border-radius: 16px;
}

@keyframes user-skeleton-shimmer {
  to {
    transform: translateX(100%);
  }
}

/* ------------------------------ 个人名片 ------------------------------ */

.profile-hero {
  position: relative;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: 26px;
  background:
    linear-gradient(180deg, rgba(148, 163, 184, 0.05), transparent 190px),
    var(--surface);
  box-shadow: var(--shadow);
  backdrop-filter: blur(14px);
}

.profile-hero__cover {
  position: relative;
  height: 168px;
  overflow: hidden;
  background:
    radial-gradient(120% 190% at 8% -10%, rgba(48, 158, 242, 0.62), transparent 58%),
    radial-gradient(90% 170% at 92% -4%, rgba(45, 212, 191, 0.42), transparent 64%),
    linear-gradient(135deg, #0b1220 0%, #12243d 52%, #0c2b31 100%);
}

.profile-hero__cover::after {
  content: '';
  position: absolute;
  inset: 0;
  pointer-events: none;
  background: linear-gradient(to top, rgba(8, 13, 24, 0.45), transparent 58%);
}

.profile-hero__cover-art {
  position: absolute;
  inset: 0;
  display: block;
  width: 100%;
  height: 100%;
  pointer-events: none;
}

.profile-hero__twinkle {
  animation: hero-twinkle 4.5s ease-in-out infinite alternate;
}

.profile-hero__star {
  transform-box: fill-box;
  transform-origin: center;
  animation: hero-star-pulse 6s ease-in-out infinite alternate;
}

@keyframes hero-twinkle {
  from {
    opacity: 0.4;
  }
  to {
    opacity: 1;
  }
}

@keyframes hero-star-pulse {
  from {
    opacity: 0.88;
    transform: scale(0.97);
  }
  to {
    opacity: 1;
    transform: scale(1.03);
  }
}

.profile-hero__cover-grid {
  position: absolute;
  inset: 0;
  background-image:
    linear-gradient(rgba(255, 255, 255, 0.06) 1px, transparent 1px),
    linear-gradient(90deg, rgba(255, 255, 255, 0.06) 1px, transparent 1px);
  background-size: 36px 36px;
  opacity: 0.55;
  -webkit-mask-image: linear-gradient(to bottom, rgba(0, 0, 0, 0.9), transparent 82%);
  mask-image: linear-gradient(to bottom, rgba(0, 0, 0, 0.9), transparent 82%);
}

.profile-hero__cover-mark {
  position: absolute;
  top: 18px;
  right: 22px;
  z-index: 2;
  display: inline-flex;
  align-items: center;
  gap: 7px;
  padding: 6px 12px;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: 999px;
  background: rgba(8, 13, 24, 0.32);
  color: rgba(255, 255, 255, 0.86);
  font-size: 10px;
  font-weight: 700;
  letter-spacing: 0.16em;
  line-height: 1;
  text-shadow: 0 1px 6px rgba(15, 23, 42, 0.18);
  backdrop-filter: blur(10px);
}

.profile-hero__cover-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: #5eead4;
  box-shadow: 0 0 0 3px rgba(94, 234, 212, 0.18);
}

.profile-hero__body {
  position: relative;
  display: grid;
  grid-template-columns: minmax(220px, 290px) minmax(0, 1fr);
  align-items: center;
  gap: 8px 24px;
  padding: 18px 28px 26px;
}

/* UStatusPicker 舞台：透明融入名片背景，右侧留白给向右展开的玻璃气泡 */
.profile-hero__visual {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  min-width: 0;
  padding-right: 34px;
}

.profile-hero__halo {
  position: absolute;
  width: 236px;
  height: 236px;
  border-radius: 50%;
  background: radial-gradient(circle, rgba(48, 158, 242, 0.22), rgba(45, 212, 191, 0.12) 48%, transparent 70%);
  filter: blur(8px);
  pointer-events: none;
}

.profile-hero__visual :deep(.u-status-picker) {
  position: relative;
  overflow: visible;
  background-color: transparent;
}

.profile-hero__main {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 10px;
  min-width: 0;
  padding: 6px 0;
}

.profile-hero__eyebrow {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  color: var(--text-muted);
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.14em;
  line-height: 1.4;
}

.profile-hero__eyebrow-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-10);
}

.profile-hero__title-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 10px;
}

.profile-hero__title-row h2 {
  color: var(--text);
  font-size: 30px;
  font-weight: 700;
  line-height: 1.15;
  letter-spacing: -0.02em;
  overflow-wrap: anywhere;
}

.profile-hero__presence {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
}

.profile-hero__status {
  color: var(--text-muted);
  font-size: 13px;
  line-height: 1.5;
}

.profile-hero__meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  color: var(--text-muted);
  font-size: 12px;
}

.profile-chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 10px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: rgba(148, 163, 184, 0.08);
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.4;
  white-space: nowrap;
}

.profile-chip::before {
  content: '';
  flex: none;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--accent);
  opacity: 0.75;
}

.profile-hero__hint {
  margin: 0;
  max-width: 520px;
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.6;
  transition: color 0.2s ease;
}

.profile-hero__hint--active {
  color: var(--success);
  font-weight: 600;
}

.profile-hero__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  padding-top: 6px;
}

.presence {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  padding: 3px 11px 3px 10px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--surface-strong);
  color: var(--text);
  font-size: 12px;
  font-weight: 600;
  line-height: 1.7;
  box-shadow: 0 2px 8px rgba(15, 23, 42, 0.05);
}

.presence__dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--presence, #22d44a);
  box-shadow: 0 0 0 3px var(--presence-soft, rgba(34, 212, 74, 0.18));
}

.presence--online {
  --presence: #22d44a;
  --presence-soft: rgba(34, 212, 74, 0.18);
}

.presence--focus {
  --presence: #f7c508;
  --presence-soft: rgba(247, 197, 8, 0.22);
}

.presence--dnd {
  --presence: #f26f14;
  --presence-soft: rgba(242, 111, 20, 0.2);
}

/* ------------------------------ 社交关系栏 ------------------------------ */

.profile-social {
  padding: 14px 18px;
  border: 1px solid var(--border);
  border-radius: 16px;
  background: var(--surface);
  box-shadow: var(--shadow);
  backdrop-filter: blur(14px);
}

/* ------------------------------ 数据指标 ------------------------------ */

.profile-metrics {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
  gap: 14px;
}

.metric {
  display: flex;
  align-items: center;
  gap: 14px;
  min-width: 0;
  padding: 16px 18px;
  border: 1px solid var(--border);
  border-radius: 16px;
  background: var(--surface);
  box-shadow: var(--shadow);
  backdrop-filter: blur(14px);
  transition: transform 0.2s ease, box-shadow 0.2s ease;
}

.metric:hover {
  transform: translateY(-2px);
}

.metric__icon {
  display: inline-flex;
  flex: 0 0 42px;
  align-items: center;
  justify-content: center;
  width: 42px;
  height: 42px;
  border-radius: 12px;
  background: var(--accent-10);
  font-size: 20px;
}

.metric__body {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.metric__label {
  color: var(--text-muted);
  font-size: 12px;
}

.metric__value {
  color: var(--text);
  font-size: 22px;
  font-weight: 700;
  line-height: 1.25;
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.metric__hint {
  overflow: hidden;
  color: var(--text-muted);
  font-size: 11px;
  line-height: 1.5;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* ------------------------------ 主体布局 ------------------------------ */

.profile-layout {
  display: grid;
  grid-template-columns: minmax(0, 1.4fr) minmax(340px, 1fr);
  align-items: start;
  gap: 18px;
}

.profile-main,
.profile-side {
  display: flex;
  flex-direction: column;
  gap: 18px;
  min-width: 0;
}

.panel-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 10px 14px;
  width: 100%;
}

.panel-head__title {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.panel-head__icon {
  display: inline-flex;
  flex: 0 0 36px;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  border-radius: 10px;
  background: var(--accent-10);
  font-size: 18px;
}

.panel-head__title h3 {
  color: var(--text);
  font-size: 18px;
  font-weight: 700;
  line-height: 1.3;
}

.panel-head__title p {
  margin-top: 2px;
  color: var(--text-muted);
  font-size: 12px;
}

/* ------------------------------ 资料卡 ------------------------------ */

.info-list {
  display: flex;
  flex-direction: column;
  margin: 0;
  list-style: none;
}

.info-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 14px;
  padding: 9px 0;
  border-bottom: 1px dashed var(--border);
}

.info-row:first-child {
  padding-top: 0;
}

.info-row:last-child {
  padding-bottom: 0;
  border-bottom: 0;
}

.info-row dt {
  flex: 0 0 auto;
  color: var(--text-muted);
  font-size: 12px;
}

.info-row dd {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  min-width: 0;
  margin: 0;
  color: var(--text);
  font-size: 13px;
  text-align: right;
}

.info-row__value {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.info-row__mono .info-row__value {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
}

.copy-btn {
  flex: 0 0 auto;
  padding: 2px 9px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: transparent;
  color: var(--accent);
  font: inherit;
  font-size: 11px;
  font-weight: 600;
  line-height: 1.6;
  cursor: pointer;
  transition: background-color 0.2s ease, border-color 0.2s ease;
}

.copy-btn:hover {
  border-color: var(--accent-30);
  background: var(--accent-10);
}

.copy-btn:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

/* ------------------------------ 我的数据 ------------------------------ */

.account-stats {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}

.account-stat {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  padding: 12px 8px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface-strong);
}

.account-stat strong {
  color: var(--text);
  font-size: 22px;
  font-weight: 700;
  line-height: 1.2;
  font-variant-numeric: tabular-nums;
}

.account-stat span {
  color: var(--text-muted);
  font-size: 11px;
}

/* ------------------------------ 响应式 ------------------------------ */

@media (max-width: 1040px) {
  .profile-layout {
    grid-template-columns: 1fr;
  }
}

@media (max-width: 900px) {
  .profile-hero__body {
    grid-template-columns: 1fr;
    justify-items: center;
    gap: 2px;
    padding: 12px 18px 22px;
    text-align: center;
  }

  .profile-hero__visual {
    padding-right: 0;
  }

  .profile-hero__main {
    align-items: center;
    width: 100%;
    padding-top: 0;
  }

  .profile-hero__presence,
  .profile-hero__meta,
  .profile-hero__actions,
  .profile-hero__title-row {
    justify-content: center;
  }
}

@media (max-width: 760px) {
  .profile-metrics {
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
  }

  .metric {
    gap: 10px;
    padding: 13px 14px;
  }

  .metric__icon {
    flex-basis: 36px;
    width: 36px;
    height: 36px;
    font-size: 17px;
  }
}

@media (max-width: 520px) {
  .profile-hero__cover {
    height: 132px;
  }

  .profile-hero__cover-mark {
    top: 12px;
    right: 12px;
    padding: 5px 10px;
    font-size: 9px;
  }

  .profile-hero__title-row h2 {
    font-size: 24px;
  }

  .profile-chip {
    white-space: normal;
  }

  .profile-metrics {
    grid-template-columns: 1fr;
  }
}

@media (prefers-reduced-motion: reduce) {
  .profile-hero__twinkle,
  .profile-hero__star,
  .skeleton::after {
    animation: none;
  }

  .metric {
    transition: none;
  }
}
</style>
