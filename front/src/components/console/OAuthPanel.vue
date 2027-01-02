<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import Card from '@/components/ui/Card.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UBadge from '@/components/ui/UBadge.vue'
import UButton from '@/components/ui/UButton.vue'
import UDivider from '@/components/ui/UDivider.vue'
import UField from '@/components/ui/UField.vue'
import UInput from '@/components/ui/UInput.vue'
import ULoading from '@/components/ui/ULoading.vue'
import USelect from '@/components/ui/USelect.vue'
import USwitch from '@/components/ui/USwitch.vue'
import UTextarea from '@/components/ui/UTextarea.vue'
import {
  ApiError,
  api,
  type OAuthProviderSettingsUpdate,
  type OAuthProviderSettingsView,
} from '@/api'

type TenantMode = 'common' | 'consumers' | 'organizations' | 'custom'

const error = ref('')
const notice = ref('')
const loading = ref(true)
const saving = ref(false)
const provider = ref<OAuthProviderSettingsView | null>(null)

const form = reactive({
  enabled: false,
  client_id: '',
  client_secret: '',
  tenantMode: 'common' as TenantMode,
  tenantCustom: '',
  redirect_uri: '',
  allowed_tenants: '',
})

const callbackPlaceholder = computed(() => {
  if (typeof window === 'undefined') return '/api/auth/microsoft/callback'
  return `${window.location.origin}/api/auth/microsoft/callback`
})

const updatedAtText = computed(() => {
  const value = provider.value?.updated_at
  return value ? new Date(value).toLocaleString() : ''
})

const updatedByText = computed(() => {
  const id = provider.value?.updated_by
  return id ? id.slice(0, 8) : ''
})

function splitTenant(tenant: string): { mode: TenantMode; custom: string } {
  const value = tenant.trim()
  if (value === 'common' || value === 'consumers' || value === 'organizations') {
    return { mode: value, custom: '' }
  }
  return { mode: 'custom', custom: value }
}

function applyProvider(data: OAuthProviderSettingsView) {
  provider.value = data
  form.enabled = data.enabled
  form.client_id = data.client_id ?? ''
  // 密钥从不回显：每次加载后都清空输入框。
  form.client_secret = ''
  form.redirect_uri = data.redirect_uri ?? ''
  form.allowed_tenants = data.allowed_tenants ?? ''
  const tenant = splitTenant(data.tenant ?? 'common')
  form.tenantMode = tenant.mode
  form.tenantCustom = tenant.custom
}

async function load() {
  error.value = ''
  notice.value = ''
  loading.value = true
  try {
    const result = await api.oauthSettings()
    const microsoft =
      result.providers.find((item) => item.provider === 'microsoft') ?? result.providers[0]
    if (microsoft) {
      applyProvider(microsoft)
    } else {
      provider.value = null
    }
  } catch (err) {
    provider.value = null
    error.value = err instanceof ApiError ? err.message : '加载第三方登录配置失败'
  } finally {
    loading.value = false
  }
}

async function save() {
  if (!provider.value) return
  error.value = ''
  notice.value = ''
  saving.value = true
  try {
    const payload: OAuthProviderSettingsUpdate = {
      enabled: form.enabled,
      client_id: form.client_id.trim(),
      tenant: form.tenantMode === 'custom' ? form.tenantCustom.trim() : form.tenantMode,
      redirect_uri: form.redirect_uri.trim(),
      allowed_tenants: form.allowed_tenants.trim(),
    }
    // 留空表示不修改已保存的密钥：省略字段而不是传空字符串（空字符串会清除密钥）。
    const secret = form.client_secret.trim()
    if (secret) payload.client_secret = secret

    applyProvider(await api.updateOAuthSettings(provider.value.provider, payload))
    notice.value = '第三方登录配置已保存（客户端密钥不会回显，留空表示保持不变）。'
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '保存第三方登录配置失败'
  } finally {
    saving.value = false
  }
}

onMounted(() => {
  void load()
})
</script>

