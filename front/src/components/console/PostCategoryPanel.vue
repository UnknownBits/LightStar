<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import Card from '@/components/Card.vue'
import UButton from '@/components/UButton.vue'
import { ApiError, api, type PostCategory } from '@/api'

const categories = ref<PostCategory[]>([])
const loading = ref(true)
const error = ref('')
const notice = ref('')

const creating = ref(false)
const createForm = reactive({
  slug: '',
  name: '',
  description: '',
  icon: '',
  required_permission: '',
  sort_order: 100,
  is_active: true,
})

const editingId = ref('')
const savingEdit = ref(false)
const togglingId = ref('')
const editForm = reactive({
  name: '',
  description: '',
  icon: '',
  required_permission: '',
  sort_order: 100,
  is_active: true,
})

const SLUG_PATTERN = /^[a-z0-9][a-z0-9-]{0,31}$/

function clearMessages() {
  error.value = ''
  notice.value = ''
}

async function load() {
  loading.value = true
  try {
    categories.value = (await api.adminPostCategories()).categories
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '加载板块列表失败'
  } finally {
    loading.value = false
  }
}

function resetCreateForm() {
  createForm.slug = ''
  createForm.name = ''
  createForm.description = ''
  createForm.icon = ''
  createForm.required_permission = ''
  createForm.sort_order = 100
  createForm.is_active = true
}

async function createCategory() {
  if (creating.value) return
  clearMessages()
  const slug = createForm.slug.trim()
  const name = createForm.name.trim()
  if (!SLUG_PATTERN.test(slug)) {
    error.value = 'slug 只能由小写字母、数字和连字符组成，以字母或数字开头，最长 32 个字符'
    return
  }
  if (!name) {
    error.value = '请输入板块名称'
    return
  }
  if (name.length > 30) {
    error.value = '板块名称不能超过 30 个字符'
    return
  }
  creating.value = true
  try {
    const result = await api.createPostCategory({
      slug,
      name,
      description: createForm.description.trim(),
      icon: createForm.icon.trim(),
      required_permission: createForm.required_permission.trim() || null,
      sort_order: Number(createForm.sort_order) || 0,
      is_active: createForm.is_active,
    })
    notice.value = `已创建板块「${result.category.name}」`
    resetCreateForm()
    await load()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '创建板块失败'
  } finally {
    creating.value = false
  }
}

function startEdit(category: PostCategory) {
  clearMessages()
  editingId.value = category.id
  editForm.name = category.name
  editForm.description = category.description
  editForm.icon = category.icon
  editForm.required_permission = category.required_permission ?? ''
  editForm.sort_order = category.sort_order
  editForm.is_active = category.is_active
}

function cancelEdit() {
  editingId.value = ''
}

async function saveEdit(category: PostCategory) {
  clearMessages()
  const name = editForm.name.trim()
  if (!name) {
    error.value = '请输入板块名称'
    return
  }
  if (name.length > 30) {
    error.value = '板块名称不能超过 30 个字符'
    return
  }
  savingEdit.value = true
  try {
    const result = await api.updatePostCategory(category.id, {
      name,
      description: editForm.description.trim(),
      icon: editForm.icon.trim(),
      required_permission: editForm.required_permission.trim() || null,
      sort_order: Number(editForm.sort_order) || 0,
      is_active: editForm.is_active,
    })
    notice.value = `已更新板块「${result.category.name}」`
    editingId.value = ''
    await load()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '更新板块失败'
  } finally {
    savingEdit.value = false
  }
}

async function toggleActive(category: PostCategory) {
  clearMessages()
  togglingId.value = category.id
  try {
    const result = await api.updatePostCategory(category.id, {
      is_active: !category.is_active,
    })
    notice.value = result.category.is_active
      ? `已启用板块「${result.category.name}」`
      : `已停用板块「${result.category.name}」（已有帖子仍可公开阅读，但不能再发帖或迁入）`
    await load()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '切换板块状态失败'
  } finally {
    togglingId.value = ''
  }
}

onMounted(() => {
  void load()
})
</script>

