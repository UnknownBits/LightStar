<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import UAvatar from '@/components/ui/UAvatar.vue'
import UBadge from '@/components/ui/UBadge.vue'
import UButton from '@/components/ui/UButton.vue'
import UDrawer from '@/components/ui/UDrawer.vue'
import UField from '@/components/ui/UField.vue'
import UModal from '@/components/ui/UModal.vue'
import UTextarea from '@/components/ui/UTextarea.vue'
import {
  ApiError,
  api,
  type FollowStatus,
  type FriendStatusResponse,
  type SocialUser,
} from '@/api'
import { useAuthStore } from '@/stores/auth'
import { useFriendsStore } from '@/stores/friends'

type FollowListKind = 'followers' | 'following'
type ConfirmKind = 'accept' | 'remove-friend' | 'block'

const props = withDefaults(
  defineProps<{
    targetId: string
    targetName: string
    followersCount?: number
    followingCount?: number
    isSelf?: boolean
  }>(),
  {
    followersCount: 0,
    followingCount: 0,
    isSelf: false,
  },
)

const emit = defineEmits<{ changed: [] }>()

const router = useRouter()
const auth = useAuthStore()
const friendsStore = useFriendsStore()

const followStatus = ref<FollowStatus>({ following: false, followed_by: false, mutual: false })
const friendStatus = ref<FriendStatusResponse>({ status: 'none', relationship_id: null })
const localFollowers = ref(props.followersCount)
const localFollowing = ref(props.followingCount)
const loading = ref(false)
const busy = ref<string | null>(null)
const error = ref('')
const notice = ref('')
const copyLabel = ref('复制主页链接')

const addModalOpen = ref(false)
const requestMessage = ref('')
const confirmOpen = ref(false)
const confirmKind = ref<ConfirmKind | null>(null)

const drawerOpen = ref(false)
const drawerKind = ref<FollowListKind>('followers')
const drawerUsers = ref<SocialUser[]>([])
const drawerCursor = ref<string | null>(null)
const drawerLoading = ref(false)
const drawerError = ref('')

let seq = 0
let noticeTimer: ReturnType<typeof setTimeout> | undefined
let copyTimer: ReturnType<typeof setTimeout> | undefined

const canFriend = computed(() => auth.isAuthenticated && auth.can('friend:manage'))
const isFriend = computed(() => friendStatus.value.status === 'friends')
const showFollowControls = computed(() => !props.isSelf && auth.isAuthenticated)
const showFriendControls = computed(() => !props.isSelf && canFriend.value)

const drawerTitle = computed(() =>
  drawerKind.value === 'followers' ? '粉丝' : '关注',
)

const confirmTitle = computed(() => {
  switch (confirmKind.value) {
    case 'accept':
      return '接受好友申请'
    case 'remove-friend':
      return '删除好友'
    case 'block':
      return '加入黑名单'
    default:
      return ''
  }
})

const confirmDescription = computed(() => {
  switch (confirmKind.value) {
    case 'accept':
      return `同意 ${props.targetName} 的好友申请后，你们将成为好友，并自动互相关注。`
    case 'remove-friend':
      return `删除与 ${props.targetName} 的好友关系后，双方仍保持当前关注关系；需要时可重新申请好友。`
    case 'block':
      return `加入黑名单后，将解除与 ${props.targetName} 的好友关系并取消双向关注，对方无法再关注你或向你发送好友申请。`
    default:
      return ''
  }
})

const confirmText = computed(() => {
  switch (confirmKind.value) {
    case 'accept':
      return '接受并互相关注'
    case 'remove-friend':
      return '删除好友'
    case 'block':
      return '加入黑名单'
    default:
      return '确认'
  }
})

function flashNotice(message: string) {
  notice.value = message
  error.value = ''
  if (noticeTimer) clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => {
    notice.value = ''
    noticeTimer = undefined
  }, 3200)
}

function setError(err: unknown, fallback: string) {
  error.value = err instanceof ApiError ? err.message : fallback
  notice.value = ''
}

watch(
  () => props.followersCount,
  (value) => {
    localFollowers.value = value ?? 0
  },
)
watch(
  () => props.followingCount,
  (value) => {
    localFollowing.value = value ?? 0
  },
)

