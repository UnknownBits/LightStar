<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import UButton from '@/components/UButton.vue'
import ULink from '@/components/ULink.vue'
import MarkdownContent from '@/components/posts/MarkdownContent.vue'
import {
  ApiError,
  api,
  type PostCapabilities,
  type PostComment,
  type PostDetail,
} from '@/api'
import { useAuthStore } from '@/stores/auth'
import { formatPostTime, postStatusLabel } from '@/utils/posts'

const route = useRoute()
const router = useRouter()
const auth = useAuthStore()

const postId = computed(() => {
  const raw = route.params.id
  return Array.isArray(raw) ? (raw[0] ?? '') : (raw ?? '')
})

const post = ref<PostDetail | null>(null)
const capabilities = ref<PostCapabilities>({
  can_edit: false,
  can_delete: false,
  can_moderate: false,
  can_comment: false,
})
const comments = ref<PostComment[]>([])
const loading = ref(true)
const commentsLoading = ref(true)
const error = ref('')
const notice = ref('')
const actionError = ref('')
const acting = ref(false)
const commentText = ref('')
const commentSubmitting = ref(false)
const commentError = ref('')
const moderationNote = ref('')

const ACTION_LABELS: Record<string, string> = {
  pin: '置顶',
  unpin: '取消置顶',
  feature: '设为精华',
  unfeature: '取消精华',
  lock: '锁定评论',
  unlock: '解锁评论',
  hide: '隐藏帖子',
  restore: '恢复帖子',
}

function actionLabel(action: string): string {
  return ACTION_LABELS[action] ?? action
}

function describeError(err: unknown, fallback: string): string {
  return err instanceof ApiError ? err.message : fallback
}

async function fetchPost() {
  const data = await api.getPost(postId.value)
  post.value = data.post
  capabilities.value = data.capabilities
}

async function loadComments() {
  commentsLoading.value = true
  commentError.value = ''
  try {
    comments.value = (await api.listPostComments(postId.value)).comments
  } catch (err) {
    comments.value = []
    commentError.value = describeError(err, '加载评论失败')
  } finally {
    commentsLoading.value = false
  }
}

async function loadPage() {
  loading.value = true
  error.value = ''
  notice.value = ''
  actionError.value = ''
  commentText.value = ''
  moderationNote.value = ''
  try {
    await fetchPost()
    await loadComments()
  } catch (err) {
    post.value = null
    error.value =
      err instanceof ApiError && err.status === 404
        ? '帖子不存在，可能已被隐藏或删除。'
        : describeError(err, '加载帖子失败')
  } finally {
    loading.value = false
  }
}

async function moderate(action: string, note?: string) {
  if (!post.value) return
  actionError.value = ''
  notice.value = ''
  acting.value = true
  try {
    await api.moderatePost(post.value.id, {
      action,
      note: note?.trim() ? note.trim() : undefined,
    })
    moderationNote.value = ''
    notice.value = `操作已完成：${actionLabel(action)}`
    await fetchPost()
    await loadComments()
  } catch (err) {
    actionError.value = describeError(err, '版主操作失败')
  } finally {
    acting.value = false
  }
}

function hidePost() {
  void moderate('hide', moderationNote.value)
}

async function removePost() {
  if (!post.value) return
  if (!window.confirm('确定删除这篇帖子吗？删除后仅版主可以恢复。')) return
  actionError.value = ''
  notice.value = ''
  acting.value = true
  try {
    await api.deletePost(post.value.id)
    if (auth.can('post:moderate')) {
      notice.value = '帖子已删除，版主仍可查看并恢复。'
      await fetchPost()
      await loadComments()
    } else {
      await router.replace('/posts/mine')
    }
  } catch (err) {
    actionError.value = describeError(err, '删除帖子失败')
  } finally {
    acting.value = false
  }
}

async function submitComment() {
  if (!post.value) return
  commentError.value = ''
  const content = commentText.value.trim()
  if (!content) {
    commentError.value = '请输入评论内容'
    return
  }
  if (content.length > 2000) {
    commentError.value = '评论不能超过 2000 个字符'
    return
  }
  commentSubmitting.value = true
  try {
    await api.createPostComment(post.value.id, content)
    commentText.value = ''
    await fetchPost()
    await loadComments()
  } catch (err) {
    commentError.value = describeError(err, '发表评论失败')
  } finally {
    commentSubmitting.value = false
  }
}

