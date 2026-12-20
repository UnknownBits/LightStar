<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import PageHeader from '@/components/ui/PageHeader.vue'
import UAlert from '@/components/ui/UAlert.vue'
import Card from '@/components/ui/Card.vue'
import UButton from '@/components/ui/UButton.vue'
import ULink from '@/components/ui/ULink.vue'
import ULoading from '@/components/ui/ULoading.vue'
import { ApiError, api, type UserProfile } from '@/api'
import { useAuthStore } from '@/stores/auth'

const route = useRoute()
const auth = useAuthStore()

const profile = ref<UserProfile | null>(null)
const error = ref('')
const loading = ref(false)

/** `/user` 看自己，`/user/:uid` 看指定用户。 */
const uid = computed(() => {
  const raw = route.params.uid
  return Array.isArray(raw) ? raw[0] : raw || auth.user?.id || ''
})
const isSelf = computed(() => !uid.value || uid.value === auth.user?.id)

function formatDate(value?: string | null) {
  return value ? new Date(value).toLocaleString() : '—'
}

function avatarOf(name?: string | null) {
  return (name || 'U').slice(0, 1).toUpperCase()
}

async function load() {
  if (!uid.value) {
    error.value = '请先登录后再访问用户主页'
    return
  }
  error.value = ''
  loading.value = true
  try {
    profile.value = await api.userProfile(uid.value)
  } catch (err) {
    profile.value = null
    error.value = err instanceof ApiError ? err.message : '加载用户资料失败'
  } finally {
    loading.value = false
  }
}

watch(uid, () => void load(), { immediate: true })
</script>

<template>
  <div class="profile-page">
    <PageHeader title="用户主页">
      <template #description>
        {{ isSelf ? '这是你的公开名片，只有你能看到完整统计信息。' : '查看 LightStar 社区成员的资料。' }}
      </template>
      <template #actions>
        <UButton v-if="isSelf" size="small" outline @click="auth.loadMe()">刷新统计</UButton>
        <ULink :to="isSelf ? '/posts/mine' : `/posts?author=${uid}`">
          {{ isSelf ? '我的帖子 →' : 'TA 的帖子 →' }}
        </ULink>
        <ULink v-if="isSelf" to="/account">编辑资料 →</ULink>
        <ULink to="/console">返回控制台 →</ULink>
      </template>
    </PageHeader>

    <UAlert v-if="error" variant="error">{{ error }}</UAlert>

    <div v-if="profile" class="profile-grid">
      <Card class="profile-card">
        <template #head>
          <span class="profile-card__avatar" aria-hidden="true">{{ avatarOf(profile.display_name) }}</span>
          <div>
            <h2>{{ profile.display_name }}</h2>
            <small>社区成员</small>
          </div>
        </template>
        <dl class="profile-meta">
          <div>
            <dt>加入时间</dt>
            <dd>{{ formatDate(profile.created_at) }}</dd>
          </div>
          <div>
            <dt>最近登录</dt>
            <dd>{{ formatDate(profile.last_login_at) }}</dd>
          </div>
          <div>
            <dt>用户 ID</dt>
            <dd class="profile-meta__id" :title="profile.id">{{ profile.id }}</dd>
          </div>
        </dl>
      </Card>

      <Card v-if="isSelf" title="我的数据" icon="📊">
        <div class="stats">
          <div class="stat">
            <span>笔记</span>
            <strong>{{ auth.stats.notes }}</strong>
          </div>
          <div class="stat">
            <span>置顶笔记</span>
            <strong>{{ auth.stats.pinned }}</strong>
          </div>
          <div class="stat">
            <span>通行密钥</span>
            <strong>{{ auth.stats.passkeys }}</strong>
          </div>
        </div>
        <template #footer>
          <ULink to="/account">前往账户设置管理通行密钥 →</ULink>
        </template>
      </Card>

      <Card v-else title="关于此页面" icon="ℹ️">
        出于隐私考虑，其他用户的笔记、通行密钥和邮箱不会展示在这里。
      </Card>
    </div>

    <ULoading v-else-if="loading" text="正在加载用户资料…" />
  </div>
</template>

<style scoped>
.profile-page {
  display: flex;
  flex-direction: column;
  gap: 16px;
  max-width: 960px;
  margin: 0 auto;
}

.profile-grid { display: grid; grid-template-columns: minmax(0, 1.3fr) minmax(260px, 1fr); gap: 16px; }
.profile-card__avatar {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 48px;
  height: 48px;
  border-radius: 14px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 22px;
  font-weight: 700;
}
.profile-card h2 { font-size: 20px; }
.profile-card small { color: var(--text-muted); font-size: 12px; }

.profile-meta { display: flex; flex-direction: column; gap: 12px; }
.profile-meta > div { display: flex; justify-content: space-between; gap: 16px; font-size: 13px; }
.profile-meta dt { color: var(--text-muted); }
.profile-meta dd { color: var(--text); font-weight: 600; text-align: right; }
.profile-meta__id { max-width: 60%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; }

.stats { display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; }
.stat { display: flex; flex-direction: column; gap: 4px; padding: 12px; border: 1px solid var(--border); border-radius: 10px; }
.stat span { color: var(--text-muted); font-size: 12px; }
.stat strong { color: var(--text); font-size: 22px; }

@media (max-width: 760px) {
  .profile-grid { grid-template-columns: 1fr; }
  .stats { grid-template-columns: 1fr; }
}
</style>
