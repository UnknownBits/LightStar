import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { ApiError, api, type PasskeyView, type PublicUser, type UserStats } from '@/api'
import { createPasskey, getPasskey, webAuthnSupported } from '@/utils/webauthn'

const TOKEN_KEY = 'lightstar.token'

/** 自动填充请求可能长期挂起，用递增标记丢弃过期结果。 */
let autofillGeneration = 0

export const useAuthStore = defineStore('auth', () => {
  const token = ref(localStorage.getItem(TOKEN_KEY) || '')
  const user = ref<PublicUser | null>(null)
  const passkeys = ref<PasskeyView[]>([])
  const stats = ref<UserStats>({ notes: 0, pinned: 0, passkeys: 0 })
  const busy = ref(false)
  const bootstrapped = ref(false)
  let bootstrapPromise: Promise<void> | null = null

  const isAuthenticated = computed(() => Boolean(user.value))
  const webAuthnAvailable = computed(() => webAuthnSupported())
  const role = computed(() => user.value?.role ?? 'user')
  const permissions = computed(() => user.value?.permissions ?? [])

  function can(permission: string): boolean {
    return permissions.value.includes(permission)
  }

  function setToken(value: string) {
    token.value = value || ''
    if (value) localStorage.setItem(TOKEN_KEY, value)
    else localStorage.removeItem(TOKEN_KEY)
  }

  function cancelPasskeyAutofill() {
    autofillGeneration += 1
  }

  function clear() {
    cancelPasskeyAutofill()
    setToken('')
    user.value = null
    passkeys.value = []
    stats.value = { notes: 0, pinned: 0, passkeys: 0 }
  }

  function applySession(session: { token: string; user: PublicUser }) {
    setToken(session.token)
    user.value = session.user
  }

  async function loadMe() {
    const data = await api.me()
    user.value = data.user
    passkeys.value = data.passkeys
    stats.value = data.stats
  }

  /** 启动时恢复会话：Cookie 或本地令牌任一有效即可。并发调用共享同一 Promise。 */
  function bootstrap(): Promise<void> {
    if (bootstrapPromise) return bootstrapPromise
    bootstrapped.value = true
    bootstrapPromise = (async () => {
      try {
        await loadMe()
      } catch (err) {
        if (err instanceof ApiError && (err.status === 401 || err.status === 0)) clear()
      }
    })()
    return bootstrapPromise
  }

  async function login(email: string, password: string) {
    cancelPasskeyAutofill()
    busy.value = true
    try {
      applySession(await api.login({ email, password }))
      await loadMe()
    } finally {
      busy.value = false
    }
  }

  async function register(payload: {
    email: string
    password: string
    display_name?: string
  }) {
    cancelPasskeyAutofill()
    busy.value = true
    try {
      applySession(await api.register(payload))
      await loadMe()
    } finally {
      busy.value = false
    }
  }

  /**
   * 启动通行密钥自动填充：在邮箱输入框聚焦时，浏览器会显示本站点可用的通行密钥。
   * 不弹窗、不占用 busy 状态；用户选择后自动完成登录。
   */
  async function startPasskeyAutofill(): Promise<boolean> {
    if (!webAuthnSupported()) return false

    const generation = ++autofillGeneration
    try {
      const begin = await api.passkeyLoginBegin()
      const options = begin.public_key as Parameters<typeof getPasskey>[0]
      const credential = await getPasskey(options, 'conditional')
      if (generation !== autofillGeneration) return false

      applySession(await api.passkeyLoginFinish({ flow_id: begin.flow_id, credential }))
      await loadMe()
      return true
    } catch {
      // 浏览器不支持条件中介、无可用密钥或用户未选择时静默忽略，保留密码登录。
      return false
    }
  }

  /** 为当前账户新增一枚通行密钥。 */
  async function addPasskey(label?: string) {
    busy.value = true
    try {
      const begin = await api.passkeyRegisterBegin()
      const options = begin.public_key as Parameters<typeof createPasskey>[0]
      const credential = await createPasskey(options)
      await api.passkeyRegisterFinish({ flow_id: begin.flow_id, credential, label })
      await loadMe()
    } finally {
      busy.value = false
    }
  }

  async function removePasskey(id: string) {
    busy.value = true
    try {
      await api.deletePasskey(id)
      await loadMe()
    } finally {
      busy.value = false
    }
  }

  async function logout() {
    try {
      await api.logout()
    } catch {
      /* 退出时忽略网络错误 */
    }
    clear()
  }

  return {
    token,
    user,
    passkeys,
    stats,
    busy,
    bootstrapped,
    isAuthenticated,
    webAuthnAvailable,
    role,
    permissions,
    can,
    applySession,
    bootstrap,
    login,
    register,
    startPasskeyAutofill,
    cancelPasskeyAutofill,
    addPasskey,
    removePasskey,
    logout,
    loadMe,
    clear,
  }
})
