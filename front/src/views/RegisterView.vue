<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRouter } from 'vue-router'
import Card from '@/components/Card.vue'
import UButton from '@/components/UButton.vue'
import ULink from '@/components/ULink.vue'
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
        <div v-if="error" class="alert" role="alert">{{ error }}</div>

        <div class="field">
          <label for="reg-email">邮箱</label>
          <input
            id="reg-email"
            v-model="email"
            type="email"
            autocomplete="username"
            placeholder="you@example.com"
            :disabled="submitting"
            required
          >
        </div>

        <div class="field">
          <label for="reg-name">昵称 <span class="optional">可选</span></label>
          <input
            id="reg-name"
            v-model="displayName"
            type="text"
            maxlength="32"
            autocomplete="nickname"
            placeholder="怎么称呼你"
            :disabled="submitting"
          >
        </div>

        <div class="field">
          <label for="reg-password">密码</label>
          <input
            id="reg-password"
            v-model="password"
            type="password"
            autocomplete="new-password"
            placeholder="至少 8 位字符"
            :disabled="submitting"
            required
          >
          <div class="meter">
            <span
              v-for="i in 4"
              :key="i"
              class="meter-bar"
              :class="{ on: strength.level >= i }"
            />
            <span class="meter-label">{{ strength.label }}</span>
          </div>
        </div>

        <div class="field">
          <label for="reg-confirm">确认密码</label>
          <input
            id="reg-confirm"
            v-model="confirm"
            type="password"
            autocomplete="new-password"
            placeholder="请再次输入密码"
            :disabled="submitting"
            required
          >
        </div>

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

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.field label {
  color: var(--text);
  font-size: 14px;
  font-weight: 600;
}

.field input {
  width: 100%;
  padding: 11px 14px;
  border: 1px solid var(--border);
  border-radius: 10px;
  outline: 0;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  transition: border-color 0.2s ease, box-shadow 0.2s ease;
}

.field input:focus {
  border-color: var(--accent);
  box-shadow: 0 0 0 3px var(--accent-10);
}

.optional {
  color: var(--text-muted);
  font-size: 12px;
  font-weight: 400;
}

.meter {
  display: flex;
  align-items: center;
  gap: 5px;
}

.meter-bar {
  flex: 1;
  height: 4px;
  border-radius: 99px;
  background: var(--border);
}

.meter-bar.on {
  background: var(--accent);
}

.meter-label {
  min-width: 62px;
  color: var(--text-muted);
  font-size: 11px;
  text-align: right;
}

.alert {
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 13px;
}

.auth p {
  font-size: 13px;
}
</style>