async function loadStatuses() {
  const target = props.targetId
  const currentSeq = ++seq
  error.value = ''
  if (!target || !auth.isAuthenticated) {
    followStatus.value = { following: false, followed_by: false, mutual: false }
    friendStatus.value = { status: 'none', relationship_id: null }
    return
  }
  if (props.isSelf) {
    followStatus.value = { following: false, followed_by: false, mutual: false }
    friendStatus.value = { status: 'self', relationship_id: null }
    return
  }
  loading.value = true
  try {
    const [follow, friend] = await Promise.all([
      api.followStatus(target),
      canFriend.value
        ? api.friendStatus(target)
        : Promise.resolve<FriendStatusResponse | null>(null),
    ])
    if (currentSeq !== seq) return
    followStatus.value = follow
    friendStatus.value = friend ?? { status: 'none', relationship_id: null }
  } catch (err) {
    if (currentSeq !== seq) return
    setError(err, '加载社交关系失败')
  } finally {
    if (currentSeq === seq) loading.value = false
  }
}

watch(
  () => [props.targetId, props.isSelf, auth.user?.id, canFriend.value],
  () => {
    requestMessage.value = ''
    addModalOpen.value = false
    confirmOpen.value = false
    drawerOpen.value = false
    void loadStatuses()
  },
  { immediate: true },
)

async function runAction(key: string, action: () => Promise<void>, successMessage: string) {
  if (busy.value) return
  busy.value = key
  error.value = ''
  try {
    await action()
    if (successMessage) flashNotice(successMessage)
    else error.value = ''
    emit('changed')
  } catch (err) {
    const message = err instanceof ApiError ? err.message : '操作失败，请稍后重试'
    await loadStatuses()
    error.value = message
    notice.value = ''
  } finally {
    busy.value = null
  }
}

function goToUser(id: string) {
  drawerOpen.value = false
  void router.push(`/user/${id}`)
}

async function follow() {
  await runAction(
    'follow',
    async () => {
      await api.followUser(props.targetId)
      const wasFollowing = followStatus.value.following
      followStatus.value = {
        ...followStatus.value,
        following: true,
        mutual: followStatus.value.followed_by,
      }
      if (!wasFollowing) localFollowers.value += 1
    },
    followStatus.value.followed_by ? '已回关' : '已关注',
  )
}

async function unfollow() {
  if (isFriend.value) {
    error.value = '已是好友，请先删除好友后再取消关注'
    return
  }
  await runAction(
    'unfollow',
    async () => {
      const wasFollowing = followStatus.value.following
      await api.unfollowUser(props.targetId)
      followStatus.value = { ...followStatus.value, following: false, mutual: false }
      if (wasFollowing) localFollowers.value = Math.max(0, localFollowers.value - 1)
    },
    '已取消关注',
  )
}

function openAddFriend() {
  requestMessage.value = ''
  addModalOpen.value = true
}

async function submitFriendRequest() {
  await runAction(
    'request',
    async () => {
      const previousFollow = { ...followStatus.value }
      const result = await api.sendFriendRequest({
        user_id: props.targetId,
        message: requestMessage.value.trim() || undefined,
      })
      addModalOpen.value = false
      requestMessage.value = ''
      if (result.status === 'accepted') {
        followStatus.value = { following: true, followed_by: true, mutual: true }
        if (!previousFollow.following) localFollowers.value += 1
        if (!previousFollow.followed_by) localFollowing.value += 1
        friendStatus.value = {
          status: 'friends',
          relationship_id: result.relationship.relationship_id,
        }
        await friendsStore.refreshSummary()
        flashNotice('已添加为好友，并已互相关注')
        return
      }
      friendStatus.value = {
        status: 'outgoing_pending',
        relationship_id: result.relationship.relationship_id,
      }
      await friendsStore.refreshSummary()
      flashNotice('好友申请已发送')
    },
    '',
  )
}

function requestAccept() {
  const relationshipId = friendStatus.value.relationship_id
  if (!relationshipId) return
  if (followStatus.value.mutual) {
    void confirmAction('accept')
  } else {
    confirmKind.value = 'accept'
    confirmOpen.value = true
  }
}

