<script setup lang="ts">
import type { PostSummary } from '@/api'
import { formatPostTime, postStatusLabel } from '@/utils/posts'

defineProps<{
  post: PostSummary
}>()
</script>

<template>
  <article class="post-card" :class="{ 'post-card--pinned': post.pinned }">
    <div class="post-card__badges">
      <span class="post-card__badge post-card__badge--category">
        <span aria-hidden="true">{{ post.category.icon }}</span>
        {{ post.category.name }}
      </span>
      <span v-if="post.pinned" class="post-card__badge post-card__badge--pin">置顶</span>
      <span v-if="post.featured" class="post-card__badge post-card__badge--featured">精华</span>
      <span v-if="post.comments_locked" class="post-card__badge">评论已锁定</span>
      <span
        v-if="post.status !== 'published'"
        class="post-card__badge"
        :class="`post-card__badge--${post.status}`"
      >
        {{ postStatusLabel(post.status) }}
      </span>
    </div>

    <h3 class="post-card__title">
      <RouterLink :to="`/posts/${post.id}`">{{ post.title }}</RouterLink>
    </h3>

    <p class="post-card__excerpt">{{ post.excerpt || '（暂无摘要）' }}</p>

    <div class="post-card__meta">
      <span class="post-card__author">
        <RouterLink v-if="post.author.id" :to="`/user/${post.author.id}`">
          {{ post.author.display_name }}
        </RouterLink>
        <span v-else>{{ post.author.display_name }}</span>
      </span>
      <span>{{ formatPostTime(post.created_at) }}</span>
      <span>💬 {{ post.comment_count }}</span>
    </div>
  </article>
</template>

<style scoped>
.post-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 18px 20px;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: var(--surface);
  box-shadow: var(--shadow);
  transition: border-color 0.2s ease, transform 0.2s ease;
}

.post-card:hover {
  border-color: var(--accent);
  transform: translateY(-2px);
}

.post-card--pinned {
  border-left: 3px solid var(--accent);
}

.post-card__badges {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}

.post-card__badge {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 9px;
  border-radius: 999px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 11px;
  font-weight: 600;
  white-space: nowrap;
}

.post-card__badge--pin {
  background: rgba(239, 68, 68, 0.12);
  color: #ef4444;
}

.post-card__badge--featured {
  background: rgba(245, 158, 11, 0.14);
  color: #f59e0b;
}

.post-card__badge--hidden {
  background: rgba(245, 158, 11, 0.14);
  color: #f59e0b;
}

.post-card__badge--deleted {
  background: rgba(239, 68, 68, 0.12);
  color: #ef4444;
}

.post-card__title {
  font-size: 18px;
  line-height: 1.4;
}

.post-card__title a {
  color: var(--text);
  text-decoration: none;
  transition: color 0.2s ease;
}

.post-card__title a:hover {
  color: var(--accent);
}

.post-card__excerpt {
  display: -webkit-box;
  overflow: hidden;
  color: var(--text-muted);
  font-size: 13px;
  line-height: 1.7;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.post-card__meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px;
  margin-top: auto;
  color: var(--text-muted);
  font-size: 12px;
}

.post-card__author a {
  color: var(--text-muted);
  font-weight: 600;
  text-decoration: none;
}

.post-card__author a:hover {
  color: var(--accent);
}
</style>
