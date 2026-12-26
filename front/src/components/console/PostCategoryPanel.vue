<script setup lang="ts">
import { onMounted, reactive, ref } from 'vue'
import Card from '@/components/ui/Card.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UAvatar from '@/components/ui/UAvatar.vue'
import UBadge from '@/components/ui/UBadge.vue'
import UButton from '@/components/ui/UButton.vue'
import UEmptyState from '@/components/ui/UEmptyState.vue'
import UField from '@/components/ui/UField.vue'
import UInput from '@/components/ui/UInput.vue'
import ULoading from '@/components/ui/ULoading.vue'
import USwitch from '@/components/ui/USwitch.vue'
import UTable from '@/components/ui/UTable.vue'
import { ApiError, api, type PostCategory } from '@/api'

const categoryColumns = [
  { key: 'name', label: '板块' },
  { key: 'description', label: '说明' },
  { key: 'required_permission', label: '额外权限' },
  { key: 'sort_order', label: '排序', align: 'right' as const },
  { key: 'is_active', label: '状态' },
  { key: 'actions', label: '操作', align: 'right' as const },
]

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
      <UAlert v-if="error" variant="error" class="panel-alert">{{ error }}</UAlert>
      <UAlert v-if="notice" variant="info" class="panel-alert">{{ notice }}</UAlert>

      <form class="form-grid category-grid" @submit.prevent="createCategory">
        <UField label="slug" for-id="cat-slug">
          <UInput
            id="cat-slug"
            v-model="createForm.slug"
            type="text"
            maxlength="32"
            placeholder="例如 event"
            :disabled="creating"
          />
        </UField>
        <UField label="名称" for-id="cat-name">
          <UInput
            id="cat-name"
            v-model="createForm.name"
            type="text"
            maxlength="30"
            placeholder="板块名称"
            :disabled="creating"
          />
        </UField>
        <UField label="图标（最多 16 字）" for-id="cat-icon">
          <UInput
            id="cat-icon"
            v-model="createForm.icon"
            type="text"
            maxlength="16"
            placeholder="例如 🎉"
            :disabled="creating"
          />
        </UField>
        <UField label="排序值（越小越靠前）" for-id="cat-sort">
          <UInput
            id="cat-sort"
            v-model="createForm.sort_order"
            type="number"
            :disabled="creating"
          />
        </UField>
        <UField label="说明（最多 200 字）" for-id="cat-desc" class="form-grid__wide">
          <UInput
            id="cat-desc"
            v-model="createForm.description"
            type="text"
            maxlength="200"
            placeholder="板块说明"
            :disabled="creating"
          />
        </UField>
        <UField label="额外权限要求" for-id="cat-perm" optional>
          <UInput
            id="cat-perm"
            v-model="createForm.required_permission"
            type="text"
            list="post-category-permissions"
            placeholder="留空表示仅需 post:create"
            :disabled="creating"
          />
        </UField>
        <UField label="初始状态">
          <USwitch
            v-model="createForm.is_active"
            checked-label="启用"
            unchecked-label="停用"
            :disabled="creating"
          />
        </UField>
        <div class="form-grid__actions">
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
          class="form-grid category-grid"
          @submit.prevent="saveEdit(category)"
        >
          <UField label="slug（不可修改）" for-id="edit-cat-slug">
            <UInput id="edit-cat-slug" :model-value="category.slug" type="text" disabled />
          </UField>
          <UField label="名称" for-id="edit-cat-name">
            <UInput
              id="edit-cat-name"
              v-model="editForm.name"
              type="text"
              maxlength="30"
              :disabled="savingEdit"
            />
          </UField>
          <UField label="图标（最多 16 字）" for-id="edit-cat-icon">
            <UInput
              id="edit-cat-icon"
              v-model="editForm.icon"
              type="text"
              maxlength="16"
              :disabled="savingEdit"
            />
          </UField>
          <UField label="排序值（越小越靠前）" for-id="edit-cat-sort">
            <UInput
              id="edit-cat-sort"
              v-model="editForm.sort_order"
              type="number"
              :disabled="savingEdit"
            />
          </UField>
          <UField label="说明（最多 200 字）" for-id="edit-cat-desc" class="form-grid__wide">
            <UInput
              id="edit-cat-desc"
              v-model="editForm.description"
              type="text"
              maxlength="200"
              :disabled="savingEdit"
            />
          </UField>
          <UField label="额外权限要求（留空表示无）" for-id="edit-cat-perm">
            <UInput
              id="edit-cat-perm"
              v-model="editForm.required_permission"
              type="text"
              list="post-category-permissions"
              placeholder="留空表示仅需 post:create"
              :disabled="savingEdit"
            />
          </UField>
          <UField label="状态">
            <USwitch
              v-model="editForm.is_active"
              checked-label="启用"
              unchecked-label="停用"
              :disabled="savingEdit"
            />
          </UField>
          <div class="form-grid__actions">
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
      <ULoading v-if="loading" text="正在加载板块…" />
      <template v-else>
        <UTable
          v-if="categories.length"
          :columns="categoryColumns"
          :rows="categories"
          row-key="id"
          min-width="720px"
        >
          <template #cell-name="{ row: category }">
            <div class="cell-identity">
              <UAvatar size="small" class="category-avatar" aria-hidden="true">
                {{ category.icon }}
              </UAvatar>
              <div class="cell-identity__text">
                <div class="cell-identity__title">{{ category.name }}</div>
                <div class="cell-identity__sub">{{ category.slug }}</div>
              </div>
            </div>
          </template>
          <template #cell-description="{ row }">
            <span class="cell-desc">{{ row.description || '—' }}</span>
          </template>
          <template #cell-required_permission="{ row }">
            <code v-if="row.required_permission">{{ row.required_permission }}</code>
            <span v-else class="cell-muted">—</span>
          </template>
          <template #cell-is_active="{ row }">
            <UBadge :tone="row.is_active ? 'success' : 'danger'">
              {{ row.is_active ? '启用' : '停用' }}
            </UBadge>
          </template>
          <template #cell-actions="{ row: category }">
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
          </template>
        </UTable>
        <UEmptyState v-else plain description="暂无板块。" />
        <div v-if="categories.length" class="table-footer">
          <span>共 {{ categories.length }} 个板块</span>
        </div>
      </template>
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

.category-grid {
  margin-top: 14px;
}

.category-avatar {
  font-size: 15px;
}

.cell-desc {
  display: block;
  max-width: 260px;
  color: var(--text-muted);
  font-size: 12px;
}

code {
  display: inline-block;
  padding: 3px 8px;
  border-radius: 6px;
  background: var(--muted-10);
  color: var(--text);
  font-size: 11px;
  line-height: 1.5;
  white-space: nowrap;
}
</style>