<template>
  <div class="category-panel">
    <Card title="创建板块" icon="➕">
      <p class="intro">
        slug 用于链接与筛选，创建后不可修改；停用板块不会隐藏已有帖子，只是不再允许新发帖或迁入。
        「额外权限要求」留空表示仅需 post:create，例如公告板块可填写 post:announce。
      </p>
      <div v-if="error" class="alert" role="alert">{{ error }}</div>
      <div v-if="notice" class="notice" role="status">{{ notice }}</div>

      <form class="category-grid" @submit.prevent="createCategory">
        <div class="field">
          <label for="cat-slug">slug</label>
          <input
            id="cat-slug"
            v-model="createForm.slug"
            type="text"
            maxlength="32"
            placeholder="例如 event"
            :disabled="creating"
          >
        </div>
        <div class="field">
          <label for="cat-name">名称</label>
          <input
            id="cat-name"
            v-model="createForm.name"
            type="text"
            maxlength="30"
            placeholder="板块名称"
            :disabled="creating"
          >
        </div>
        <div class="field">
          <label for="cat-icon">图标（最多 16 字）</label>
          <input
            id="cat-icon"
            v-model="createForm.icon"
            type="text"
            maxlength="16"
            placeholder="例如 🎉"
            :disabled="creating"
          >
        </div>
        <div class="field">
          <label for="cat-sort">排序值（越小越靠前）</label>
          <input
            id="cat-sort"
            v-model.number="createForm.sort_order"
            type="number"
            :disabled="creating"
          >
        </div>
        <div class="field field--wide">
          <label for="cat-desc">说明（最多 200 字）</label>
          <input
            id="cat-desc"
            v-model="createForm.description"
            type="text"
            maxlength="200"
            placeholder="板块说明"
            :disabled="creating"
          >
        </div>
        <div class="field">
          <label for="cat-perm">额外权限要求（可选）</label>
          <input
            id="cat-perm"
            v-model="createForm.required_permission"
            type="text"
            list="post-category-permissions"
            placeholder="留空表示仅需 post:create"
            :disabled="creating"
          >
        </div>
        <div class="field">
          <label>初始状态</label>
          <label class="switch-line">
            <input v-model="createForm.is_active" type="checkbox" :disabled="creating">
            <span>{{ createForm.is_active ? '启用' : '停用' }}</span>
          </label>
        </div>
        <div class="field--actions">
          <UButton size="small" native-type="submit" :disabled="creating || loading">
            {{ creating ? '创建中…' : '创建板块' }}
          </UButton>
        </div>
      </form>
    </Card>

    <Card v-if="editingId" title="编辑板块" icon="✏️">
      <template v-for="category in categories" :key="category.id">
        <form
          v-if="category.id === editingId"
          class="category-grid"
          @submit.prevent="saveEdit(category)"
        >
          <div class="field">
            <label>slug（不可修改）</label>
            <input :value="category.slug" type="text" disabled>
          </div>
          <div class="field">
            <label>名称</label>
            <input v-model="editForm.name" type="text" maxlength="30" :disabled="savingEdit">
          </div>
          <div class="field">
            <label>图标（最多 16 字）</label>
            <input v-model="editForm.icon" type="text" maxlength="16" :disabled="savingEdit">
          </div>
          <div class="field">
            <label>排序值（越小越靠前）</label>
            <input v-model.number="editForm.sort_order" type="number" :disabled="savingEdit">
          </div>
          <div class="field field--wide">
            <label>说明（最多 200 字）</label>
            <input v-model="editForm.description" type="text" maxlength="200" :disabled="savingEdit">
          </div>
          <div class="field">
            <label>额外权限要求（留空表示无）</label>
            <input
              v-model="editForm.required_permission"
              type="text"
              list="post-category-permissions"
              placeholder="留空表示仅需 post:create"
              :disabled="savingEdit"
            >
          </div>
          <div class="field">
            <label>状态</label>
            <label class="switch-line">
              <input v-model="editForm.is_active" type="checkbox" :disabled="savingEdit">
              <span>{{ editForm.is_active ? '启用' : '停用' }}</span>
            </label>
          </div>
          <div class="field--actions">
            <UButton size="small" native-type="submit" :disabled="savingEdit">
              {{ savingEdit ? '保存中…' : '保存修改' }}
            </UButton>
            <UButton size="small" outline :disabled="savingEdit" @click="cancelEdit">
              取消
            </UButton>
          </div>
        </form>
      </template>
    </Card>

    <datalist id="post-category-permissions">
      <option value="post:announce" />
      <option value="post:moderate" />
      <option value="post:create" />
    </datalist>

    <Card title="全部板块" icon="🗂️">
      <div v-if="loading" class="loading">正在加载板块…</div>
      <div v-else class="table-scroll">
        <table>
          <thead>
            <tr>
              <th>板块</th>
              <th>说明</th>
              <th>额外权限</th>
              <th>排序</th>
              <th>状态</th>
              <th>操作</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="category in categories" :key="category.id">
              <td class="cell-name">
                <strong>{{ category.icon }} {{ category.name }}</strong>
                <small>{{ category.slug }}</small>
              </td>
              <td class="cell-desc">{{ category.description || '—' }}</td>
              <td>
                <code v-if="category.required_permission">
                  {{ category.required_permission }}
                </code>
                <span v-else>—</span>
              </td>
              <td>{{ category.sort_order }}</td>
              <td>
                <span
                  class="status-badge"
                  :class="category.is_active ? 'status-badge--active' : 'status-badge--disabled'"
                >
                  {{ category.is_active ? '启用' : '停用' }}
                </span>
              </td>
              <td>
                <div class="row-actions">
                  <UButton size="small" outline :disabled="savingEdit" @click="startEdit(category)">
                    编辑
                  </UButton>
                  <UButton
                    size="small"
                    :type="category.is_active ? 'warning' : 'success'"
                    outline
                    :disabled="togglingId === category.id"
                    @click="toggleActive(category)"
                  >
                    {{ category.is_active ? '停用' : '启用' }}
                  </UButton>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </Card>
  </div>