async function removeComment(comment: PostComment) {
  if (!post.value) return
  if (!window.confirm('确定删除这条评论吗？')) return
  commentError.value = ''
  try {
    await api.deletePostComment(post.value.id, comment.id)
    await fetchPost()
    await loadComments()
  } catch (err) {
    commentError.value = describeError(err, '删除评论失败')
  }
}

async function moderateComment(comment: PostComment, action: 'hide' | 'restore') {
  if (!post.value) return
  commentError.value = ''
  try {
    await api.moderatePostComment(post.value.id, comment.id, action)
    await fetchPost()
    await loadComments()
  } catch (err) {
    commentError.value = describeError(err, '评论操作失败')
  }
}

watch(
  postId,
  () => {
    void loadPage()
  },
  { immediate: true },
)
</script>

<template>
  <div class="post-detail-page">
    <div class="detail-nav">
      <ULink to="/posts">← 返回帖子列表</ULink>
    </div>

    <div v-if="error" class="alert alert--error" role="alert">{{ error }}</div>
    <div v-else-if="loading" class="loading">正在加载帖子…</div>

    <template v-else-if="post">
      <article class="post-article">
        <header class="post-header">
          <div class="post-badges">
            <RouterLink
              class="badge badge--category"
              :to="{ name: 'posts', query: { category: post.category.slug } }"
            >
              <span aria-hidden="true">{{ post.category.icon }}</span>
              {{ post.category.name }}
            </RouterLink>
            <span v-if="post.pinned" class="badge badge--pin">置顶</span>
            <span v-if="post.featured" class="badge badge--featured">精华</span>
            <span v-if="post.comments_locked" class="badge">评论已锁定</span>
            <span
              v-if="post.status !== 'published'"
              class="badge"
              :class="`badge--${post.status}`"
            >
              {{ postStatusLabel(post.status) }}
            </span>
          </div>

          <h1>{{ post.title }}</h1>

          <div class="post-meta">
            <span>
              作者：
              <RouterLink v-if="post.author.id" :to="`/user/${post.author.id}`">
                {{ post.author.display_name }}
              </RouterLink>
              <span v-else>{{ post.author.display_name }}</span>
            </span>
            <span>发布于 {{ formatPostTime(post.created_at) }}</span>
            <span v-if="post.updated_at !== post.created_at">
              编辑于 {{ formatPostTime(post.updated_at) }}
            </span>
            <span>💬 {{ post.comment_count }}</span>
          </div>
        </header>

        <div v-if="post.moderation_note" class="moderation-note">
          <strong>版主处理说明：</strong>{{ post.moderation_note }}
        </div>
        <div v-if="notice" class="notice" role="status">{{ notice }}</div>
        <div v-if="actionError" class="alert alert--error" role="alert">{{ actionError }}</div>

        <div
          v-if="capabilities.can_edit || capabilities.can_delete"
          class="post-actions"
        >
          <UButton
            v-if="capabilities.can_edit"
            size="small"
            outline
            @click="router.push(`/posts/${post.id}/edit`)"
          >
            编辑帖子
          </UButton>
          <UButton
            v-if="capabilities.can_delete"
            size="small"
            type="danger"
            outline
            :disabled="acting"
            @click="removePost"
          >
            删除帖子
          </UButton>
        </div>

        <section v-if="capabilities.can_moderate" class="moderation-bar">
          <h2>版主管理</h2>
          <div class="moderation-controls">
            <template v-if="post.status !== 'deleted'">
              <UButton
                size="small"
                outline
                :disabled="acting"
                @click="moderate(post.pinned ? 'unpin' : 'pin')"
              >
                {{ post.pinned ? '取消置顶' : '置顶' }}
              </UButton>
              <UButton
                size="small"
                outline
                :disabled="acting"
                @click="moderate(post.featured ? 'unfeature' : 'feature')"
              >
                {{ post.featured ? '取消精华' : '设为精华' }}
              </UButton>
            </template>
            <UButton
              v-if="post.status === 'published'"
              size="small"
              outline
              :disabled="acting"
              @click="moderate(post.comments_locked ? 'unlock' : 'lock')"
            >
              {{ post.comments_locked ? '解锁评论' : '锁定评论' }}
            </UButton>
            <template v-if="post.status === 'published'">
              <input
                v-model="moderationNote"
                class="note-input"
                type="text"
                maxlength="200"
                placeholder="隐藏说明（可选，200 字以内）"
              >
              <UButton
                size="small"
                type="warning"
                outline
                :disabled="acting"
                @click="hidePost"
              >
                隐藏帖子
              </UButton>
            </template>
            <UButton
              v-if="post.status !== 'published'"
              size="small"
              type="success"
              :disabled="acting"
              @click="moderate('restore')"
            >
              恢复帖子
            </UButton>
          </div>
        </section>

        <div class="post-content">
          <MarkdownContent :html="post.content_html" />
        </div>
      </article>

      <section class="comments-section">
        <h2>
          评论
          <small v-if="post.comment_count">（{{ post.comment_count }}）</small>
        </h2>

        <div v-if="commentError" class="alert alert--error" role="alert">{{ commentError }}</div>

        <div v-if="commentsLoading" class="loading">正在加载评论…</div>
        <template v-else>
          <div v-if="comments.length" class="comment-list">
            <article
              v-for="comment in comments"
              :key="comment.id"
              class="comment-item"
              :class="{ 'comment-item--muted': comment.status !== 'published' }"
            >
              <div class="comment-head">
                <span class="comment-author">
                  <RouterLink
                    v-if="comment.author.id"
                    :to="`/user/${comment.author.id}`"
                  >
                    {{ comment.author.display_name }}
                  </RouterLink>
                  <span v-else>{{ comment.author.display_name }}</span>
                </span>
                <span class="comment-time">{{ formatPostTime(comment.created_at) }}</span>
                <span v-if="comment.status !== 'published'" class="comment-status">
                  {{ postStatusLabel(comment.status) }}
                </span>
              </div>
              <p class="comment-body">{{ comment.content }}</p>
              <div v-if="comment.can_delete || comment.can_moderate" class="comment-actions">
                <UButton
                  v-if="comment.can_moderate"
                  size="small"
                  outline
                  @click="
                    moderateComment(
                      comment,
                      comment.status === 'published' ? 'hide' : 'restore',
                    )
                  "
                >
                  {{ comment.status === 'published' ? '隐藏评论' : '恢复评论' }}
                </UButton>
                <UButton
                  v-if="comment.can_delete"
                  size="small"
                  type="danger"
                  outline
                  @click="removeComment(comment)"
                >
                  删除评论
                </UButton>
              </div>
            </article>
          </div>
          <p v-else class="comments-empty">还没有评论，来抢沙发吧。</p>
        </template>

        <div class="comment-form">
          <template v-if="capabilities.can_comment">
            <textarea
              v-model="commentText"
              rows="3"
              maxlength="2000"
              placeholder="写下你的评论（纯文本，最多 2000 字）"
            />
            <div class="comment-form__footer">
              <span>{{ commentText.length }} / 2000</span>
              <UButton
                size="small"
                :disabled="commentSubmitting || !commentText.trim()"
                @click="submitComment"
              >
                {{ commentSubmitting ? '发表中…' : '发表评论' }}
              </UButton>
            </div>
          </template>
          <p v-else-if="!auth.isAuthenticated" class="comment-hint">
            登录后即可参与评论。
            <RouterLink :to="{ name: 'login', query: { redirect: route.fullPath } }">
              去登录 →
            </RouterLink>
          </p>
          <p v-else-if="post.comments_locked" class="comment-hint">评论已锁定，暂时无法发表评论。</p>
          <p v-else-if="post.status !== 'published'" class="comment-hint">
            帖子当前状态不可评论。
          </p>
          <p v-else class="comment-hint">当前账户没有评论权限。</p>
        </div>
      </section>
    </template>
  </div>
