<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useRouter } from 'vue-router'
import UButton from '@/components/UButton.vue'
import ULink from '@/components/ULink.vue'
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

function chooseSort(value: 'latest' | 'active') {
  if (sort.value === value) return
  sort.value = value
  void loadPosts(true)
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

onMounted(() => {
  void loadPosts(true)
})
</script>

<template>
  <div class="my-posts-page">
    <header class="my-posts-head">
      <div>
        <h1>我的帖子</h1>
        <p>这里展示你已发布和被隐藏的帖子；已删除的帖子仅版主可见。</p>
      </div>
      <div class="my-posts-actions">
        <ULink to="/posts">全部帖子</ULink>
        <UButton v-if="canPublish" size="small" @click="router.push('/posts/new')">
          发布新帖
        </UButton>
        <ULink v-else-if="!auth.can('post:create')" to="/account">
          查看账户权限
        </ULink>
      </div>
    </header>

    <div class="toolbar">
      <div class="sort-tabs" role="group" aria-label="排序方式">
        <button type="button" :class="{ active: sort === 'latest' }" @click="chooseSort('latest')">
          最新发布
        </button>
        <button type="button" :class="{ active: sort === 'active' }" @click="chooseSort('active')">
          最近活跃
        </button>
      </div>
      <div class="filter-tabs" role="tablist" aria-label="状态筛选">
        <button type="button" :class="{ active: filter === 'all' }" @click="filter = 'all'">
          全部（{{ posts.length }}）
        </button>
        <button
          type="button"
          :class="{ active: filter === 'published' }"
          @click="filter = 'published'"
        >
          已发布
        </button>
        <button type="button" :class="{ active: filter === 'hidden' }" @click="filter = 'hidden'">
          已隐藏
        </button>
      </div>
    </div>

    <div v-if="error" class="alert" role="alert">
      <span>{{ error }}</span>
      <UButton size="small" outline @click="loadPosts(true)">重试</UButton>
    </div>
    <div v-if="notice" class="notice" role="status">{{ notice }}</div>

    <div v-if="loading" class="loading">正在加载我的帖子…</div>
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
      <div v-else class="empty-state">
        <p>{{ filter === 'all' ? '你还没有发布过帖子。' : '该状态下没有帖子。' }}</p>
        <UButton v-if="canPublish" size="small" @click="router.push('/posts/new')">
          发布第一篇帖子
        </UButton>
      </div>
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

.my-posts-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.my-posts-head h1 {
  font-size: 28px;
}

.my-posts-head p {
  margin-top: 4px;
  font-size: 14px;
}

.my-posts-actions {
  display: flex;
  align-items: center;
  gap: 14px;
  white-space: nowrap;
}

.toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.sort-tabs,
.filter-tabs {
  display: inline-flex;
  gap: 4px;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface);
}

.sort-tabs button,
.filter-tabs button {
  padding: 5px 12px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}

.sort-tabs button.active,
.filter-tabs button.active {
  background: var(--accent);
  color: #fff;
  font-weight: 600;
}

.alert {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 14px;
  border-radius: 10px;
  background: rgba(239, 68, 68, 0.1);
  color: #ef4444;
  font-size: 13px;
}

.notice {
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 13px;
}

.post-list {
  display: flex;
  flex-direction: column;
  gap: 12px;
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
  color: #f59e0b;
  font-size: 12px;
}

.my-post__buttons {
  display: flex;
  align-items: center;
  gap: 14px;
  margin-left: auto;
}

.loading,
.empty-state {
  padding: 36px 16px;
  color: var(--text-muted);
  font-size: 14px;
  text-align: center;
}

.empty-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  border: 1px dashed var(--border);
  border-radius: 14px;
}

.load-more {
  display: flex;
  justify-content: center;
  padding: 4px 0 12px;
}

@media (max-width: 640px) {
  .my-posts-head {
    flex-direction: column;
    align-items: flex-start;
  }
}
</style>
