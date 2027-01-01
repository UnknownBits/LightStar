<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRouter } from 'vue-router'
import Card from '@/components/ui/Card.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UButton from '@/components/ui/UButton.vue'
import UField from '@/components/ui/UField.vue'
import UInput from '@/components/ui/UInput.vue'
import ULink from '@/components/ui/ULink.vue'
import UProgress from '@/components/ui/UProgress.vue'
import { ApiError } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const router = useRouter()

const email = ref('')
const displayName = ref('')
const password = ref('')
const confirm = ref('')
const error = ref('')
const submitting = ref(false)

const strength = computed(() => {
  const value = password.value
  if (!value) return { level: 0, label: '至少 8 位字符' }
  let score = 0
  if (value.length >= 8) score += 1
  if (value.length >= 12) score += 1
  if (/[a-zA-Z]/.test(value) && /\d/.test(value)) score += 1
  if (/[^a-zA-Z0-9]/.test(value)) score += 1
  const labels = ['太短了', '偏弱', '一般', '不错', '很强']
  return { level: Math.min(score, 4), label: labels[Math.min(score, 4)] }
})

async function onSubmit() {
  if (submitting.value) return
  error.value = ''
  if (!email.value.trim()) {
    error.value = '请输入邮箱'
    return
  }
  if (password.value.length < 8) {
    error.value = '密码至少需要 8 位字符'
    return
  }
  if (password.value !== confirm.value) {
    error.value = '两次输入的密码不一致'
    return
  }

  submitting.value = true
  try {
    const result = await auth.register({
      email: email.value.trim(),
      password: password.value,
      display_name: displayName.value.trim() || undefined,
    })
    // 注册不自动登录：跳到登录页并预填邮箱，提示用户查收验证邮件。
    router.replace({
      name: 'login',
      query: {
        email: result.email,
        ...(result.verification_sent ? { verify: 'sent' } : {}),
      },
    })
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '注册失败，请重试'
  } finally {
    submitting.value = false
  }
}
</script>

<template>
  <div class="auth">
    <Card title="注册 LightStar 账号" icon="✨">
      <form class="auth__form" @submit.prevent="onSubmit">
        <UAlert v-if="error" variant="error">{{ error }}</UAlert>

        <UField label="邮箱" for-id="reg-email">
          <UInput
            id="reg-email"
            v-model="email"
            type="email"
            autocomplete="username"
            placeholder="you@example.com"
            :disabled="submitting"
            required
          />
        </UField>

        <UField label="昵称" for-id="reg-name" optional>
          <UInput
            id="reg-name"
            v-model="displayName"
            type="text"
            maxlength="32"
            autocomplete="nickname"
            placeholder="怎么称呼你"
            :disabled="submitting"
          />
        </UField>

        <UField label="密码" for-id="reg-password">
          <UInput
            id="reg-password"
            v-model="password"
            type="password"
            autocomplete="new-password"
            placeholder="至少 8 位字符"
            :disabled="submitting"
            required
          />
          <div class="meter">
            <UProgress
              class="meter__bar"
              :percent="strength.level * 25"
              :steps="4"
              height="4px"
              aria-label="密码强度"
            />
            <span class="meter-label">{{ strength.label }}</span>
          </div>
        </UField>

        <UField label="确认密码" for-id="reg-confirm">
          <UInput
            id="reg-confirm"
            v-model="confirm"
            type="password"
            autocomplete="new-password"
            placeholder="请再次输入密码"
            :disabled="submitting"
            required
          />
        </UField>

        <UButton size="large" native-type="submit" block :disabled="submitting">
          {{ submitting ? '创建中…' : '创建账号' }}
        </UButton>
      </form>

      <template #footer>
        <p>已有账号？<ULink to="/auth/login">返回登录</ULink></p>
      </template>
    </Card>
  </div>
</template>

<style scoped>
.auth {
  display: flex;
  justify-content: center;
  padding: 24px 0;
}

.auth :deep(.u-card) {
  width: min(460px, 100%);
}

.auth__form {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.meter {
  display: flex;
  align-items: center;
  gap: 8px;
}

.meter__bar {
  flex: 1;
}

.meter-label {
  min-width: 62px;
  color: var(--text-muted);
  font-size: 11px;
  text-align: right;
}

.auth p {
  font-size: 13px;
}
</style>