async function confirmAction(kind: ConfirmKind) {
  confirmOpen.value = false
  const relationshipId = friendStatus.value.relationship_id
  if (kind === 'accept') {
    if (!relationshipId) return
    await runAction(
      'accept',
      async () => {
        const previousFollow = { ...followStatus.value }
        await api.acceptFriendRequest(relationshipId)
        followStatus.value = { following: true, followed_by: true, mutual: true }
        if (!previousFollow.following) localFollowers.value += 1
        if (!previousFollow.followed_by) localFollowing.value += 1
        friendStatus.value = { status: 'friends', relationship_id: relationshipId }
        await friendsStore.refreshSummary()
      },
      '已添加为好友，并已互相关注',
    )
    return
  }
  if (kind === 'remove-friend') {
    await runAction(
      'remove',
      async () => {
        await api.removeFriend(props.targetId)
        friendStatus.value = { status: 'none', relationship_id: null }
        await friendsStore.refreshSummary()
      },
      '已删除好友，关注关系保留',
    )
    return
  }
  if (kind === 'block') {
    await runAction(
      'block',
      async () => {
        const previousFollow = { ...followStatus.value }
        await api.blockUser(props.targetId)
        if (previousFollow.following) localFollowers.value = Math.max(0, localFollowers.value - 1)
        if (previousFollow.followed_by) localFollowing.value = Math.max(0, localFollowing.value - 1)
        followStatus.value = { following: false, followed_by: false, mutual: false }
        await loadStatuses()
        await friendsStore.refreshSummary()
      },
      '已加入黑名单',
    )
  }
}

async function declineIncoming() {
  const relationshipId = friendStatus.value.relationship_id
  if (!relationshipId) return
  await runAction(
    'decline',
    async () => {
      await api.declineFriendRequest(relationshipId)
      friendStatus.value = { status: 'none', relationship_id: null }
      await friendsStore.refreshSummary()
    },
    '已拒绝好友申请',
  )
}

async function cancelOutgoing() {
  const relationshipId = friendStatus.value.relationship_id
  if (!relationshipId) return
  await runAction(
    'cancel',
    async () => {
      await api.cancelFriendRequest(relationshipId)
      friendStatus.value = { status: 'none', relationship_id: null }
      await friendsStore.refreshSummary()
    },
    '已撤回好友申请',
  )
}

async function unblock() {
  await runAction(
    'unblock',
    async () => {
      await api.unblockUser(props.targetId)
      friendStatus.value = { status: 'none', relationship_id: null }
      await loadStatuses()
      await friendsStore.refreshSummary()
    },
    '已解除拉黑',
  )
}

function askRemoveFriend() {
  confirmKind.value = 'remove-friend'
  confirmOpen.value = true
}

function askBlock() {
  confirmKind.value = 'block'
  confirmOpen.value = true
}

async function copyProfileLink() {
  const url = `${window.location.origin}/user/${props.targetId}`
  try {
    await navigator.clipboard.writeText(url)
    copyLabel.value = '已复制链接'
  } catch {
    copyLabel.value = '复制失败'
  }
  if (copyTimer) clearTimeout(copyTimer)
  copyTimer = setTimeout(() => {
    copyLabel.value = '复制主页链接'
    copyTimer = undefined
  }, 1800)
}

async function openFollowList(kind: FollowListKind) {
  drawerKind.value = kind
  drawerOpen.value = true
  drawerUsers.value = []
  drawerCursor.value = null
  drawerError.value = ''
  await loadFollowList(true)
}

async function loadFollowList(reset: boolean) {
  const kind = drawerKind.value
  drawerLoading.value = true
  drawerError.value = ''
  try {
    const params = { limit: 30, cursor: reset ? undefined : (drawerCursor.value ?? undefined) }
    const data =
      kind === 'followers'
        ? await api.userFollowers(props.targetId, params)
        : await api.userFollowing(props.targetId, params)
    drawerUsers.value = reset ? data.users : [...drawerUsers.value, ...data.users]
    drawerCursor.value = data.next_cursor
  } catch (err) {
    drawerError.value = err instanceof ApiError ? err.message : '加载列表失败'
  } finally {
    drawerLoading.value = false
  }
}

