<script setup lang="ts">
import { computed, onUnmounted, reactive, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import PageHeader from '@/components/ui/PageHeader.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UBadge from '@/components/ui/UBadge.vue'
import Card from '@/components/ui/Card.vue'
import UButton from '@/components/ui/UButton.vue'
import UDescriptions from '@/components/ui/UDescriptions.vue'
import UField from '@/components/ui/UField.vue'
import UInput from '@/components/ui/UInput.vue'
import ULink from '@/components/ui/ULink.vue'
import UModal from '@/components/ui/UModal.vue'
import UStatistic from '@/components/ui/UStatistic.vue'
import { ApiError, api, type SessionView } from '@/api'
import { useAuthStore } from '@/stores/auth'
import { accountStatusLabel, accountStatusTone } from '@/utils/account-status'
import { describeWebAuthnError } from '@/utils/webauthn'

type Section = 'profile' | 'password' | 'passkey' | 'appearance'

const auth = useAuthStore()
const router = useRouter()
const section = ref<Section>('profile')
const notice = ref('')
const error = ref('')
const saving = ref(false)
const showDeleteConfirm = ref(false)
const deletePassword = ref('')
const deleting = ref(false)
const sessions = ref<SessionView[]>([])
const sessionsLoading = ref(false)
const sessionsError = ref('')
const revokingId = ref('')

const profile = reactive({ name: '', email: '' })

const navItems: Array<{ key: Section; label: string }> = [
  { key: 'profile', label: '简介' },
  { key: 'password', label: '密码' },
  { key: 'passkey', label: '通行密钥' },
  { key: 'appearance', label: '外观' },
]

const stats = computed(() => [
  { label: '通行密钥', value: String(auth.stats.passkeys), detail: '已绑定的登录密钥', icon: 'key' },
  { label: '笔记总数', value: String(auth.stats.notes), detail: '云端记录的笔记', icon: 'note' },
  { label: '置顶笔记', value: String(auth.stats.pinned), detail: '已标记为置顶', icon: 'pin' },
])

const statusLabel = computed(() => accountStatusLabel(auth.user?.status))
const isUnverified = computed(() => auth.user?.status === 'unverified')
const passwordInfo = computed(() => [
  { key: 'status', label: '账户状态', value: statusLabel.value },
  { key: 'login', label: '登录方式', value: auth.user?.has_password ? '邮箱 + 密码' : '通行密钥' },
  { key: 'created', label: '注册时间', value: formatDate(auth.user?.created_at) },
])
const appearanceInfo = [
  { key: 'theme', label: '当前主题', value: '跟随系统（浅色 / 深色）' },
]

const verifyCode = ref('')
const sendingCode = ref(false)
const verifying = ref(false)
const cooldown = ref(0)
let cooldownTimer: ReturnType<typeof setInterval> | null = null

function startCooldown(seconds: number) {
  cooldown.value = seconds
  if (cooldownTimer) clearInterval(cooldownTimer)
  cooldownTimer = setInterval(() => {
    cooldown.value = Math.max(0, cooldown.value - 1)
    if (cooldown.value === 0 && cooldownTimer) {
      clearInterval(cooldownTimer)
      cooldownTimer = null
    }
  }, 1000)
}
onUnmounted(() => {
  if (cooldownTimer) clearInterval(cooldownTimer)
})

async function sendCode() {
  error.value = ''
  notice.value = ''
  sendingCode.value = true
  try {
    const result = await api.sendVerificationCode()
    startCooldown(result.retry_after)
    notice.value = result.delivered === 'dev_logged'
      ? '验证码已生成（开发环境：请查看服务端日志）。'
      : '验证码已发送，请查收邮件。'
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '发送失败，请重试'
  } finally {
    sendingCode.value = false
  }
}

async function submitVerify() {
  error.value = ''
  notice.value = ''
  const code = verifyCode.value.trim()
  if (!/^\d{6}$/.test(code)) {
    error.value = '请输入 6 位数字验证码'
    return
  }
  verifying.value = true
  try {
    const result = await api.verifyEmail(code)
    auth.applyUser(result.user)
    verifyCode.value = ''
    notice.value = '邮箱验证成功，账户已启用。'
    await auth.loadMe()
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '验证失败，请重试'
  } finally {
    verifying.value = false
  }
}

function formatDate(value?: string | null) {
  return value ? new Date(value).toLocaleString() : '—'
}

/** 设备时间戳来自服务端，单位是 Unix 秒。 */
function formatTime(value?: number | null) {
  return value ? new Date(value * 1000).toLocaleString() : '—'
}

function openProfile() {
  profile.name = auth.user?.display_name ?? ''
  profile.email = auth.user?.email ?? ''
}

async function saveProfile() {
  error.value = ''
  notice.value = ''
  saving.value = true
  try {
    await api.updateMe({
      display_name: profile.name.trim(),
      email: profile.email.trim(),
    })
    // 服务端可能因邮箱变更轮换会话，统一以 /auth/me 的结果为准。
    await auth.loadMe()
    notice.value = '资料已保存'
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '保存失败'
  } finally {
    saving.value = false
  }
}

async function deleteAccount() {
  error.value = ''
  deleting.value = true
  try {
    await api.deleteMe(deletePassword.value)
    await auth.logout()
    router.replace('/')
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '删除失败'
  } finally {
    deleting.value = false
  }
}

async function addPasskey() {
  notice.value = ''
  error.value = ''
  try {
    await auth.addPasskey('我的通行密钥')
    notice.value = '通行密钥已添加'
  } catch (err) {
    error.value = describeWebAuthnError(err)
  }
}

async function removePasskey(id: string) {
  notice.value = ''
  error.value = ''
  try {
    await auth.removePasskey(id)
    notice.value = '通行密钥已删除'
  } catch (err) {
    error.value = err instanceof ApiError ? err.message : '删除失败，请重试'
  }
}

async function loadSessions() {
  sessionsLoading.value = true
  sessionsError.value = ''
  try {
    sessions.value = (await api.sessions()).sessions
  } catch (err) {
    sessionsError.value = err instanceof ApiError ? err.message : '加载设备失败'
  } finally {
    sessionsLoading.value = false
  }
}

async function revokeDevice(id: string) {
  notice.value = ''
  sessionsError.value = ''
  revokingId.value = id
  try {
    await api.revokeSession(id)
    await loadSessions()
    notice.value = '已退出该设备'
  } catch (err) {
    sessionsError.value = err instanceof ApiError ? err.message : '退出设备失败'
  } finally {
    revokingId.value = ''
  }
}

watch(section, (value) => {
  if (value === 'password') void loadSessions()
})

async function logout() {
  await auth.logout()
  router.replace('/')
}

openProfile()
</script>

<template>
  <div class="settings">
    <PageHeader title="设置" description="管理您的个人资料和账户设置" />

    <Card v-if="!auth.isAuthenticated" title="尚未登录" icon="🔒">
      <p>请先登录后再管理账户与通行密钥。</p>
      <template #footer><p><ULink to="/auth/login">前往登录</ULink></p></template>
    </Card>

    <div v-else class="settings__layout">
      <nav class="settings__nav" aria-label="设置导航">
        <button
          v-for="item in navItems"
          :key="item.key"
          class="settings__nav-item"
          :class="{ active: section === item.key }"
          @click="section = item.key"
        >
          {{ item.label }}
        </button>
        <div class="settings__nav-extra">
          <ULink to="/user">我的主页</ULink>
          <ULink to="/">返回首页</ULink>
          <ULink to="/console">管理控制台</ULink>
        </div>
      </nav>

      <div class="settings__content">
        <UAlert v-if="error" variant="error">{{ error }}</UAlert>
        <UAlert v-if="notice" variant="info">{{ notice }}</UAlert>

        <UAlert v-if="isUnverified" variant="warning">
          <strong>邮箱未验证</strong>
          <span class="status-note__text">验证邮箱后账户会显示为“启用”。社区功能不受影响。</span>
          <div class="verify-box">
            <UInput
              v-model="verifyCode"
              size="small"
              class="verify-input"
              type="text"
              inputmode="numeric"
              maxlength="6"
              placeholder="6 位验证码"
              aria-label="6 位验证码"
              :disabled="verifying"
              @keyup.enter="submitVerify"
            />
            <UButton size="small" :disabled="verifying || verifyCode.length !== 6" @click="submitVerify">
              {{ verifying ? '验证中…' : '验证' }}
            </UButton>
            <UButton size="small" outline :disabled="sendingCode || cooldown > 0" @click="sendCode">
              {{ cooldown > 0 ? `${cooldown}s 后重发` : sendingCode ? '发送中…' : '发送验证码' }}
            </UButton>
          </div>
        </UAlert>

        <!-- 简介 -->
        <template v-if="section === 'profile'">
          <section class="panel">
            <h2>个人资料信息</h2>
            <p class="panel__desc">更新您的姓名和电子邮件地址</p>

            <UField label="名称" for-id="profile-name">
              <UInput id="profile-name" v-model="profile.name" type="text" maxlength="32" />
            </UField>
            <UField label="电子邮件地址" for-id="profile-email">
              <UInput id="profile-email" v-model="profile.email" type="email" />
            </UField>
            <div class="panel-actions">
              <UButton size="small" :disabled="saving || !profile.name.trim() || !profile.email.trim()" @click="saveProfile">
                {{ saving ? '保存中…' : '保存' }}
              </UButton>
            </div>
          </section>

          <section class="panel panel--danger">
            <h2>删除账户</h2>
            <p class="panel__desc">删除您的账户及其所有资源</p>
            <div class="danger-box">
              <strong>警告</strong>
              <p>请谨慎操作，此事无法撤销。您的笔记、通行密钥和权限记录将被一并删除。</p>
              <UButton type="danger" size="small" @click="showDeleteConfirm = true">删除账户</UButton>
            </div>
          </section>

          <UModal
            :open="showDeleteConfirm"
            title="确认删除账户"
            description="请输入当前密码以确认删除。此操作不可撤销。"
            role="alertdialog"
            @close="showDeleteConfirm = false"
          >
            <UInput
              v-model="deletePassword"
              class="confirm-input"
              type="password"
              placeholder="当前密码"
              aria-label="当前密码"
            />
            <template #footer>
              <UButton size="small" outline @click="showDeleteConfirm = false">取消</UButton>
              <UButton type="danger" size="small" :disabled="deleting || !deletePassword" @click="deleteAccount">
                确认删除
              </UButton>
            </template>
          </UModal>
        </template>

        <!-- 密码 -->
        <template v-else-if="section === 'password'">
          <section class="panel">
            <h2>密码</h2>
            <p class="panel__desc">当前账户的密码登录状态</p>
            <UDescriptions :items="passwordInfo" bordered>
              <template #value-status>
                <UBadge :tone="accountStatusTone(auth.user?.status)">{{ statusLabel }}</UBadge>
              </template>
            </UDescriptions>
            <p class="hint">如需重置密码，请联系管理员。</p>
          </section>

          <section class="panel">
            <h2>我的设备</h2>
            <p class="panel__desc">这些设备当前保持登录状态；退出后需要重新验证身份。</p>

            <p v-if="sessionsLoading" class="hint">正在加载设备…</p>
            <UAlert v-else-if="sessionsError" variant="error">{{ sessionsError }}</UAlert>
            <ul v-else-if="sessions.length" class="devices">
              <li v-for="device in sessions" :key="device.id">
                <div class="devices__info">
                  <div class="devices__title">
                    <strong>{{ device.device }}</strong>
                    <UBadge v-if="device.current">当前设备</UBadge>
                  </div>
                  <small>
                    最近活跃 {{ formatTime(device.last_seen) }} · 登录于 {{ formatTime(device.created_at) }}
                  </small>
                </div>
                <UButton
                  v-if="!device.current"
                  type="danger"
                  outline
                  size="small"
                  :disabled="revokingId === device.id"
                  @click="revokeDevice(device.id)"
                >
                  {{ revokingId === device.id ? '退出中…' : '退出设备' }}
                </UButton>
              </li>
            </ul>
            <p v-else class="hint">暂无登录设备记录。</p>

            <div class="panel-actions">
              <UButton outline size="small" :disabled="sessionsLoading" @click="loadSessions">
                {{ sessionsLoading ? '刷新中…' : '刷新设备列表' }}
              </UButton>
            </div>
          </section>
        </template>

        <!-- 通行密钥 -->
        <template v-else-if="section === 'passkey'">
          <section class="panel">
            <h2>通行密钥</h2>
            <p class="panel__desc">通行密钥可以替代密码登录，私钥保存在您的设备中；每次使用都需要 PIN、指纹或面容验证。</p>

            <ul v-if="auth.passkeys.length" class="passkeys">
              <li v-for="key in auth.passkeys" :key="key.id">
                <div>
                  <strong>{{ key.label }}</strong>
                  <small>创建于 {{ formatDate(key.created_at) }} · 使用次数 {{ key.sign_count }}</small>
                </div>
                <UButton type="danger" outline size="small" :disabled="auth.busy" @click="removePasskey(key.id)">删除</UButton>
              </li>
            </ul>
            <p v-else class="hint">尚未添加通行密钥。</p>

            <div class="panel-actions">
              <UButton v-if="auth.webAuthnAvailable" size="small" :disabled="auth.busy" @click="addPasskey">添加通行密钥</UButton>
              <UButton outline size="small" :disabled="auth.busy" @click="logout">退出登录</UButton>
            </div>
          </section>
        </template>

        <!-- 外观 -->
        <template v-else>
          <section class="panel">
            <h2>外观</h2>
            <p class="panel__desc">界面主题会跟随系统偏好自动切换</p>
            <UDescriptions :items="appearanceInfo" bordered class="appearance-info" />
            <p class="hint">修改系统主题偏好后，页面会自动更新。</p>
          </section>
        </template>

        <!-- 统计 -->
        <div class="stats">
          <UStatistic
            v-for="item in stats"
            :key="item.label"
            :title="item.label"
            :value="item.value"
            :description="item.detail"
          />
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.settings { max-width: 1040px; margin: 0 auto; display: flex; flex-direction: column; gap: 22px; }

.settings__layout { display: grid; grid-template-columns: 180px minmax(0, 1fr); gap: 24px; align-items: start; }

.settings__nav {
  position: sticky; top: calc(var(--bar-height) + 24px);
  display: flex; flex-direction: column; gap: 4px;
  padding: 10px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface);
}
.settings__nav-item {
  padding: 9px 12px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 14px;
  text-align: left;
  cursor: pointer;
  transition: background-color 0.2s ease, color 0.2s ease;
}
.settings__nav-item:hover { background: var(--accent-10); color: var(--accent); }
.settings__nav-item.active { background: var(--accent-10); color: var(--accent); font-weight: 600; }
.settings__nav-extra {
  display: flex; flex-direction: column; gap: 8px;
  margin-top: 10px; padding-top: 12px; border-top: 1px solid var(--border);
  font-size: 12px;
}