</template>

<style scoped>
.category-panel {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.intro {
  font-size: 13px;
}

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

.category-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px;
  margin-top: 14px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.field--wide {
  grid-column: 1 / -1;
}

.field label {
  color: var(--text-muted);
  font-size: 12px;
  font-weight: 600;
}

.field input:not([type='checkbox']) {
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

.field input:not([type='checkbox']):focus {
  border-color: var(--accent);
}

.field input:disabled {
  opacity: 0.65;
}

.switch-line {
  display: flex;
  flex-direction: row;
  align-items: center;
  gap: 8px;
  padding: 6px 0;
  color: var(--text);
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;
}

.switch-line input[type='checkbox'] {
  width: 16px;
  height: 16px;
  flex: 0 0 16px;
  margin: 0;
  accent-color: var(--accent);
  cursor: pointer;
}

.field--actions {
  grid-column: 1 / -1;
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.loading {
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
  min-width: 720px;
  border-collapse: collapse;
  font-size: 13px;
}

th,
td {
  padding: 9px 10px;
  border-bottom: 1px solid var(--border);
  text-align: left;
  vertical-align: middle;
  color: var(--text);
}

th {
  color: var(--text-muted);
  font-size: 12px;
  font-weight: 600;
  white-space: nowrap;
}

.cell-name {
  white-space: nowrap;
}

.cell-name strong {
  display: block;
}

.cell-name small {
  color: var(--text-muted);
  font-size: 11px;
}

.cell-desc {
  max-width: 260px;
  color: var(--text-muted);
  font-size: 12px;
}

code {
  padding: 2px 6px;
  border-radius: 6px;
  background: var(--surface-strong);
  font-size: 12px;
}

.status-badge {
  display: inline-block;
  padding: 2px 9px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  white-space: nowrap;
}

.status-badge--active {
  background: rgba(16, 185, 129, 0.12);
  color: #10b981;
}

.status-badge--disabled {
  background: rgba(239, 68, 68, 0.12);
  color: #ef4444;
}

.row-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

@media (max-width: 720px) {
  .category-grid {
    grid-template-columns: 1fr;
  }
}
</style>
