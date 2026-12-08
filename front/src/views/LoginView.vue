<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Card from '@/components/Card.vue'
import UButton from '@/components/u-button.vue'
import ULink from '@/components/u-link.vue'
import { ApiError } from '@/api'
import { useAuthStore } from '@/stores/auth'
import { describeWebAuthnError } from '@/utils/webauthn'

const auth = useAuthStore()
const router = useRouter()
const route = useRoute()

const email = ref('')
const password = ref('')
const showPassword = ref(false)
const error = ref('')
const passkeyError = ref('')
const submitting = ref(false)
const passkeyBusy = ref(false)

const loading = computed(() => submitting.value || passkeyBusy.value)

function goNext() {
  const target = typeof route.query.redirect === 'string' ? route.query.redirect : '/'
  router.replace(target)
}

async function onPasswordLogin() {
  if (loading.value) return
  error.value = ''
  passkeyError.value = ''
  if (!email.value.trim() || !password.value) {
    error.value = '请填写邮箱和密码'
    return
  }
  submitting.value = true
  try {
    await auth.login(email.value.trim(), password.value)
    goNext()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '登录失败，请重试'
  } finally {
    submitting.value = false
  }
}

async function onPasskeyLogin() {
  if (loading.value) return
  error.value = ''
  passkeyError.value = ''
  if (!email.value.trim()) {
    passkeyError.value = '请先填写注册时使用的邮箱，再调起通行密钥'
    return
  }
  passkeyBusy.value = true
  try {
    await auth.loginWithPasskey(email.value.trim())
    goNext()
  } catch (err) {
    passkeyError.value = describeWebAuthnError(err)
  } finally {
    passkeyBusy.value = false
  }
}
</script>

<template>
  <div class="auth">
    <Card title="登录 LightStar" icon="🔑">
      <form class="auth__form" @submit.prevent="onPasswordLogin">
        <div v-if="error" class="alert" role="alert">{{ error }}</div>

        <div class="field">
          <label for="email">邮箱</label>
          <input
            id="email"
            v-model="email"
            name="email"
            type="email"
            autocomplete="username webauthn"
            placeholder="you@example.com"
            :disabled="loading"
            required
          >
        </div>

        <div class="field">
          <label for="password">密码</label>
          <div class="input-affix">
            <input
              id="password"
              v-model="password"
              name="password"
              :type="showPassword ? 'text' : 'password'"
              autocomplete="current-password"
              placeholder="请输入密码"
              :disabled="loading"
              required
            >
            <button
              class="affix-btn"
              type="button"
              :aria-label="showPassword ? '隐藏密码' : '显示密码'"
              @click="showPassword = !showPassword"
            >
              {{ showPassword ? '隐藏' : '显示' }}
            </button>
          </div>
        </div>

        <UButton size="large" native-type="submit" block :disabled="loading">
          {{ submitting ? '登录中…' : '登录' }}
        </UButton>
      </form>

      <div class="divider">或</div>

      <div v-if="passkeyError" class="alert" role="alert">{{ passkeyError }}</div>

      <UButton
        v-if="auth.webAuthnAvailable"
        outline
        size="large"
        block
        :disabled="loading"
        @click="onPasskeyLogin"
      >
        <svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true">
          <circle cx="9" cy="9" r="3.4" />
          <path d="M11.6 11.6 19 19M16 15.5l1.7-1.7M18 17.6l1.7-1.7" />
        </svg>
        {{ passkeyBusy ? '正在验证…' : '使用通行密钥登录' }}
      </UButton>

      <p v-if="!auth.webAuthnAvailable" class="hint">
        当前浏览器不支持 WebAuthn，无法使用通行密钥，请使用密码登录。
      </p>
      <p v-else class="hint">
        通行密钥会调起指纹 / 面容 / PIN 验证，私钥不会发送到服务器。
      </p>

      <template #footer>
        <p>还没有账号？<ULink to="/register">立即注册</ULink></p>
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
  width: min(440px, 100%);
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

.input-affix {
  position: relative;
}

.input-affix input {
  padding-right: 64px;
}

.affix-btn {
  position: absolute;
  top: 50%;
  right: 6px;
  transform: translateY(-50%);
  padding: 4px 8px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--accent);
  font-size: 12px;
  font-weight: 600;
  cursor: pointer;
}

.affix-btn:hover {
  background: var(--accent-10);
}

.alert {
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 13px;
}

.divider {
  display: flex;
  align-items: center;
  gap: 12px;
  margin: 14px 0;
  color: var(--text-muted);
  font-size: 12px;
}

.divider::before,
.divider::after {
  content: '';
  flex: 1;
  height: 1px;
  background: var(--border);
}

.hint {
  margin-top: 12px;
  font-size: 12px;
  text-align: center;
}

.auth p {
  font-size: 13px;
}
</style>
