import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { ApiError, api, type PasskeyView, type PublicUser, type UserStats } from '@/api'
import { createPasskey, getPasskey, webAuthnSupported } from '@/utils/webauthn'

/** 自动填充请求可能长期挂起，用递增标记丢弃过期结果。 */
let autofillGeneration = 0

/**
 * 会话状态。
 *
 * 这里只保存「当前用户是谁、能看什么」这类展示态；
 * 凭证不经过前端——它躺在 HttpOnly Cookie 里，由服务端直接解析。
 */
export const useAuthStore = defineStore('auth', () => {
  const user = ref<PublicUser | null>(null)
  const passkeys = ref<PasskeyView[]>([])
  const stats = ref<UserStats>({ notes: 0, pinned: 0, passkeys: 0 })
  const busy = ref(false)
  /** 已经确认过会话状态（成功，或确定未登录），无需重复请求。 */
  const bootstrapped = ref(false)
  let bootstrapPromise: Promise<void> | null = null

  const isAuthenticated = computed(() => Boolean(user.value))
  const webAuthnAvailable = computed(() => webAuthnSupported())
  /** 当前账户角色；未登录时按最小权限视为 user。 */
  const role = computed(() => user.value?.role ?? 'user')
  const permissions = computed(() => user.value?.permissions ?? [])

  /** 前端只用于显隐菜单与路由守卫；真正的判定永远在服务端。 */
  function can(permission: string): boolean {
    return permissions.value.includes(permission)
  }

  /** 是否具备任一管理能力（决定控制台入口是否显示）。 */
  const canManage = computed(
    () =>
      can('user:read') ||
      can('mail:settings:read') ||
      can('user:permission:update') ||
      can('post:moderate') ||
      can('post:category:manage') ||
      can('audit:read'),
  )

  function cancelPasskeyAutofill() {
    autofillGeneration += 1
  }

  function clear() {
    cancelPasskeyAutofill()
    user.value = null
    passkeys.value = []
    stats.value = { notes: 0, pinned: 0, passkeys: 0 }
  }

  function applyUser(next: PublicUser) {
    user.value = next
    bootstrapped.value = true
  }

  async function loadMe() {
    const data = await api.me()
    user.value = data.user
    passkeys.value = data.passkeys
    stats.value = data.stats
  }

  /**
   * 恢复会话。
   *
   * 凭证在 HttpOnly Cookie 里，服务端可以直接识别请求，
   * 所以刷新页面、打开新标签页都能自动恢复登录态；前端不需要任何续期逻辑。
   */
  function bootstrap(): Promise<void> {
    if (bootstrapped.value) return Promise.resolve()
    if (bootstrapPromise) return bootstrapPromise

    bootstrapPromise = (async () => {
      try {
        await loadMe()
        bootstrapped.value = true
      } catch (err) {
        // 401/403 表示确实未登录；网络抖动或 5xx 则保留重试机会。
        if (err instanceof ApiError && (err.status === 401 || err.status === 403)) {
          clear()
          bootstrapped.value = true
        }
      } finally {
        bootstrapPromise = null
      }
    })()
    return bootstrapPromise
  }

  async function login(email: string, password: string) {
    cancelPasskeyAutofill()
    busy.value = true
    try {
      const session = await api.login({ email, password })
      applyUser(session.user)
      bootstrapped.value = true
      await loadMe()
    } finally {
      busy.value = false
    }
  }

  /** 注册账户但不建立会话；成功后由调用方跳转到登录页。 */
  async function register(payload: {
    email: string
    password: string
    display_name?: string
  }): Promise<{ email: string; verification_sent: boolean }> {
    busy.value = true
    try {
      const result = await api.register(payload)
      return { email: result.email, verification_sent: result.verification_sent }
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

      const session = await api.passkeyLoginFinish({
        flow_id: begin.flow_id,
        credential,
      })
      applyUser(session.user)
      bootstrapped.value = true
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
      /* 退出时忽略网络错误：服务端会话可能已经失效 */
    }
    clear()
  }

  return {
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
    canManage,
    applyUser,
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
