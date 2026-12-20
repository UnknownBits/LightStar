<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Card from '@/components/Card.vue'
import UButton from '@/components/UButton.vue'
import ULink from '@/components/ULink.vue'
import {
  ApiError,
  api,
  type PostCategory,
  type PostDetail,
} from '@/api'

const route = useRoute()
const router = useRouter()

const postId = computed(() => {
  const raw = route.params.id
  return Array.isArray(raw) ? (raw[0] ?? '') : (raw ?? '')
})
const isEdit = computed(() => Boolean(postId.value))

const categories = ref<PostCategory[]>([])
const post = ref<PostDetail | null>(null)
const loading = ref(true)
const saving = ref(false)
const loadFailed = ref(false)
const canEdit = ref(true)
const error = ref('')

const form = reactive({
  category_id: '',
  title: '',
  content: '',
})

interface CategoryOption {
  id: string
  label: string
  disabled: boolean
}

const categoryOptions = computed<CategoryOption[]>(() => {
  const options: CategoryOption[] = categories.value
    .filter((item) => item.is_active)
    .map((item) => ({
      id: item.id,
      label: `${item.icon ? `${item.icon} ` : ''}${item.name}`,
      // 编辑时允许保持原板块不变（即使账户当前不满足该板块额外权限）。
      disabled: !item.can_post && item.id !== post.value?.category.id,
    }))
  const current = post.value?.category
  if (current && !options.some((item) => item.id === current.id)) {
    options.push({
      id: current.id,
      label: `${current.icon ? `${current.icon} ` : ''}${current.name}（已停用，仅保留当前板块）`,
      disabled: false,
    })
  }
  return options
})

async function load() {
  loading.value = true
  loadFailed.value = false
  canEdit.value = true
  error.value = ''
  post.value = null
  form.category_id = ''
  form.title = ''
  form.content = ''
  try {
    const categoryTask = api.postCategories()
    if (isEdit.value) {
      const [categoryResult, detail] = await Promise.all([
        categoryTask,
        api.getPost(postId.value),
      ])
      categories.value = categoryResult.categories
      post.value = detail.post
      form.category_id = detail.post.category.id
      form.title = detail.post.title
      form.content = detail.post.content
      canEdit.value = detail.capabilities.can_edit
      if (!detail.capabilities.can_edit) {
        error.value = '当前帖子状态不可编辑，或你不是这篇帖子的作者。'
      }
    } else {
      const categoryResult = await categoryTask
      categories.value = categoryResult.categories
      const firstPostable = categoryResult.categories.find((item) => item.can_post)
      form.category_id = firstPostable?.id ?? ''
    }
  } catch (err) {
    loadFailed.value = true
    if (err instanceof ApiError && err.status === 404) {
      error.value = '帖子不存在，可能已被隐藏或删除。'
    } else {
      error.value = err instanceof ApiError ? err.message : '加载帖子编辑页失败'
    }
  } finally {
    loading.value = false
  }
}

async function save() {
  if (saving.value) return
  error.value = ''
  const title = form.title.trim()
  const content = form.content.trim()
  if (!form.category_id) {
    error.value = '请选择板块'
    return
  }
  if (!title) {
    error.value = '请输入标题'
    return
  }
  if (title.length > 120) {
    error.value = '标题不能超过 120 个字符'
    return
  }
  if (!content) {
    error.value = '请输入正文'
    return
  }
  if (content.length > 50_000) {
    error.value = '正文不能超过 50000 个字符'
    return
  }

  saving.value = true
  try {
    if (isEdit.value && post.value) {
      const payload: { category_id?: string; title?: string; content?: string } = {}
      if (form.category_id !== post.value.category.id) payload.category_id = form.category_id
      if (title !== post.value.title) payload.title = title
      if (content !== post.value.content) payload.content = content
      if (Object.keys(payload).length === 0) {
        await router.push(`/posts/${post.value.id}`)
        return
      }
      await api.updatePost(post.value.id, payload)
      await router.push(`/posts/${post.value.id}`)
    } else {
      const result = await api.createPost({
        category_id: form.category_id,
        title,
        content,
      })
      await router.push(`/posts/${result.post.id}`)
    }
  } catch (err) {
    error.value =
      err instanceof ApiError
        ? err.message
        : isEdit.value
          ? '保存帖子失败'
          : '发布帖子失败'
  } finally {
    saving.value = false
  }
}

