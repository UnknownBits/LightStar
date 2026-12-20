<script setup lang="ts">
/**
 * 服务端已按白名单清洗的 Markdown HTML。
 * 原始 HTML 被禁用，链接与图片协议受服务端限制，因此这里可以安全地使用 v-html。
 */
defineProps<{
  html: string
}>()
</script>

<template>
  <div class="markdown-content" v-html="html" />
</template>

<style scoped>
.markdown-content {
  color: var(--text);
  font-size: 15px;
  line-height: 1.8;
  overflow-wrap: anywhere;
}

.markdown-content :deep(> :first-child) {
  margin-top: 0;
}

.markdown-content :deep(> :last-child) {
  margin-bottom: 0;
}

.markdown-content :deep(h1),
.markdown-content :deep(h2),
.markdown-content :deep(h3),
.markdown-content :deep(h4) {
  margin: 1.4em 0 0.6em;
  color: var(--text);
  line-height: 1.35;
}

.markdown-content :deep(h1) { font-size: 26px; }
.markdown-content :deep(h2) { font-size: 22px; }
.markdown-content :deep(h3) { font-size: 18px; }
.markdown-content :deep(h4) { font-size: 16px; }

.markdown-content :deep(p),
.markdown-content :deep(ul),
.markdown-content :deep(ol),
.markdown-content :deep(blockquote),
.markdown-content :deep(pre),
.markdown-content :deep(table) {
  margin: 0.9em 0;
}

.markdown-content :deep(p) {
  color: var(--text);
}

.markdown-content :deep(ul),
.markdown-content :deep(ol) {
  padding-left: 1.5em;
  color: var(--text);
}

.markdown-content :deep(li + li) {
  margin-top: 0.25em;
}

.markdown-content :deep(a) {
  color: var(--accent);
  text-decoration: underline;
}

.markdown-content :deep(blockquote) {
  padding: 8px 14px;
  border-left: 3px solid var(--accent);
  border-radius: 0 8px 8px 0;
  background: var(--accent-10);
  color: var(--text-muted);
}

.markdown-content :deep(code) {
  padding: 2px 6px;
  border-radius: 6px;
  background: var(--surface-strong);
  color: var(--text);
  font-size: 0.9em;
}

.markdown-content :deep(pre) {
  overflow-x: auto;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface-strong);
}

.markdown-content :deep(pre code) {
  padding: 0;
  background: transparent;
}

.markdown-content :deep(img) {
  max-width: 100%;
  height: auto;
  border-radius: 10px;
}

.markdown-content :deep(table) {
  display: block;
  overflow-x: auto;
  border-collapse: collapse;
}

.markdown-content :deep(th),
.markdown-content :deep(td) {
  padding: 6px 12px;
  border: 1px solid var(--border);
  text-align: left;
}

.markdown-content :deep(th) {
  background: var(--surface-strong);
}

.markdown-content :deep(hr) {
  margin: 1.4em 0;
  border: 0;
  border-top: 1px solid var(--border);
}
</style>
