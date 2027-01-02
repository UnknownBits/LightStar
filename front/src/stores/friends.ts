import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import { ApiError, api, type FriendRequestPolicy, type FriendSummary } from '@/api'
import { useAuthStore } from '@/stores/auth'

/** 好友摘要缓存：导航角标与好友页共享，操作后主动刷新，MVP 不轮询。 */
export const useFriendsStore = defineStore('friends', () => {
  const summary = ref<FriendSummary | null>(null)
  const loading = ref(false)
  const error = ref('')
  let requestSeq = 0

  const canUse = computed(() => {
    const auth = useAuthStore()
    return auth.isAuthenticated && auth.can('friend:manage')
  })
  const incomingCount = computed(() => summary.value?.incoming ?? 0)

  async function refreshSummary() {
    const seq = ++requestSeq
    loading.value = true
    error.value = ''
    try {
      const data = await api.friendSummary()
      if (seq === requestSeq) summary.value = data
      return data
    } catch (err) {
      if (seq === requestSeq) {
        error.value = err instanceof ApiError ? err.message : '加载好友摘要失败'
      }
      return null
    } finally {
      if (seq === requestSeq) loading.value = false
    }
  }

  function setSummary(next: FriendSummary) {
    summary.value = next
  }

  async function updatePolicy(policy: FriendRequestPolicy) {
    const result = await api.updateFriendSettings({ request_policy: policy })
    if (summary.value) {
      summary.value = { ...summary.value, request_policy: result.request_policy }
    }
    return result
  }

  function clear() {
    requestSeq += 1
    summary.value = null
    loading.value = false
    error.value = ''
  }

  return {
    summary,
    loading,
    error,
    canUse,
    incomingCount,
    refreshSummary,
    setSummary,
    updatePolicy,
    clear,
  }
})
