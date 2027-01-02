<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import PageHeader from '@/components/ui/PageHeader.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UAvatar from '@/components/ui/UAvatar.vue'
import Card from '@/components/ui/Card.vue'
import UButton from '@/components/ui/UButton.vue'
import UDescriptions from '@/components/ui/UDescriptions.vue'
import ULink from '@/components/ui/ULink.vue'
import ULoading from '@/components/ui/ULoading.vue'
import UStatistic from '@/components/ui/UStatistic.vue'
import UserRelationshipBar from '@/components/friends/UserRelationshipBar.vue'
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

const profileMeta = computed(() => {
  const current = profile.value
  if (!current) return []
  return [
    { key: 'created', label: '加入时间', value: formatDate(current.created_at) },
    { key: 'last-login', label: '最近登录', value: formatDate(current.last_login_at) },
    { key: 'id', label: '用户 ID', value: current.id },
  ]
})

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
        <UButton v-if="isSelf" outline @click="auth.loadMe()">刷新统计</UButton>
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
          <UAvatar :name="profile.display_name" size="large" shape="square" />
          <div>
            <h2>{{ profile.display_name }}</h2>
            <small>社区成员</small>
          </div>
        </template>
        <UDescriptions :items="profileMeta">
          <template #value-id="{ item }">
            <span class="profile-meta__id" :title="String(item.value ?? '')">{{ item.value }}</span>
          </template>
        </UDescriptions>
      </Card>

      <Card v-if="isSelf" title="我的数据" icon="📊">
        <div class="stats">
          <UStatistic title="笔记" :value="auth.stats.notes" />
          <UStatistic title="置顶笔记" :value="auth.stats.pinned" />
          <UStatistic title="通行密钥" :value="auth.stats.passkeys" />
        </div>
        <template #footer>
          <ULink to="/account">前往账户设置管理通行密钥 →</ULink>
        </template>
      </Card>

      <Card v-else title="关于此页面" icon="ℹ️">
        出于隐私考虑，其他用户的笔记、通行密钥和邮箱不会展示在这里。
      </Card>
    </div>

    <section v-if="profile" class="profile-social">
      <UserRelationshipBar
        :target-id="uid || ''"
        :target-name="profile.display_name"
        :followers-count="profile.followers_count ?? 0"
        :following-count="profile.following_count ?? 0"
        :is-self="isSelf"
        @changed="load()"
      />
    </section>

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
.profile-card h2 { font-size: 20px; }
.profile-card small { color: var(--text-muted); font-size: 12px; }

.profile-meta__id {
  display: block;
  max-width: 220px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 12px;
}

.stats { display: grid; grid-template-columns: repeat(3, 1fr); gap: 10px; }

.profile-social {
  min-width: 0;
  padding: 14px 18px;
  border: 1px solid var(--border);
  border-radius: 16px;
  background: var(--surface);
  box-shadow: var(--shadow);
  backdrop-filter: blur(14px);
}

@media (max-width: 760px) {
  .profile-grid { grid-template-columns: 1fr; }
  .stats { grid-template-columns: 1fr; }
}
</style>