</template>

<style scoped>
.post-detail-page {
  display: flex;
  flex-direction: column;
  gap: 18px;
  max-width: 900px;
  margin: 0 auto;
}

.detail-nav {
  font-size: 13px;
}

.post-article {
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 24px 26px;
  border: 1px solid var(--border);
  border-radius: 16px;
  background: var(--surface);
  box-shadow: var(--shadow);
}

.post-header {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.post-badges {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.badge {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 9px;
  border-radius: 999px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 11px;
  font-weight: 600;
  text-decoration: none;
  white-space: nowrap;
}

.badge--pin {
  background: rgba(239, 68, 68, 0.12);
  color: #ef4444;
}

.badge--featured {
  background: rgba(245, 158, 11, 0.14);
  color: #f59e0b;
}

.badge--hidden {
  background: rgba(245, 158, 11, 0.14);
  color: #f59e0b;
}

.badge--deleted {
  background: rgba(239, 68, 68, 0.12);
  color: #ef4444;
}

.post-header h1 {
  font-size: clamp(24px, 4vw, 32px);
  line-height: 1.3;
}

.post-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  color: var(--text-muted);
  font-size: 12px;
}

.post-meta a {
  color: var(--text-muted);
  font-weight: 600;
  text-decoration: none;
}

.post-meta a:hover {
  color: var(--accent);
}

.moderation-note {
  padding: 10px 14px;
  border-left: 3px solid #f59e0b;
  border-radius: 0 8px 8px 0;
  background: rgba(245, 158, 11, 0.12);
  color: var(--text);
  font-size: 13px;
}

.notice,
.alert {
  padding: 10px 14px;
  border-radius: 10px;
  font-size: 13px;
}

.notice {
  background: var(--accent-10);
  color: var(--accent);
}

.alert--error {
  background: rgba(239, 68, 68, 0.1);
  color: #ef4444;
}

.post-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.moderation-bar {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 14px;
  border: 1px dashed var(--border);
  border-radius: 12px;
  background: var(--surface-strong);
}

.moderation-bar h2 {
  font-size: 14px;
}

.moderation-controls {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.note-input {
  flex: 1;
  min-width: 180px;
  padding: 7px 10px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface);
  color: var(--text);
  font: inherit;
  font-size: 13px;
  outline: 0;
}

.note-input:focus {
  border-color: var(--accent);
}

.post-content {
  padding-top: 8px;
  border-top: 1px solid var(--border);
}

.comments-section {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 22px 24px;
  border: 1px solid var(--border);
  border-radius: 16px;
  background: var(--surface);
  box-shadow: var(--shadow);
}

.comments-section h2 {
  font-size: 20px;
}

.comments-section h2 small {
  color: var(--text-muted);
  font-size: 13px;
  font-weight: 500;
}

.comment-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.comment-item {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface-strong);
}