onBeforeUnmount(() => {
  seq += 1
  if (noticeTimer) clearTimeout(noticeTimer)
  if (copyTimer) clearTimeout(copyTimer)
})
</script>

<template>
  <div class="social-bar">
    <div class="social-bar__controls">
      <div v-if="showFollowControls" class="social-bar__actions">
        <template v-if="!followStatus.following">
          <UButton
            type="primary"
            :loading="busy === 'follow'"
            :disabled="Boolean(busy)"
            @click="follow"
          >
            {{ followStatus.followed_by ? '回关' : '关注' }}
          </UButton>
        </template>
        <template v-else>
          <UBadge v-if="followStatus.mutual" tone="accent">互相关注</UBadge>
          <UBadge v-else tone="neutral">已关注</UBadge>
          <UButton
            outline
            :title="isFriend ? '已是好友，请先删除好友后再取消关注' : '取消关注'"
            :loading="busy === 'unfollow'"
            :disabled="Boolean(busy) || isFriend"
            @click="unfollow"
          >
            取消关注
          </UButton>
        </template>
      </div>

      <div v-if="showFriendControls" class="social-bar__actions">
        <template v-if="friendStatus.status === 'none'">
          <UButton outline :loading="busy === 'request'" :disabled="Boolean(busy)" @click="openAddFriend">
            加好友
          </UButton>
        </template>
        <template v-else-if="friendStatus.status === 'outgoing_pending'">
          <UBadge tone="warning">已发送申请</UBadge>
          <UButton
            outline
            :loading="busy === 'cancel'"
            :disabled="Boolean(busy)"
            @click="cancelOutgoing"
          >
            撤回申请
          </UButton>
        </template>
        <template v-else-if="friendStatus.status === 'incoming_pending'">
          <UButton
            type="primary"
            :loading="busy === 'accept'"
            :disabled="Boolean(busy)"
            @click="requestAccept"
          >
            接受
          </UButton>
          <UButton
            outline
            :loading="busy === 'decline'"
            :disabled="Boolean(busy)"
            @click="declineIncoming"
          >
            拒绝
          </UButton>
        </template>
        <template v-else-if="friendStatus.status === 'friends'">
          <UBadge tone="success">已是好友</UBadge>
          <UButton
            outline
            danger
            :loading="busy === 'remove'"
            :disabled="Boolean(busy)"
            @click="askRemoveFriend"
          >
            删除好友
          </UButton>
        </template>
        <template v-else-if="friendStatus.status === 'blocked_by_me'">
          <UBadge tone="danger">已拉黑</UBadge>
          <UButton
            outline
            :loading="busy === 'unblock'"
            :disabled="Boolean(busy)"
            @click="unblock"
          >
            解除拉黑
          </UButton>
        </template>
        <UButton
          v-if="friendStatus.status !== 'blocked_by_me'"
          type="text"
          danger
          :loading="busy === 'block'"
          :disabled="Boolean(busy)"
          @click="askBlock"
        >
          拉黑
        </UButton>
      </div>

      <UButton
        v-if="isSelf && canFriend"
        outline
        @click="router.push('/friends')"
      >
        好友与关注
      </UButton>
    </div>

    <div class="social-bar__meta">
      <button type="button" class="social-count" :disabled="loading" @click="openFollowList('followers')">
        <strong>{{ localFollowers }}</strong>
        <span>粉丝</span>
      </button>
      <button type="button" class="social-count" :disabled="loading" @click="openFollowList('following')">
        <strong>{{ localFollowing }}</strong>
        <span>关注</span>
      </button>
      <UButton outline @click="copyProfileLink">{{ copyLabel }}</UButton>
    </div>

    <p
      v-if="isFriend && followStatus.following"
      class="social-hint"
    >
      已是好友，需先删除好友后才能取消关注
    </p>
    <p v-if="notice" class="social-feedback social-feedback--ok" role="status" aria-live="polite">
      {{ notice }}
    </p>
    <p v-if="error" class="social-feedback social-feedback--error" role="alert">
      {{ error }}
    </p>

    <UModal
      :open="addModalOpen"
      title="添加好友"
      :description="`向 ${targetName} 发送好友申请；同意后将自动互相关注。`"
      size="small"
      @close="addModalOpen = false"
    >
      <UField label="附言" optional hint="可选，最多 120 字">
        <UTextarea
          v-model="requestMessage"
          rows="3"
          maxlength="120"
          placeholder="介绍一下自己，或者说明来意…"
        />
      </UField>
      <p class="social-modal-count">{{ requestMessage.length }} / 120</p>
      <template #footer>
        <UButton outline :disabled="Boolean(busy)" @click="addModalOpen = false">取消</UButton>
        <UButton :loading="busy === 'request'" :disabled="Boolean(busy)" @click="submitFriendRequest">
          发送申请
        </UButton>
      </template>
    </UModal>

    <UModal
      :open="confirmOpen"
      :title="confirmTitle"
      :description="confirmDescription"
      size="small"
      @close="confirmOpen = false"
    >
      <template #footer>
        <UButton outline :disabled="Boolean(busy)" @click="confirmOpen = false">取消</UButton>
        <UButton
          :danger="confirmKind !== 'accept'"
          :loading="Boolean(busy)"
          :disabled="Boolean(busy)"
          @click="confirmKind && confirmAction(confirmKind)"
        >
          {{ confirmText }}
        </UButton>
      </template>
    </UModal>

    <UDrawer
      :open="drawerOpen"
      :title="`${targetName} 的${drawerTitle}`"
      :subtitle="drawerKind === 'followers' ? '关注了 TA 的成员' : 'TA 关注的成员'"
      @close="drawerOpen = false"
    >
      <UAlert v-if="drawerError" variant="error">
        <span>{{ drawerError }}</span>
        <template #action>
          <UButton outline @click="loadFollowList(true)">重试</UButton>
        </template>
      </UAlert>
      <ul v-if="drawerUsers.length" class="social-user-list">
        <li v-for="user in drawerUsers" :key="user.id" class="social-user-row">
          <UAvatar :name="user.display_name" />
          <div class="social-user-row__text">
            <strong>{{ user.display_name }}</strong>
            <span>{{ user.id }}</span>
          </div>
          <UButton outline @click="goToUser(user.id)">
            查看主页
          </UButton>
        </li>
      </ul>
      <p v-else-if="drawerLoading" class="social-drawer-empty">正在加载…</p>
      <p v-else class="social-drawer-empty">暂无成员</p>
      <template #footer>
        <UButton
          v-if="drawerCursor"
          outline
          :loading="drawerLoading"
          @click="loadFollowList(false)"
        >
          加载更多
        </UButton>
        <UButton outline @click="drawerOpen = false">关闭</UButton>
      </template>
    </UDrawer>
  </div>
