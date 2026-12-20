<script setup lang="ts">
import type { PostSummary } from '@/api'
import UBadge from '@/components/ui/UBadge.vue'
import ULink from '@/components/ui/ULink.vue'
import { formatPostTime, postStatusLabel, postStatusTone } from '@/utils/posts'

defineProps<{
  post: PostSummary
}>()
</script>

<template>
  <article class="post-card" :class="{ 'post-card--pinned': post.pinned }">
    <div class="post-card__badges">
      <UBadge>
        <span aria-hidden="true">{{ post.category.icon }}</span>
        {{ post.category.name }}
      </UBadge>
      <UBadge v-if="post.pinned" tone="danger">置顶</UBadge>
      <UBadge v-if="post.featured" tone="warning">精华</UBadge>
      <UBadge v-if="post.comments_locked">评论已锁定</UBadge>
      <UBadge v-if="post.status !== 'published'" :tone="postStatusTone(post.status)">
        {{ postStatusLabel(post.status) }}
      </UBadge>
    </div>

    <h3 class="post-card__title">
      <RouterLink :to="`/posts/${post.id}`">{{ post.title }}</RouterLink>
    </h3>

    <p class="post-card__excerpt">{{ post.excerpt || '（暂无摘要）' }}</p>

    <div class="post-card__meta">
      <span class="post-card__author">
        <ULink v-if="post.author.id" :to="`/user/${post.author.id}`" type="muted">
          {{ post.author.display_name }}
        </ULink>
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
</style>