.settings__content { min-width: 0; display: flex; flex-direction: column; gap: 20px; }
.panel {
  padding: 22px;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: var(--surface);
}
.panel h2 { font-size: 18px; }
.panel__desc { margin-top: 4px; margin-bottom: 18px; font-size: 13px; }

.panel .u-field { margin-bottom: 14px; }

.danger-box {
  padding: 16px;
  border: 1px solid rgba(239, 68, 68, .35);
  border-radius: 12px;
  background: var(--danger-10);
}
.danger-box strong { color: var(--danger); font-size: 14px; }
.danger-box p { margin: 6px 0 14px; font-size: 13px; }

.confirm-input {
  width: 100%;
  margin-top: 12px;
}

.passkeys { display: flex; flex-direction: column; gap: 8px; list-style: none; }
.passkeys li {
  display: flex; align-items: center; justify-content: space-between; gap: 12px;
  padding: 10px 12px; border: 1px solid var(--border); border-radius: 10px;
}
.passkeys strong { display: block; color: var(--text); font-size: 13px; }
.passkeys small { color: var(--text-muted); font-size: 11px; }

.devices { display: flex; flex-direction: column; gap: 8px; list-style: none; }
.devices li {
  display: flex; align-items: center; justify-content: space-between; gap: 12px;
  padding: 10px 12px; border: 1px solid var(--border); border-radius: 10px;
}
.devices__info { min-width: 0; display: flex; flex-direction: column; gap: 4px; }
.devices__title { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.devices strong { color: var(--text); font-size: 13px; }
.devices small { color: var(--text-muted); font-size: 11px; }

.hint { margin-top: 14px; font-size: 12px; }

.status-note__text { color: var(--text-muted); }
.verify-box { display: flex; gap: 8px; margin-top: 8px; flex-wrap: wrap; align-items: center; }
.verify-input { width: 160px; }
.verify-input :deep(.u-input__control) { letter-spacing: 2px; }

.stats { display: grid; grid-template-columns: repeat(auto-fit, minmax(160px, 1fr)); gap: 12px; }

@media (max-width: 760px) {
  .settings__layout { grid-template-columns: 1fr; }
  .settings__nav { position: static; flex-direction: row; flex-wrap: wrap; }
  .settings__nav-extra { flex-direction: row; width: 100%; margin-top: 0; padding-top: 8px; }
}
</style>
