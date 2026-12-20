<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Card from '@/components/ui/Card.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UButton from '@/components/ui/UButton.vue'
import UField from '@/components/ui/UField.vue'
import ULink from '@/components/ui/ULink.vue'
import { ApiError } from '@/api'
import { useAuthStore } from '@/stores/auth'

const auth = useAuthStore()
const router = useRouter()
const route = useRoute()

const email = ref('')
const password = ref('')
const showPassword = ref(false)
const error = ref('')
const notice = ref('')
const thirdParty = ref('')
const submitting = ref(false)

const loading = computed(() => submitting.value)

function goNext() {
  const target = typeof route.query.redirect === 'string' ? route.query.redirect : '/'
  router.replace(target)
}

async function onPasswordLogin() {
  if (loading.value) return
  error.value = ''
  thirdParty.value = ''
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

function chooseThirdParty(name: string) {
  thirdParty.value = `${name}登录即将开放，敬请期待。`
}

onMounted(() => {
  // 注册后跳转过来时预填邮箱，省去重新输入。
  const prefill = route.query.email
  if (typeof prefill === 'string' && prefill) email.value = prefill
  if (route.query.verify === 'sent') {
    notice.value = '验证邮件已发送。请登录后在「账户」页面输入 6 位验证码完成验证。'
  }
  if (!auth.webAuthnAvailable) return
  void auth.startPasskeyAutofill().then((ok) => {
    if (ok) goNext()
  })
})

onUnmounted(() => auth.cancelPasskeyAutofill())
</script>

<template>
  <div class="auth">
    <Card title="登录 LightStar" icon="🔑">
      <form class="auth__form" @submit.prevent="onPasswordLogin">
        <UAlert v-if="error" variant="error">{{ error }}</UAlert>
        <UAlert v-if="notice && !error" variant="info">{{ notice }}</UAlert>

        <UField label="邮箱" for-id="email">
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
        </UField>

        <UField label="密码" for-id="password">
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
        </UField>

        <UButton size="large" native-type="submit" block :disabled="loading">
          {{ submitting ? '登录中…' : '登录' }}
        </UButton>
      </form>

      <div class="divider">其他登录方式</div>

      <div class="third-party__grid">
        <UButton outline size="small" block :disabled="loading" @click="chooseThirdParty('微软')">
          <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
            <rect x="1" y="1" width="6" height="6" fill="#f25022"/>
            <rect x="9" y="1" width="6" height="6" fill="#7fba00"/>
            <rect x="1" y="9" width="6" height="6" fill="#00a4ef"/>
            <rect x="9" y="9" width="6" height="6" fill="#ffb900"/>
          </svg>
          微软
        </UButton>
        <UButton outline size="small" block :disabled="loading" @click="chooseThirdParty('谷歌')">
          <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
            <text x="8" y="12" text-anchor="middle" font-size="13" font-weight="700" fill="#4285f4">G</text>
          </svg>
          谷歌
        </UButton>
        <UButton outline size="small" block :disabled="loading" @click="chooseThirdParty('微信')">
          <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="#09bb07" stroke-width="1.5" aria-hidden="true">
            <path d="M6.2 2.2c-2.9 0-5.2 1.8-5.2 4.1 0 1.3.8 2.5 2 3.2l-.5 1.6 1.9-.9c.6.1 1.2.2 1.8.2h.5"/>
            <path d="M15 10c0-1.9-1.9-3.4-4.3-3.4S6.4 8.1 6.4 10s1.9 3.4 4.3 3.4c.6 0 1.2-.1 1.7-.2l1.7.8-.4-1.4c.8-.6 1.3-1.5 1.3-2.6Z"/>
          </svg>
          微信
        </UButton>
      </div>

      <UAlert v-if="thirdParty" variant="info">{{ thirdParty }}</UAlert>

      <p v-if="auth.webAuthnAvailable" class="hint">
        在邮箱输入框中可直接选择已保存的通行密钥自动登录。
      </p>
      <p v-else class="hint">
        当前浏览器不支持通行密钥，请使用密码登录。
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

.input-affix {
  position: relative;
}

.auth .input-affix input#password {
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

.divider {
  display: flex;
  align-items: center;
  gap: 12px;
  margin: 14px 0 12px;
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

.third-party__grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 8px;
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
