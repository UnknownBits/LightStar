<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import UButton from '@/components/UButton.vue'
import ULink from '@/components/ULink.vue'
import PostCard from '@/components/posts/PostCard.vue'
import { ApiError, api, type PostCategory, type PostSummary } from '@/api'
import { useAuthStore } from '@/stores/auth'

const route = useRoute()
const router = useRouter()
const auth = useAuthStore()

const queryString = (value: unknown) => (typeof value === 'string' ? value : '')

const categories = ref<PostCategory[]>([])
const posts = ref<PostSummary[]>([])
const nextCursor = ref<string | null>(null)
const loading = ref(false)
const loadingMore = ref(false)
const error = ref('')

const category = ref(queryString(route.query.category))
const sort = ref<'latest' | 'active'>(route.query.sort === 'active' ? 'active' : 'latest')
const author = computed(() => queryString(route.query.author))
const authorName = computed(() => {
  const found = posts.value.find((post) => post.author.id === author.value)
  return found?.author.display_name ?? '该用户'
})
const canPost = computed(() => auth.isAuthenticated && auth.can('post:create'))

async function loadCategories() {
  try {
    categories.value = (await api.postCategories()).categories
  } catch {
    // 板块筛选失败不影响帖子列表本身，仍可正常浏览。
  }
}

async function loadPosts(reset: boolean) {
  if (reset) {
    loading.value = true
    error.value = ''
  } else {
    loadingMore.value = true
  }
  try {
    const data = await api.listPosts({
      category: category.value || undefined,
      author: author.value || undefined,
      sort: sort.value,
      limit: 20,
      cursor: reset ? undefined : (nextCursor.value ?? undefined),
    })
    posts.value = reset ? data.posts : [...posts.value, ...data.posts]
    nextCursor.value = data.next_cursor
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '加载帖子失败'
  } finally {
    loading.value = false
    loadingMore.value = false
  }
}

function chooseCategory(slug: string) {
  if (category.value === slug) return
  category.value = slug
  void loadPosts(true)
}

function chooseSort(value: 'latest' | 'active') {
  if (sort.value === value) return
  sort.value = value
  void loadPosts(true)
}

function clearAuthor() {
  const query: Record<string, string> = {}
  if (category.value) query.category = category.value
  if (sort.value !== 'latest') query.sort = sort.value
  void router.replace({ name: 'posts', query })
}

watch(author, () => {
  void loadPosts(true)
})

onMounted(() => {
  void loadCategories()
  void loadPosts(true)
})
</script>

<template>
  <div class="posts-page">
    <header class="posts-head">
      <div>
        <h1>社区帖子</h1>
        <p>游客也能直接浏览公开帖子；登录后即可发帖、评论与查看个人帖子。</p>
      </div>
      <div class="posts-actions">
        <ULink v-if="auth.isAuthenticated" to="/posts/mine">我的帖子</ULink>
        <UButton v-if="canPost" size="small" @click="router.push('/posts/new')">发布帖子</UButton>
        <ULink v-else-if="!auth.isAuthenticated" to="/auth/login?redirect=/posts/new">登录后发帖</ULink>
      </div>
    </header>

    <div v-if="author" class="filter-notice">
      <span>正在查看 {{ authorName }} 的公开帖子</span>
      <UButton size="small" outline @click="clearAuthor">查看全部</UButton>
    </div>

    <div class="category-tabs" role="tablist" aria-label="帖子板块">
      <button
        type="button"
        class="category-tab"
        :class="{ active: category === '' }"
        @click="chooseCategory('')"
      >
        全部
      </button>
      <button
        v-for="item in categories"
        :key="item.id"
        type="button"
        class="category-tab"
        :class="{ active: category === item.slug }"
        @click="chooseCategory(item.slug)"
      >
        <span aria-hidden="true">{{ item.icon }}</span>
        {{ item.name }}
      </button>
    </div>

    <div class="posts-toolbar">
      <div class="sort-tabs" role="group" aria-label="排序方式">
        <button type="button" :class="{ active: sort === 'latest' }" @click="chooseSort('latest')">
          最新发布
        </button>
        <button type="button" :class="{ active: sort === 'active' }" @click="chooseSort('active')">
          最近活跃
        </button>
      </div>
      <span v-if="!loading" class="posts-count">
        {{ posts.length }} 篇{{ nextCursor ? '（还有更多）' : '' }}
      </span>
    </div>

    <div v-if="error" class="alert" role="alert">
      <span>{{ error }}</span>
      <UButton size="small" outline @click="loadPosts(true)">重试</UButton>
    </div>

    <div v-if="loading" class="loading">正在加载帖子…</div>
    <template v-else>
      <div v-if="posts.length" class="post-list">
        <PostCard v-for="post in posts" :key="post.id" :post="post" />
      </div>
      <div v-else class="empty-state">
        <p>暂时没有符合条件的帖子。</p>
        <UButton v-if="canPost" size="small" @click="router.push('/posts/new')">发布第一篇帖子</UButton>
        <ULink v-else-if="!auth.isAuthenticated" to="/auth/login">登录后参与讨论</ULink>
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
.posts-page {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.posts-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.posts-head h1 {
  font-size: 28px;
}

.posts-head p {
  margin-top: 4px;
  font-size: 14px;
}

.posts-actions {
  display: flex;
  align-items: center;
  gap: 14px;
  white-space: nowrap;
}

.filter-notice {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 13px;
}

.category-tabs {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.category-tab {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 7px 14px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--surface);
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
  transition: color 0.2s ease, border-color 0.2s ease, background-color 0.2s ease;
}

.category-tab:hover,
.category-tab.active {
  border-color: var(--accent);
  background: var(--accent-10);
  color: var(--accent);
  font-weight: 600;
}

.posts-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.sort-tabs {
  display: inline-flex;
  gap: 4px;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface);
}

.sort-tabs button {
  padding: 5px 12px;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 13px;
  cursor: pointer;
}

.sort-tabs button.active {
  background: var(--accent);
  color: #fff;
  font-weight: 600;
}

.posts-count {
  color: var(--text-muted);
  font-size: 12px;
}

.post-list {
  display: flex;
  flex-direction: column;
  gap: 12px;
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

.loading,
.empty-state {
  padding: 40px 16px;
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
  .posts-head {
    flex-direction: column;
    align-items: flex-start;
  }
}
</style>
