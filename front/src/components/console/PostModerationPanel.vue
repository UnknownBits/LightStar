<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import Card from '@/components/ui/Card.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UBadge from '@/components/ui/UBadge.vue'
import UButton from '@/components/ui/UButton.vue'
import UEmptyState from '@/components/ui/UEmptyState.vue'
import ULink from '@/components/ui/ULink.vue'
import ULoading from '@/components/ui/ULoading.vue'
import USegmented from '@/components/ui/USegmented.vue'
import {
  ApiError,
  api,
  type PostCategory,
  type PostStatus,
  type PostSummary,
} from '@/api'
import { formatPostTime, postStatusLabel, postStatusTone } from '@/utils/posts'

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

const statusOptions: Array<{ value: '' | PostStatus; label: string }> = [
  { value: '', label: '全部状态' },
  { value: 'published', label: '已发布' },
  { value: 'hidden', label: '已隐藏' },
  { value: 'deleted', label: '已删除' },
]

function setStatus(value: '' | PostStatus) {
  if (filters.status === value) return
  filters.status = value
  void load(true)
}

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

    <div class="table-toolbar moderation-toolbar">
      <USegmented
        :model-value="filters.status"
        :options="statusOptions"
        appearance="pill"
        aria-label="按状态筛选帖子"
        @update:model-value="setStatus"
      />
      <form class="filters" @submit.prevent="load(true)">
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
    </div>

    <UAlert v-if="error" variant="error" class="panel-alert">{{ error }}</UAlert>
    <UAlert v-if="notice" variant="info" class="panel-alert">{{ notice }}</UAlert>

    <ULoading v-if="loading" text="正在加载帖子…" />
    <template v-else>
      <div v-if="posts.length" class="table-scroll">
        <table class="data-table moderation-table">
          <thead>
            <tr>
              <th scope="col">帖子</th>
              <th scope="col">作者</th>
              <th scope="col">板块</th>
              <th scope="col">状态 / 标记</th>
              <th scope="col" class="cell-number">评论</th>
              <th scope="col">发布时间</th>
              <th scope="col" class="cell-actions">操作</th>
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
                  <UBadge :tone="postStatusTone(post.status)">
                    {{ postStatusLabel(post.status) }}
                  </UBadge>
                  <UBadge v-if="post.pinned" tone="danger">置顶</UBadge>
                  <UBadge v-if="post.featured" tone="warning">精华</UBadge>
                  <UBadge v-if="post.comments_locked">锁定</UBadge>
                </div>
              </td>
              <td class="cell-number">{{ post.comment_count }}</td>
              <td class="cell-date">{{ formatPostTime(post.created_at) }}</td>
              <td class="cell-actions">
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
      <UEmptyState v-else plain description="没有符合筛选条件的帖子。" />

      <div v-if="posts.length" class="table-footer">
        <span>已显示 {{ posts.length }} 篇{{ nextCursor ? '，还有更多' : '' }}</span>
        <div v-if="nextCursor" class="table-footer__actions">
          <UButton size="small" outline :disabled="loadingMore" @click="load(false)">
            {{ loadingMore ? '加载中…' : '加载更多' }}
          </UButton>
        </div>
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
  align-items: center;
  gap: 8px;
}

.filters select,
.filters input {
  height: 34px;
  padding: 0 10px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  font-size: 13px;
  outline: 0;
  transition: border-color 0.2s ease, box-shadow 0.2s ease;
}

.filters select:focus,
.filters input:focus {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-10);
}

.panel-alert {
  margin: 10px 0;
}

.moderation-table {
  min-width: 900px;
}

.cell-title {
  min-width: 180px;
  max-width: 280px;
}

.moderation-table .cell-title a {
  color: var(--text);
  font-weight: 500;
  text-decoration: none;
}

.moderation-table .cell-title a:hover {
  color: var(--accent);
  text-decoration: none;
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

.moderation-table .row-actions {
  min-width: 220px;
}
</style>
