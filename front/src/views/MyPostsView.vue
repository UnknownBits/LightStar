<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import PageHeader from '@/components/ui/PageHeader.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UButton from '@/components/ui/UButton.vue'
import UEmptyState from '@/components/ui/UEmptyState.vue'
import ULink from '@/components/ui/ULink.vue'
import ULoading from '@/components/ui/ULoading.vue'
import USegmented from '@/components/ui/USegmented.vue'
import PostCard from '@/components/posts/PostCard.vue'
import { ApiError, api, type PostSummary } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const router = useRouter()

type StatusFilter = 'all' | 'published' | 'hidden'

const posts = ref<PostSummary[]>([])
const nextCursor = ref<string | null>(null)
const loading = ref(true)
const loadingMore = ref(false)
const deletingId = ref('')
const error = ref('')
const notice = ref('')
const sort = ref<'latest' | 'active'>('latest')
const filter = ref<StatusFilter>('all')

const sortOptions: Array<{ value: 'latest' | 'active'; label: string }> = [
  { value: 'latest', label: '最新发布' },
  { value: 'active', label: '最近活跃' },
]
const filterOptions = computed<Array<{ value: StatusFilter; label: string }>>(() => [
  { value: 'all', label: `全部（${posts.value.length}）` },
  { value: 'published', label: '已发布' },
  { value: 'hidden', label: '已隐藏' },
])

const visiblePosts = computed(() =>
  filter.value === 'all'
    ? posts.value
    : posts.value.filter((post) => post.status === filter.value),
)
const canPublish = computed(() => auth.can('post:create'))

async function loadPosts(reset: boolean) {
  if (reset) {
    loading.value = true
    error.value = ''
    notice.value = ''
  } else {
    loadingMore.value = true
  }
  try {
    const data = await api.listMyPosts({
      sort: sort.value,
      limit: 20,
      cursor: reset ? undefined : (nextCursor.value ?? undefined),
    })
    posts.value = reset ? data.posts : [...posts.value, ...data.posts]
    nextCursor.value = data.next_cursor
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '加载我的帖子失败'
  } finally {
    loading.value = false
    loadingMore.value = false
  }
}

async function removePost(post: PostSummary) {
  if (!window.confirm(`确定删除《${post.title}》吗？删除后仅版主可以恢复。`)) return
  error.value = ''
  notice.value = ''
  deletingId.value = post.id
  try {
    await api.deletePost(post.id)
    notice.value = '帖子已删除。'
    await loadPosts(true)
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '删除帖子失败'
  } finally {
    deletingId.value = ''
  }
}

watch(sort, () => {
  void loadPosts(true)
})

onMounted(() => {
  void loadPosts(true)
})
</script>

<template>
  <div class="my-posts-page">
    <PageHeader
      title="我的帖子"
      description="这里展示你已发布和被隐藏的帖子；已删除的帖子仅版主可见。"
    >
      <template #actions>
        <ULink to="/posts">全部帖子</ULink>
        <UButton v-if="canPublish" size="small" @click="router.push('/posts/new')">
          发布新帖
        </UButton>
        <ULink v-else-if="!auth.can('post:create')" to="/account">查看账户权限</ULink>
      </template>
    </PageHeader>

    <div class="list-toolbar">
      <USegmented v-model="sort" :options="sortOptions" aria-label="排序方式" />
      <USegmented v-model="filter" :options="filterOptions" aria-label="状态筛选" />
    </div>

    <UAlert v-if="error" variant="error">
      <span>{{ error }}</span>
      <template #action>
        <UButton size="small" outline @click="loadPosts(true)">重试</UButton>
      </template>
    </UAlert>
    <UAlert v-if="notice" variant="info">{{ notice }}</UAlert>

    <ULoading v-if="loading" text="正在加载我的帖子…" />
    <template v-else>
      <div v-if="visiblePosts.length" class="post-list">
        <div v-for="post in visiblePosts" :key="post.id" class="my-post">
          <PostCard :post="post" />
          <div class="my-post__actions">
            <span v-if="post.moderation_note" class="my-post__note">
              版主说明：{{ post.moderation_note }}
            </span>
            <div class="my-post__buttons">
              <ULink :to="`/posts/${post.id}`">查看</ULink>
              <ULink
                v-if="post.status === 'published' && canPublish"
                :to="`/posts/${post.id}/edit`"
              >
                编辑
              </ULink>
              <UButton
                size="small"
                type="danger"
                outline
                :disabled="deletingId === post.id"
                @click="removePost(post)"
              >
                {{ deletingId === post.id ? '删除中…' : '删除' }}
              </UButton>
            </div>
          </div>
        </div>
      </div>
      <UEmptyState
        v-else
        :description="filter === 'all' ? '你还没有发布过帖子。' : '该状态下没有帖子。'"
      >
        <template #action>
          <UButton v-if="canPublish" size="small" @click="router.push('/posts/new')">
            发布第一篇帖子
          </UButton>
        </template>
      </UEmptyState>
      <div v-if="nextCursor" class="load-more">
        <UButton outline :disabled="loadingMore" @click="loadPosts(false)">
          {{ loadingMore ? '加载中…' : '加载更多' }}
        </UButton>
      </div>
    </template>
  </div>
</template>

<style scoped>
.my-posts-page {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.my-post {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.my-post__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 0 4px;
  font-size: 13px;
}

.my-post__note {
  color: var(--warning);
  font-size: 12px;
}

.my-post__buttons {
  display: flex;
  align-items: center;
  gap: 14px;
  margin-left: auto;
}
</style>