</template>

<style scoped>
.social-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  gap: 10px 16px;
  min-width: 0;
}

.social-bar__controls {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
  min-width: 0;
}

.social-bar__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.social-bar__meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-left: auto;
}

.social-count {
  display: inline-flex;
  align-items: baseline;
  gap: 4px;
  padding: 5px 11px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--surface-strong);
  color: var(--text);
  font: inherit;
  font-size: 12px;
  cursor: pointer;
  transition: border-color 0.2s ease, background-color 0.2s ease;
}

.social-count:hover {
  border-color: var(--accent);
  background: var(--accent-10);
}

.social-count:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.social-count strong {
  font-size: 14px;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}

.social-count span {
  color: var(--text-muted);
}

.social-hint,
.social-feedback {
  flex-basis: 100%;
  margin: 0;
  font-size: 12px;
  line-height: 1.5;
}

.social-hint {
  color: var(--text-muted);
}

.social-feedback--ok {
  color: var(--success);
  font-weight: 600;
}

.social-feedback--error {
  color: var(--danger);
}

.social-modal-count {
  margin-top: 4px;
  text-align: right;
  color: var(--text-muted);
  font-size: 11px;
}

.social-user-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.social-user-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface-strong);
}

.social-user-row__text {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}

.social-user-row__text strong {
  overflow: hidden;
  color: var(--text);
  font-size: 13px;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.social-user-row__text span {
  overflow: hidden;
  color: var(--text-muted);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 11px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.social-drawer-empty {
  padding: 24px 0;
  text-align: center;
  color: var(--text-muted);
  font-size: 13px;
}
</style>
