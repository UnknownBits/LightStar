<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import PageHeader from '@/components/ui/PageHeader.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UButton from '@/components/ui/UButton.vue'
import UEmptyState from '@/components/ui/UEmptyState.vue'
import ULink from '@/components/ui/ULink.vue'
import ULoading from '@/components/ui/ULoading.vue'
import USegmented from '@/components/ui/USegmented.vue'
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
const feed = ref<'all' | 'following'>('all')
const author = computed(() => queryString(route.query.author))
const authorName = computed(() => {
  const found = posts.value.find((post) => post.author.id === author.value)
  return found?.author.display_name ?? '该用户'
})
const canPost = computed(() => auth.isAuthenticated && auth.can('post:create'))

const sortOptions: Array<{ value: 'latest' | 'active'; label: string }> = [
  { value: 'latest', label: '最新发布' },
  { value: 'active', label: '最近活跃' },
]
const feedOptions: Array<{ value: 'all' | 'following'; label: string }> = [
  { value: 'all', label: '全部' },
  { value: 'following', label: '关注' },
]
const showFeedToggle = computed(() => auth.isAuthenticated && !author.value)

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
    const following = feed.value === 'following'
    const data = await api.listPosts({
      category: category.value || undefined,
      author: following ? undefined : author.value || undefined,
      feed: following ? 'following' : undefined,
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

function clearAuthor() {
  const query: Record<string, string> = {}
  if (category.value) query.category = category.value
  if (sort.value !== 'latest') query.sort = sort.value
  void router.replace({ name: 'posts', query })
}

watch([author, sort, feed], () => {
  if (author.value && feed.value === 'following') {
    feed.value = 'all'
    return
  }
  void loadPosts(true)
})

onMounted(() => {
  void loadCategories()
  void loadPosts(true)
})
</script>

<template>
  <div class="posts-page">
    <PageHeader
      title="社区帖子"
      description="游客也能直接浏览公开帖子；登录后即可发帖、评论与查看个人帖子。"
    >
      <template #actions>
        <ULink v-if="auth.isAuthenticated" to="/posts/mine">我的帖子</ULink>
        <UButton v-if="canPost" @click="router.push('/posts/new')">发布帖子</UButton>
        <ULink v-else-if="!auth.isAuthenticated" to="/auth/login?redirect=/posts/new">
          登录后发帖
        </ULink>
      </template>
    </PageHeader>

    <UAlert v-if="author" variant="info">
      <span>正在查看 {{ authorName }} 的公开帖子</span>
      <template #action>
        <UButton outline @click="clearAuthor">查看全部</UButton>
      </template>
    </UAlert>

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

    <div class="list-toolbar">
      <div class="posts-toolbar-controls">
        <USegmented v-if="showFeedToggle" v-model="feed" :options="feedOptions" aria-label="帖子范围" />
        <USegmented v-model="sort" :options="sortOptions" aria-label="排序方式" />
      </div>
      <span v-if="!loading" class="posts-count">
        {{ posts.length }} 篇{{ nextCursor ? '（还有更多）' : '' }}
      </span>
    </div>

    <UAlert v-if="error" variant="error">
      <span>{{ error }}</span>
      <template #action>
        <UButton outline @click="loadPosts(true)">重试</UButton>
      </template>
    </UAlert>

    <ULoading v-if="loading" text="正在加载帖子…" />
    <template v-else>
      <div v-if="posts.length" class="post-list">
        <PostCard v-for="post in posts" :key="post.id" :post="post" />
      </div>
      <UEmptyState
        v-else
        :description="
          feed === 'following'
            ? '还没有关注的人，或关注的人暂未发帖。'
            : '暂时没有符合条件的帖子。'
        "
      >
        <template #action>
          <UButton v-if="canPost" @click="router.push('/posts/new')">
            发布第一篇帖子
          </UButton>
          <ULink v-else-if="!auth.isAuthenticated" to="/auth/login">登录后参与讨论</ULink>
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
.posts-page {
  display: flex;
  flex-direction: column;
  gap: 16px;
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

.posts-count {
  color: var(--text-muted);
  font-size: 12px;
}

.posts-toolbar-controls {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}
</style>
