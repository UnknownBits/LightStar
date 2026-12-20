<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import Card from '@/components/Card.vue'
import UButton from '@/components/UButton.vue'
import ULink from '@/components/ULink.vue'
import {
  ApiError,
  api,
  type PostCategory,
  type PostStatus,
  type PostSummary,
} from '@/api'
import { formatPostTime, postStatusLabel } from '@/utils/posts'

const posts = ref<PostSummary[]>([])
const nextCursor = ref<string | null>(null)
const categories = ref<PostCategory[]>([])
const loading = ref(true)
const loadingMore = ref(false)
const error = ref('')
const notice = ref('')
const actingId = ref('')
const actingLabel = ref('')

const filters = reactive({
  status: '' as '' | PostStatus,
  category: '',
  author: '',
})

async function loadCategories() {
  try {
    categories.value = (await api.postCategories()).categories
  } catch {
    // 板块筛选失败不影响帖子管理列表。
  }
}

async function load(reset: boolean) {
  if (reset) {
    loading.value = true
    error.value = ''
  } else {
    loadingMore.value = true
  }
  try {
    const data = await api.adminPosts({
      status: filters.status || undefined,
      category: filters.category || undefined,
      author: filters.author.trim() || undefined,
      limit: 20,
      cursor: reset ? undefined : (nextCursor.value ?? undefined),
    })
    posts.value = reset ? data.posts : [...posts.value, ...data.posts]
    nextCursor.value = data.next_cursor
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '加载帖子管理列表失败'
  } finally {
    loading.value = false
    loadingMore.value = false
  }
}

async function moderate(
  post: PostSummary,
  action: string,
  label: string,
  note?: string,
) {
  error.value = ''
  notice.value = ''
  actingId.value = post.id
  actingLabel.value = label
  try {
    await api.moderatePost(post.id, {
      action,
      note: note?.trim() ? note.trim() : undefined,
    })
    notice.value = `已对《${post.title}》执行：${label}`
    await load(true)
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : `${label}失败`
  } finally {
    actingId.value = ''
    actingLabel.value = ''
  }
}

function hidePost(post: PostSummary) {
  const note = window.prompt('隐藏说明（可选，最多 200 字）', post.moderation_note ?? '')
  if (note === null) return
  void moderate(post, 'hide', '隐藏帖子', note)
}

async function removePost(post: PostSummary) {
  if (!window.confirm(`确定删除《${post.title}》吗？删除后可通过恢复重新公开。`)) return
  error.value = ''
  notice.value = ''
  actingId.value = post.id
  actingLabel.value = '删除'
  try {
    await api.deletePost(post.id)
    notice.value = `已删除《${post.title}》`
    await load(true)
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '删除帖子失败'
  } finally {
    actingId.value = ''
    actingLabel.value = ''
  }
}

function resetFilters() {
  filters.status = ''
  filters.category = ''
  filters.author = ''
  void load(true)
}

function busy(post: PostSummary, label?: string): boolean {
  return actingId.value === post.id && (!label || actingLabel.value === label)
}

onMounted(() => {
  void loadCategories()
  void load(true)
})
</script>