.comment-item--muted {
  opacity: 0.72;
}

.comment-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
  font-size: 12px;
}

.comment-author {
  color: var(--text);
  font-weight: 600;
}

.comment-author a {
  color: var(--text);
  text-decoration: none;
}

.comment-author a:hover {
  color: var(--accent);
}

.comment-time {
  color: var(--text-muted);
}

.comment-status {
  padding: 1px 8px;
  border-radius: 999px;
  background: rgba(245, 158, 11, 0.14);
  color: #f59e0b;
  font-weight: 600;
}

.comment-body {
  color: var(--text);
  font-size: 14px;
  line-height: 1.7;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.comment-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.comments-empty {
  padding: 18px 0;
  font-size: 13px;
  text-align: center;
}

.comment-form {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.comment-form textarea {
  width: 100%;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  font-size: 14px;
  line-height: 1.6;
  outline: 0;
  resize: vertical;
}

.comment-form textarea:focus {
  border-color: var(--accent);
}

.comment-form__footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  color: var(--text-muted);
  font-size: 12px;
}

.comment-hint {
  font-size: 13px;
}

.loading {
  padding: 32px 0;
  color: var(--text-muted);
  font-size: 14px;
  text-align: center;
}

@media (max-width: 640px) {
  .post-article,
  .comments-section {
    padding: 18px 16px;
  }
}
</style>