watch(
  postId,
  () => {
    void load()
  },
  { immediate: true },
)
</script>

<template>
  <div class="editor-page">
    <div class="editor-nav">
      <ULink :to="isEdit ? `/posts/${postId}` : '/posts'">
        ← {{ isEdit ? '返回帖子详情' : '返回帖子列表' }}
      </ULink>
    </div>

    <Card :title="isEdit ? '编辑帖子' : '发布帖子'" icon="✏️">
      <p class="intro">
        支持 Markdown 语法（标题、列表、引用、代码块、链接与图片）。
        正文保存原始 Markdown，展示时由服务端实时清洗渲染。
      </p>

      <div v-if="loading" class="loading">正在加载…</div>
      <template v-else>
        <div v-if="error" class="alert" role="alert">{{ error }}</div>

        <div v-if="!loadFailed && canEdit" class="editor-form">
          <div class="field">
            <label for="post-category">板块</label>
            <select id="post-category" v-model="form.category_id" :disabled="saving">
              <option value="" disabled>请选择板块</option>
              <option
                v-for="item in categoryOptions"
                :key="item.id"
                :value="item.id"
                :disabled="item.disabled"
              >
                {{ item.label }}{{ item.disabled ? '（无发帖权限）' : '' }}
              </option>
            </select>
            <small>没有可选板块时，说明当前账户缺少发帖权限。</small>
          </div>

          <div class="field">
            <label for="post-title">标题</label>
            <input
              id="post-title"
              v-model="form.title"
              type="text"
              maxlength="120"
              placeholder="用一句话概括你的帖子"
              :disabled="saving"
            >
            <small>{{ form.title.length }} / 120</small>
          </div>

          <div class="field">
            <label for="post-content">正文（Markdown）</label>
            <textarea
              id="post-content"
              v-model="form.content"
              rows="16"
              maxlength="50000"
              placeholder="写下你的内容…"
              :disabled="saving"
            />
            <small>{{ form.content.length }} / 50000</small>
          </div>

          <div class="editor-actions">
            <UButton :disabled="saving || loading" @click="save">
              {{ saving ? '提交中…' : isEdit ? '保存修改' : '发布帖子' }}
            </UButton>
            <UButton
              outline
              :disabled="saving"
              @click="router.push(isEdit ? `/posts/${postId}` : '/posts')"
            >
              取消
            </UButton>
          </div>
        </div>
      </template>
    </Card>
  </div>
</template>

<style scoped>
.editor-page {
  display: flex;
  flex-direction: column;
  gap: 14px;
  max-width: 900px;
  margin: 0 auto;
}

.editor-nav {
  font-size: 13px;
}

.intro {
  font-size: 13px;
}

.alert {
  padding: 10px 14px;
  border-radius: 10px;
  background: rgba(239, 68, 68, 0.1);
  color: #ef4444;
  font-size: 13px;
}

.editor-form {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.field label {
  color: var(--text-muted);
  font-size: 12px;
  font-weight: 600;
}

.field input,
.field select,
.field textarea {
  width: 100%;
  padding: 9px 11px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  font-size: 14px;
  outline: 0;
}

.field textarea {
  line-height: 1.7;
  resize: vertical;
}

.field input:focus,
.field select:focus,
.field textarea:focus {
  border-color: var(--accent);
}

.field small {
  align-self: flex-end;
  color: var(--text-muted);
  font-size: 11px;
}

.editor-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
}

.loading {
  padding: 24px 0;
  color: var(--text-muted);
  font-size: 14px;
  text-align: center;
}
</style>