<template>
  <Card title="帖子管理" icon="🛡️">
    <p class="intro">
      版主可查看全部状态的帖子（含已隐藏、已删除），执行置顶、精华、锁定评论、隐藏、恢复与删除。
      操作会写入审计日志；重复操作保持幂等且不重复写入审计。
    </p>

    <form class="filters" @submit.prevent="load(true)">
      <select v-model="filters.status" aria-label="状态筛选" @change="load(true)">
        <option value="">全部状态</option>
        <option value="published">已发布</option>
        <option value="hidden">已隐藏</option>
        <option value="deleted">已删除</option>
      </select>
      <select v-model="filters.category" aria-label="板块筛选" @change="load(true)">
        <option value="">全部板块</option>
        <option v-for="item in categories" :key="item.id" :value="item.slug">
          {{ item.icon }} {{ item.name }}
        </option>
      </select>
      <input
        v-model="filters.author"
        type="text"
        placeholder="作者用户 ID（可选）"
        aria-label="作者用户 ID"
      >
      <UButton size="small" native-type="submit" :disabled="loading">筛选</UButton>
      <UButton size="small" outline :disabled="loading" @click="resetFilters">
        重置
      </UButton>
    </form>

    <div v-if="error" class="alert" role="alert">{{ error }}</div>
    <div v-if="notice" class="notice" role="status">{{ notice }}</div>

    <div v-if="loading" class="loading">正在加载帖子…</div>
    <template v-else>
      <div v-if="posts.length" class="table-scroll">
        <table>
          <thead>
            <tr>
              <th>帖子</th>
              <th>作者</th>
              <th>板块</th>
              <th>状态 / 标记</th>
              <th>评论</th>
              <th>发布时间</th>
              <th>操作</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="post in posts" :key="post.id">
              <td class="cell-title">
                <ULink :to="`/posts/${post.id}`">{{ post.title }}</ULink>
                <small v-if="post.moderation_note" class="cell-note">
                  说明：{{ post.moderation_note }}
                </small>
              </td>
              <td class="cell-author">
                <ULink v-if="post.author.id" :to="`/user/${post.author.id}`">
                  {{ post.author.display_name }}
                </ULink>
                <span v-else>{{ post.author.display_name }}</span>
              </td>
              <td class="cell-category">{{ post.category.name }}</td>
              <td>
                <div class="badges">
                  <span class="status-badge" :class="`status-badge--${post.status}`">
                    {{ postStatusLabel(post.status) }}
                  </span>
                  <span v-if="post.pinned" class="tag tag--pin">置顶</span>
                  <span v-if="post.featured" class="tag tag--featured">精华</span>
                  <span v-if="post.comments_locked" class="tag">锁定</span>
                </div>
              </td>
              <td>{{ post.comment_count }}</td>
              <td class="cell-date">{{ formatPostTime(post.created_at) }}</td>
              <td>
                <div class="row-actions">
                  <template v-if="post.status !== 'deleted'">
                    <UButton
                      size="small"
                      outline
                      :disabled="busy(post)"
                      @click="
                        moderate(
                          post,
                          post.pinned ? 'unpin' : 'pin',
                          post.pinned ? '取消置顶' : '置顶',
                        )
                      "
                    >
                      {{ post.pinned ? '取消置顶' : '置顶' }}
                    </UButton>
                    <UButton
                      size="small"
                      outline
                      :disabled="busy(post)"
                      @click="
                        moderate(
                          post,
                          post.featured ? 'unfeature' : 'feature',
                          post.featured ? '取消精华' : '设为精华',
                        )
                      "
                    >
                      {{ post.featured ? '取消精华' : '精华' }}
                    </UButton>
                  </template>
                  <template v-if="post.status === 'published'">
                    <UButton
                      size="small"
                      outline
                      :disabled="busy(post)"
                      @click="
                        moderate(
                          post,
                          post.comments_locked ? 'unlock' : 'lock',
                          post.comments_locked ? '解锁评论' : '锁定评论',
                        )
                      "
                    >
                      {{ post.comments_locked ? '解锁评论' : '锁定评论' }}
                    </UButton>
                    <UButton
                      size="small"
                      type="warning"
                      outline
                      :disabled="busy(post)"
                      @click="hidePost(post)"
                    >
                      隐藏
                    </UButton>
                  </template>
                  <UButton
                    v-if="post.status !== 'published'"
                    size="small"
                    type="success"
                    outline
                    :disabled="busy(post)"
                    @click="moderate(post, 'restore', '恢复帖子')"
                  >
                    恢复
                  </UButton>
                  <UButton
                    v-if="post.status !== 'deleted'"
                    size="small"
                    type="danger"
                    outline
                    :disabled="busy(post)"
                    @click="removePost(post)"
                  >
                    删除
                  </UButton>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      <p v-else class="empty">没有符合筛选条件的帖子。</p>

      <div v-if="nextCursor" class="load-more">
        <UButton outline :disabled="loadingMore" @click="load(false)">
          {{ loadingMore ? '加载中…' : '加载更多' }}
        </UButton>
      </div>
    </template>
  </Card>
</template>

<style scoped>
.intro {
  font-size: 13px;
}

.filters {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin: 14px 0;
}

.filters select,
.filters input {
  padding: 7px 10px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  font-size: 13px;
  outline: 0;
}

.filters select:focus,
.filters input:focus {
  border-color: var(--accent);
}

.filter-error,
.alert,
.notice {
  padding: 10px 14px;
  border-radius: 10px;
  font-size: 13px;
  margin: 10px 0;
}

.alert {
  background: rgba(239, 68, 68, 0.1);
  color: #ef4444;
}

.notice {
  background: var(--accent-10);
  color: var(--accent);
}

.loading,
.empty {
  padding: 24px 0;
  color: var(--text-muted);
  font-size: 14px;
  text-align: center;
}

.table-scroll {
  overflow-x: auto;
}

table {
  width: 100%;
  min-width: 900px;
  border-collapse: collapse;
  font-size: 13px;
}

th,
td {
  padding: 9px 10px;
  border-bottom: 1px solid var(--border);
  text-align: left;
  vertical-align: top;
  color: var(--text);
}

th {
  color: var(--text-muted);
  font-size: 12px;
  font-weight: 600;
  white-space: nowrap;
}

.cell-title {
  min-width: 180px;
  max-width: 280px;
}

.cell-title a {
  font-weight: 600;
}

.cell-note {
  display: block;
  margin-top: 3px;
  color: var(--text-muted);
  font-size: 11px;
}

.cell-author,
.cell-category,
.cell-date {
  white-space: nowrap;
  font-size: 12px;
}

.cell-date {
  color: var(--text-muted);
}

.badges {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.status-badge,
.tag {
  display: inline-block;
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  white-space: nowrap;
}

.status-badge--published {
  background: rgba(16, 185, 129, 0.12);
  color: #10b981;
}

.status-badge--hidden {
  background: rgba(245, 158, 11, 0.14);
  color: #f59e0b;
}

.status-badge--deleted {
  background: rgba(239, 68, 68, 0.12);
  color: #ef4444;
}

.tag {
  background: var(--accent-10);
  color: var(--accent);
}

.tag--pin {
  background: rgba(239, 68, 68, 0.12);
  color: #ef4444;
}

.tag--featured {
  background: rgba(245, 158, 11, 0.14);
  color: #f59e0b;
}

.row-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  min-width: 260px;
}

.load-more {
  display: flex;
  justify-content: center;
  padding: 14px 0 4px;
}
</style>
