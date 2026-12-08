<script setup lang="ts">
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import Card from '@/components/Card.vue'
import UButton from '@/components/u-button.vue'
import ULink from '@/components/u-link.vue'
import { ApiError } from '@/api'
import { useAuthStore } from '@/stores/auth'
import { describeWebAuthnError } from '@/utils/webauthn'

const auth = useAuthStore()
const router = useRouter()
const notice = ref('')

function formatDate(value?: string | null) {
  return value ? new Date(value).toLocaleString() : '—'
}

async function addPasskey() {
  notice.value = ''
  try {
    await auth.addPasskey('我的通行密钥')
    notice.value = '通行密钥已添加'
  } catch (err) {
    notice.value = describeWebAuthnError(err)
  }
}

async function removePasskey(id: string) {
  notice.value = ''
  try {
    await auth.removePasskey(id)
    notice.value = '通行密钥已删除'
  } catch (err) {
    notice.value = err instanceof ApiError ? err.message : '删除失败，请重试'
  }
}

async function logout() {
  await auth.logout()
  router.replace('/')
}
</script>

<template>
  <div class="account">
    <Card v-if="!auth.isAuthenticated" title="尚未登录" icon="🔒">
      <p>请先登录后再管理账户与通行密钥。</p>
      <template #footer>
        <p><ULink to="/login">前往登录</ULink></p>
      </template>
    </Card>

    <template v-else>
      <Card title="账户信息" icon="👤">
        <dl class="profile">
          <div>
            <dt>邮箱</dt>
            <dd>{{ auth.user?.email }}</dd>
          </div>
          <div>
            <dt>昵称</dt>
            <dd>{{ auth.user?.display_name }}</dd>
          </div>
          <div>
            <dt>注册时间</dt>
            <dd>{{ formatDate(auth.user?.created_at) }}</dd>
          </div>
          <div>
            <dt>登录方式</dt>
            <dd>{{ auth.user?.has_password ? '密码' : '通行密钥' }} · {{ auth.passkeys.length }} 枚密钥</dd>
          </div>
        </dl>
      </Card>

      <Card title="通行密钥" icon="🔐">
        <p class="intro">通行密钥可以替代密码登录，私钥保存在你的设备中。</p>

        <ul v-if="auth.passkeys.length" class="passkeys">
          <li v-for="key in auth.passkeys" :key="key.id">
            <div>
              <strong>{{ key.label }}</strong>
              <small>创建于 {{ formatDate(key.created_at) }} · 使用次数 {{ key.sign_count }}</small>
            </div>
            <UButton
              type="danger"
              outline
              size="small"
              :disabled="auth.busy"
              @click="removePasskey(key.id)"
            >
              删除
            </UButton>
          </li>
        </ul>
        <p v-else class="intro">尚未添加通行密钥。</p>

        <p v-if="notice" class="notice" role="status">{{ notice }}</p>

        <template #footer>
          <div class="actions">
            <UButton
              v-if="auth.webAuthnAvailable"
              type="primary"
              size="small"
              :disabled="auth.busy"
              @click="addPasskey"
            >
              添加通行密钥
            </UButton>
            <UButton outline size="small" :disabled="auth.busy" @click="logout">
              退出登录
            </UButton>
          </div>
        </template>
      </Card>
    </template>
  </div>
</template>

<style scoped>
.account {
  display: flex;
  flex-direction: column;
  gap: 20px;
  max-width: 720px;
  margin: 0 auto;
}

.profile {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: 12px;
}

.profile div {
  padding: 10px 12px;
  border-radius: 10px;
  background: var(--accent-10);
}

.profile dt {
  color: var(--text-muted);
  font-size: 12px;
}

.profile dd {
  color: var(--text);
  font-size: 14px;
  font-weight: 600;
}

.intro {
  font-size: 13px;
}

.passkeys {
  display: flex;
  flex-direction: column;
  gap: 10px;
  list-style: none;
}

.passkeys li {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
}

.passkeys strong {
  display: block;
  color: var(--text);
  font-size: 14px;
}

.passkeys small {
  color: var(--text-muted);
  font-size: 12px;
}

.notice {
  padding: 10px 14px;
  border-radius: 10px;
  background: var(--accent-10);
  color: var(--accent);
  font-size: 13px;
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
}
</style>