<template>
  <Card title="第三方登录" icon="🔐">
    <p class="intro">
      配置 Microsoft（Entra ID / 个人 Microsoft 账户）OAuth 登录参数。客户端密钥加密保存在服务端，
      保存后不会再次显示；当前版本先提供配置管理，微软登录流程尚未接入。
    </p>

    <UAlert v-if="error" variant="error" class="oauth-alert">{{ error }}</UAlert>
    <UAlert v-if="notice" variant="info" class="oauth-alert">{{ notice }}</UAlert>

    <ULoading v-if="loading" text="正在加载第三方登录配置…" />

    <template v-else-if="provider">
      <div class="oauth-status">
        <UBadge :tone="provider.enabled ? 'success' : 'neutral'">
          {{ provider.enabled ? '已启用' : '未启用' }}
        </UBadge>
        <UBadge :tone="provider.client_secret_set ? 'success' : 'warning'">
          {{ provider.client_secret_set ? '客户端密钥已设置' : '客户端密钥未设置' }}
        </UBadge>
        <span v-if="updatedAtText" class="oauth-meta">
          最近保存：{{ updatedAtText }}<template v-if="updatedByText">（操作者 {{ updatedByText }}）</template>
        </span>
      </div>

      <UDivider text="Microsoft OAuth 配置" />

      <div class="form-grid oauth-grid">
        <UField label="启用 Microsoft 登录">
          <USwitch
            v-model="form.enabled"
            checked-label="已启用"
            unchecked-label="未启用"
          />
        </UField>
        <UField label="服务商">
          <div class="provider-name">Microsoft（Entra ID）</div>
        </UField>

        <UField
          label="客户端 ID"
          for-id="oauth-client-id"
          hint="Azure 应用注册中的应用程序（客户端）ID。"
        >
          <UInput
            id="oauth-client-id"
            v-model="form.client_id"
            type="text"
            placeholder="00000000-0000-0000-0000-000000000000"
            autocomplete="off"
          />
        </UField>
        <UField
          for-id="oauth-client-secret"
          :hint="
            provider.client_secret_set
              ? '已保存密钥，不会回显；留空保持不变，输入新值则覆盖。'
              : '保存后不会回显，请妥善保管。'
          "
        >
          <template #label>
            客户端密钥 {{ provider.client_secret_set ? '（已设置）' : '（未设置）' }}
          </template>
          <UInput
            id="oauth-client-secret"
            v-model="form.client_secret"
            type="password"
            placeholder="输入新的客户端密钥"
            autocomplete="new-password"
          />
        </UField>

        <UField
          label="租户范围"
          for-id="oauth-tenant"
          hint="决定允许哪些 Microsoft 账户登录。"
        >
          <USelect id="oauth-tenant" v-model="form.tenantMode">
            <option value="common">common（组织 + 个人账户）</option>
            <option value="consumers">consumers（仅个人 Microsoft 账户）</option>
            <option value="organizations">organizations（仅工作 / 学校账户）</option>
            <option value="custom">指定租户 ID</option>
          </USelect>
        </UField>
        <UField
          v-if="form.tenantMode === 'custom'"
          label="租户 ID"
          for-id="oauth-tenant-custom"
          hint="Azure 门户中的目录（租户）ID。"
        >
          <UInput
            id="oauth-tenant-custom"
            v-model="form.tenantCustom"
            type="text"
            placeholder="00000000-0000-0000-0000-000000000000"
            autocomplete="off"
          />
        </UField>

        <UField
          label="回调地址"
          for-id="oauth-redirect-uri"
          class="form-grid__wide"
          hint="必须与 Azure 应用注册中的重定向 URI 完全一致；生产环境必须使用 HTTPS，本地 localhost 可用 HTTP。"
        >
          <UInput
            id="oauth-redirect-uri"
            v-model="form.redirect_uri"
            type="url"
            :placeholder="callbackPlaceholder"
            autocomplete="off"
          />
        </UField>

        <UField
          label="允许的租户"
          for-id="oauth-allowed-tenants"
          class="form-grid__wide"
          hint="可选：逗号分隔的租户 ID 白名单，留空表示不额外限制；个人账户租户固定为 9188040d-6c67-4c5b-b112-36a304b66dad。"
        >
          <UTextarea
            id="oauth-allowed-tenants"
            v-model="form.allowed_tenants"
            rows="2"
            placeholder="租户 ID，多个用逗号分隔"
          />
        </UField>
      </div>

      <div class="panel-actions">
        <UButton :disabled="saving || loading" @click="save">
          {{ saving ? '保存中…' : '保存配置' }}
        </UButton>
        <UButton outline :disabled="saving || loading" @click="load">重新加载</UButton>
      </div>
    </template>

    <div v-else class="oauth-empty">
      <UAlert
        v-if="!error"
        variant="warning"
        message="未找到 Microsoft 第三方登录配置，请确认数据库迁移已执行。"
      />
      <UButton outline :disabled="loading" @click="load">重新加载</UButton>
    </div>
  </Card>
</template>

<style scoped>
.oauth-alert {
  margin: 12px 0;
}

.intro {
  font-size: 13px;
}

.oauth-status {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-top: 12px;
}

.oauth-meta {
  color: var(--text-muted);
  font-size: 12px;
}

.oauth-grid {
  margin: 14px 0;
}

.provider-name {
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface-strong);
  color: var(--text-muted);
  font-size: 14px;
}

.oauth-empty {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 12px;
  margin-top: 12px;
}
</style>
