import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { ApiError, api, type PasskeyView, type PublicUser } from '@/api'
import {
  createPasskey,
  describeWebAuthnError,
  getPasskey,
  webAuthnSupported,
} from '@/utils/webauthn'

const TOKEN_KEY = 'lightstar.token'

export const useAuthStore = defineStore('auth', () => {
  const token = ref(localStorage.getItem(TOKEN_KEY) || '')
  const user = ref<PublicUser | null>(null)
  const passkeys = ref<PasskeyView[]>([])
  const busy = ref(false)
  const bootstrapped = ref(false)

  const isAuthenticated = computed(() => Boolean(user.value))
  const webAuthnAvailable = computed(() => webAuthnSupported())

  function setToken(value: string) {
    token.value = value || ''
    if (value) localStorage.setItem(TOKEN_KEY, value)
    else localStorage.removeItem(TOKEN_KEY)
  }

  function clear() {
    setToken('')
    user.value = null
    passkeys.value = []
  }

  function applySession(session: { token: string; user: PublicUser }) {
    setToken(session.token)
    user.value = session.user
  }

  async function loadMe() {
    const data = await api.me()
    user.value = data.user
    passkeys.value = data.passkeys
  }

  /** 启动时恢复会话：Cookie 或本地令牌任一有效即可。 */
  async function bootstrap() {
    if (bootstrapped.value) return
    bootstrapped.value = true
    try {
      await loadMe()
    } catch (err) {
      if (err instanceof ApiError && (err.status === 401 || err.status === 0)) clear()
    }
  }

  async function login(email: string, password: string) {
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
    busy.value = true
    try {
      applySession(await api.register(payload))
      await loadMe()
    } finally {
      busy.value = false
    }
  }

  /** 用通行密钥登录：不传邮箱时使用发现式凭据，由浏览器展示本机可用密钥。 */
  async function loginWithPasskey(email?: string) {
    busy.value = true
    try {
      const begin = await api.passkeyLoginBegin(email)
      const options = begin.public_key as Parameters<typeof getPasskey>[0]
      const credential = await getPasskey(options)
      applySession(await api.passkeyLoginFinish({ flow_id: begin.flow_id, credential }))
      await loadMe()
    } finally {
      busy.value = false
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
    busy,
    bootstrapped,
    isAuthenticated,
    webAuthnAvailable,
    bootstrap,
    login,
    register,
    loginWithPasskey,
    addPasskey,
    removePasskey,
    logout,
    loadMe,
    clear,
    describeWebAuthnError,
  }
})
