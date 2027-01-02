<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import PageHeader from '@/components/ui/PageHeader.vue'
import Card from '@/components/ui/Card.vue'
import UAlert from '@/components/ui/UAlert.vue'
import UAvatar from '@/components/ui/UAvatar.vue'
import UBadge from '@/components/ui/UBadge.vue'
import UButton from '@/components/ui/UButton.vue'
import UEmptyState from '@/components/ui/UEmptyState.vue'
import UField from '@/components/ui/UField.vue'
import UInput from '@/components/ui/UInput.vue'
import ULink from '@/components/ui/ULink.vue'
import ULoading from '@/components/ui/ULoading.vue'
import UModal from '@/components/ui/UModal.vue'
import USegmented from '@/components/ui/USegmented.vue'
import USwitch from '@/components/ui/USwitch.vue'
import UTextarea from '@/components/ui/UTextarea.vue'
import {
  ApiError,
  api,
  type FriendBlockItem,
  type FriendListItem,
  type FriendRequestItem,
  type SocialUser,
} from '@/api'
import { useAuthStore } from '@/stores/auth'
import { useFriendsStore } from '@/stores/friends'

type Tab = 'friends' | 'incoming' | 'outgoing' | 'blocks' | 'following'

interface ListState<T> {
  items: T[]
  cursor: string | null
  loading: boolean
  loadingMore: boolean
  error: string
  loaded: boolean
}

function makeList<T>(): ListState<T> {
  return { items: [], cursor: null, loading: false, loadingMore: false, error: '', loaded: false }
}

const auth = useAuthStore()
const friendsStore = useFriendsStore()

const activeTab = ref<Tab>('friends')
const lists = reactive({
  friends: makeList<FriendListItem>(),
  incoming: makeList<FriendRequestItem>(),
  outgoing: makeList<FriendRequestItem>(),
  blocks: makeList<FriendBlockItem>(),
  following: makeList<SocialUser>(),
})

const busyKey = ref<string | null>(null)
const feedback = ref('')
const actionError = ref('')
const policyBusy = ref(false)
let feedbackTimer: ReturnType<typeof setTimeout> | undefined

const summary = computed(() => friendsStore.summary)
const counts = computed(() => ({
  friends: summary.value?.friends ?? 0,
  incoming: summary.value?.incoming ?? 0,
  outgoing: summary.value?.outgoing ?? 0,
  blocks: summary.value?.blocks ?? 0,
}))

const tabOptions = computed<Array<{ value: Tab; label: string }>>(() => [
  { value: 'friends', label: `好友 ${counts.value.friends}` },
  { value: 'incoming', label: `收到的申请 ${counts.value.incoming}` },
  { value: 'outgoing', label: `已发送 ${counts.value.outgoing}` },
  { value: 'blocks', label: `黑名单 ${counts.value.blocks}` },
  { value: 'following', label: '我的关注' },
])

const allowRequests = computed({
  get: () => (summary.value?.request_policy ?? 'everyone') === 'everyone',
  set: (value: boolean) => {
    void togglePolicy(value)
  },
})

const addModalOpen = ref(false)
const addInput = ref('')
const addMessage = ref('')
const addError = ref('')
const addBusy = ref(false)

const confirmState = reactive({
  open: false,
  title: '',
  description: '',
  confirmText: '确认',
  danger: true,
})
let pendingConfirm: (() => Promise<unknown>) | null = null

const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i

function parseUserRef(raw: string): string | null {
  const trimmed = raw.trim()
  if (!trimmed) return null
  const linkMatch = trimmed.match(/\/user\/([0-9a-f-]{36})/i)
  const candidate = linkMatch?.[1] ?? trimmed
  return UUID_RE.test(candidate) ? candidate.toLowerCase() : null
}

function displayError(err: unknown, fallback: string): string {
  return err instanceof ApiError ? err.message : fallback
}

function flashFeedback(message: string) {
  feedback.value = message
  actionError.value = ''
  if (feedbackTimer) clearTimeout(feedbackTimer)
  feedbackTimer = setTimeout(() => {
    feedback.value = ''
    feedbackTimer = undefined
  }, 3600)
}

function formatDate(value?: string | null): string {
  if (!value) return '—'
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return '—'
  return date.toLocaleString('zh-CN', { hour12: false })
}

function resetList<T>(state: ListState<T>) {
  state.items = []
  state.cursor = null
  state.loading = false
  state.loadingMore = false
  state.error = ''
  state.loaded = false
}

function invalidateExcept(keep: Tab) {
  if (keep !== 'friends') resetList(lists.friends)
  if (keep !== 'incoming') resetList(lists.incoming)
  if (keep !== 'outgoing') resetList(lists.outgoing)
  if (keep !== 'blocks') resetList(lists.blocks)
  if (keep !== 'following') resetList(lists.following)
}

function isFriendUser(userId: string): boolean {
  return lists.friends.items.some((item) => item.user.id === userId)
}

async function loadList(tab: Tab, reset: boolean) {
  const state = lists[tab]
  if (reset) {
    state.loading = true
    state.error = ''
  } else {
    state.loadingMore = true
  }
  try {
    const params = {
      limit: 30,
      cursor: reset ? undefined : (state.cursor ?? undefined),
    }
    if (tab === 'friends') {
      const data = await api.listFriends(params)
      lists.friends.items = reset ? data.friends : [...lists.friends.items, ...data.friends]
      lists.friends.cursor = data.next_cursor
    } else if (tab === 'incoming') {
      const data = await api.listFriendRequests({ ...params, direction: 'incoming' })
      lists.incoming.items = reset ? data.requests : [...lists.incoming.items, ...data.requests]
      lists.incoming.cursor = data.next_cursor
    } else if (tab === 'outgoing') {
      const data = await api.listFriendRequests({ ...params, direction: 'outgoing' })
      lists.outgoing.items = reset ? data.requests : [...lists.outgoing.items, ...data.requests]
      lists.outgoing.cursor = data.next_cursor
    } else if (tab === 'blocks') {
      const data = await api.listFriendBlocks(params)
      lists.blocks.items = reset ? data.blocks : [...lists.blocks.items, ...data.blocks]
      lists.blocks.cursor = data.next_cursor
    } else {
      const userId = auth.user?.id ?? 'me'
      const data = await api.userFollowing(userId, params)
      lists.following.items = reset ? data.users : [...lists.following.items, ...data.users]
      lists.following.cursor = data.next_cursor
    }
    state.loaded = true
  } catch (err) {
    state.error = displayError(err, '加载列表失败')
  } finally {
    state.loading = false
    state.loadingMore = false
  }
}

async function refreshAfterAction() {
  await friendsStore.refreshSummary()
  const tab = activeTab.value
  await loadList(tab, true)
  invalidateExcept(tab)
  if (tab === 'following' && !lists.friends.loaded) void loadList('friends', true)
}

async function perform(key: string, action: () => Promise<unknown>, message: string) {
  if (busyKey.value) return
  busyKey.value = key
  actionError.value = ''
  try {
    await action()
    flashFeedback(message)
    await refreshAfterAction()
  } catch (err) {
    actionError.value = displayError(err, '操作失败，请稍后重试')
  } finally {
    busyKey.value = null
  }
}

function askConfirm(
  options: { title: string; description: string; confirmText: string; danger: boolean },
  action: () => Promise<unknown>,
) {
  Object.assign(confirmState, options, { open: true })
  pendingConfirm = action
}

async function runConfirm() {
  const action = pendingConfirm
  pendingConfirm = null
  confirmState.open = false
  if (action) await action()
}

function openAddModal() {
  addInput.value = ''
  addMessage.value = ''
  addError.value = ''
  addModalOpen.value = true
}

async function submitAddFriend() {
  if (addBusy.value) return
  const userId = parseUserRef(addInput.value)
  if (!userId) {
    addError.value = '请输入有效的用户 ID，或粘贴 /user/<uuid> 主页链接'
    return
  }
  addBusy.value = true
  addError.value = ''
  try {
    const result = await api.sendFriendRequest({
      user_id: userId,
      message: addMessage.value.trim() || undefined,
    })
    addModalOpen.value = false
    const name = result.relationship.user.display_name
    flashFeedback(
      result.status === 'accepted'
        ? `已与 ${name} 成为好友，并已自动互相关注`
        : `已向 ${name} 发送好友申请`,
    )
    await friendsStore.refreshSummary()
    await loadList(activeTab.value, true)
    invalidateExcept(activeTab.value)
  } catch (err) {
    addError.value = displayError(err, '发送好友申请失败')
  } finally {
    addBusy.value = false
  }
}

function acceptRequest(item: FriendRequestItem) {
  void perform(
    `accept:${item.relationship_id}`,
    () => api.acceptFriendRequest(item.relationship_id),
    `已添加 ${item.user.display_name} 为好友，并已自动互相关注`,
  )
}

function declineRequest(item: FriendRequestItem) {
  void perform(
    `decline:${item.relationship_id}`,
    () => api.declineFriendRequest(item.relationship_id),
    `已拒绝 ${item.user.display_name} 的好友申请`,
  )
}

function cancelRequest(item: FriendRequestItem) {
  void perform(
    `cancel:${item.relationship_id}`,
    () => api.cancelFriendRequest(item.relationship_id),
    `已撤回对 ${item.user.display_name} 的好友申请`,
  )
}

function removeFriend(item: FriendListItem) {
  askConfirm(
    {
      title: '删除好友',
      description: `删除与 ${item.user.display_name} 的好友关系后，双方仍保持当前关注关系；需要时可重新申请好友。`,
      confirmText: '删除好友',
      danger: true,
    },
    () =>
      perform(
        `remove:${item.user.id}`,
        () => api.removeFriend(item.user.id),
        `已删除好友 ${item.user.display_name}（关注关系保留）`,
      ),
  )
}

function blockUser(user: SocialUser) {
  askConfirm(
    {
      title: '加入黑名单',
      description: `加入黑名单后，将解除与 ${user.display_name} 的好友关系并取消双向关注，对方无法再关注你或向你发送好友申请。`,
      confirmText: '加入黑名单',
      danger: true,
    },
    () =>
      perform(
        `block:${user.id}`,
        () => api.blockUser(user.id),
        `已将 ${user.display_name} 加入黑名单`,
      ),
  )
}

function unblockUser(item: FriendBlockItem) {
  void perform(
    `unblock:${item.user.id}`,
    () => api.unblockUser(item.user.id),
    `已解除对 ${item.user.display_name} 的拉黑`,
  )
}

function unfollowUser(user: SocialUser) {
  if (isFriendUser(user.id)) {
    actionError.value = '已是好友，请先删除好友后再取消关注'
    return
  }
  void perform(
    `unfollow:${user.id}`,
    () => api.unfollowUser(user.id),
    `已取消关注 ${user.display_name}`,
  )
}

async function togglePolicy(next: boolean) {
  if (policyBusy.value) return
  policyBusy.value = true
  actionError.value = ''
  try {
    await friendsStore.updatePolicy(next ? 'everyone' : 'nobody')
    flashFeedback(next ? '已允许他人向你发送好友申请' : '已关闭新的好友申请')
  } catch (err) {
    actionError.value = displayError(err, '保存好友设置失败')
  } finally {
    policyBusy.value = false
  }
}

watch(activeTab, (tab) => {
  if (tab === 'following' && !lists.friends.loaded) void loadList('friends', true)
  if (!lists[tab].loaded) void loadList(tab, true)
})

onMounted(() => {
  void friendsStore.refreshSummary()
  void loadList(activeTab.value, true)
})

onBeforeUnmount(() => {
  if (feedbackTimer) clearTimeout(feedbackTimer)
})
</script>

<template>
  <div class="friends-page">
    <PageHeader
      title="好友与关注"
      description="关注追踪动态；互相关注或直接申请好友，对方同意即成为好友并自动互相关注。"
    >
      <template #actions>
        <ULink to="/user">我的主页</ULink>
        <UButton @click="openAddModal">添加好友</UButton>
      </template>
    </PageHeader>

    <UAlert v-if="actionError" variant="error">
      <span>{{ actionError }}</span>
    </UAlert>
    <UAlert v-if="feedback" variant="success">
      <span>{{ feedback }}</span>
    </UAlert>

    <section class="social-summary" aria-label="社交概览">
      <button
        type="button"
        class="summary-card"
        :class="{ active: activeTab === 'friends' }"
        @click="activeTab = 'friends'"
      >
        <strong>{{ counts.friends }}</strong>
        <span>好友</span>
      </button>
      <button
        type="button"
        class="summary-card"
        :class="{ active: activeTab === 'incoming' }"
        @click="activeTab = 'incoming'"
      >
        <strong>{{ counts.incoming }}</strong>
        <span>收到的申请</span>
        <UBadge v-if="counts.incoming > 0" tone="warning">待处理</UBadge>
      </button>
      <button
        type="button"
        class="summary-card"
        :class="{ active: activeTab === 'outgoing' }"
        @click="activeTab = 'outgoing'"
      >
        <strong>{{ counts.outgoing }}</strong>
        <span>已发送申请</span>
      </button>
      <button
        type="button"
        class="summary-card"
        :class="{ active: activeTab === 'blocks' }"
        @click="activeTab = 'blocks'"
      >
        <strong>{{ counts.blocks }}</strong>
        <span>黑名单</span>
      </button>
    </section>

    <div class="friends-toolbar">
      <USegmented v-model="activeTab" :options="tabOptions" aria-label="好友与关注分类" />
    </div>

    <!-- 好友 -->
    <Card v-if="activeTab === 'friends'" title="好友" icon="🤝">
      <UAlert v-if="lists.friends.error" variant="error">
        <span>{{ lists.friends.error }}</span>
        <template #action>
          <UButton outline @click="loadList('friends', true)">重试</UButton>
        </template>
      </UAlert>
      <ULoading v-else-if="lists.friends.loading && !lists.friends.items.length" text="正在加载好友…" />
      <template v-else>
        <ul v-if="lists.friends.items.length" class="social-list">
          <li v-for="item in lists.friends.items" :key="item.relationship_id" class="social-row">
            <UAvatar :name="item.user.display_name" />
            <div class="social-row__main">
              <div class="social-row__title">
                <strong>{{ item.user.display_name }}</strong>
                <UBadge tone="success">好友</UBadge>
              </div>
              <span class="social-row__sub">成为好友于 {{ formatDate(item.since) }}</span>
            </div>
            <div class="social-row__actions">
              <ULink :to="`/user/${item.user.id}`">主页</ULink>
              <UButton
                outline
                danger
                :loading="busyKey === `remove:${item.user.id}`"
                :disabled="Boolean(busyKey)"
                @click="removeFriend(item)"
              >
                删除好友
              </UButton>
              <UButton
                type="text"
                danger
                :loading="busyKey === `block:${item.user.id}`"
                :disabled="Boolean(busyKey)"
                @click="blockUser(item.user)"
              >
                拉黑
              </UButton>
            </div>
          </li>
        </ul>
        <UEmptyState v-else description="还没有好友。可以在用户主页点击「加好友」，或输入用户 ID / 主页链接添加。">
          <template #action>
            <UButton @click="openAddModal">添加好友</UButton>
          </template>
        </UEmptyState>
        <div v-if="lists.friends.cursor" class="social-load-more">
          <UButton
            outline
            :loading="lists.friends.loadingMore"
            :disabled="lists.friends.loadingMore"
            @click="loadList('friends', false)"
          >
            加载更多
          </UButton>
        </div>
      </template>
    </Card>

    <!-- 收到的申请 -->
    <Card v-else-if="activeTab === 'incoming'" title="收到的申请" icon="📥">
      <UAlert v-if="lists.incoming.error" variant="error">
        <span>{{ lists.incoming.error }}</span>
        <template #action>
          <UButton outline @click="loadList('incoming', true)">重试</UButton>
        </template>
      </UAlert>
      <ULoading v-else-if="lists.incoming.loading && !lists.incoming.items.length" text="正在加载申请…" />
      <template v-else>
        <ul v-if="lists.incoming.items.length" class="social-list">
          <li v-for="item in lists.incoming.items" :key="item.relationship_id" class="social-row">
            <UAvatar :name="item.user.display_name" />
            <div class="social-row__main">
              <div class="social-row__title">
                <strong>{{ item.user.display_name }}</strong>
                <UBadge tone="warning">待处理</UBadge>
              </div>
              <p v-if="item.message" class="social-row__message">「{{ item.message }}」</p>
              <span class="social-row__sub">申请于 {{ formatDate(item.created_at) }} · 同意后将自动互相关注</span>
            </div>
            <div class="social-row__actions">
              <ULink :to="`/user/${item.user.id}`">主页</ULink>
              <UButton
                :loading="busyKey === `accept:${item.relationship_id}`"
                :disabled="Boolean(busyKey)"
                @click="acceptRequest(item)"
              >
                接受
              </UButton>
              <UButton
                outline
                :loading="busyKey === `decline:${item.relationship_id}`"
                :disabled="Boolean(busyKey)"
                @click="declineRequest(item)"
              >
                拒绝
              </UButton>
            </div>
          </li>
        </ul>
        <UEmptyState v-else description="暂时没有收到新的好友申请。" />
        <div v-if="lists.incoming.cursor" class="social-load-more">
          <UButton
            outline
            :loading="lists.incoming.loadingMore"
            :disabled="lists.incoming.loadingMore"
            @click="loadList('incoming', false)"
          >
            加载更多
          </UButton>
        </div>
      </template>
    </Card>

    <!-- 已发送 -->
    <Card v-else-if="activeTab === 'outgoing'" title="已发送申请" icon="📤">
      <UAlert v-if="lists.outgoing.error" variant="error">
        <span>{{ lists.outgoing.error }}</span>
        <template #action>
          <UButton outline @click="loadList('outgoing', true)">重试</UButton>
        </template>
      </UAlert>
      <ULoading v-else-if="lists.outgoing.loading && !lists.outgoing.items.length" text="正在加载申请…" />
      <template v-else>
        <ul v-if="lists.outgoing.items.length" class="social-list">
          <li v-for="item in lists.outgoing.items" :key="item.relationship_id" class="social-row">
            <UAvatar :name="item.user.display_name" />
            <div class="social-row__main">
              <div class="social-row__title">
                <strong>{{ item.user.display_name }}</strong>
                <UBadge tone="neutral">已发送</UBadge>
              </div>
              <p v-if="item.message" class="social-row__message">「{{ item.message }}」</p>
              <span class="social-row__sub">发送于 {{ formatDate(item.created_at) }}</span>
            </div>
            <div class="social-row__actions">
              <ULink :to="`/user/${item.user.id}`">主页</ULink>
              <UButton
                outline
                :loading="busyKey === `cancel:${item.relationship_id}`"
                :disabled="Boolean(busyKey)"
                @click="cancelRequest(item)"
              >
                撤回申请
              </UButton>
            </div>
          </li>
        </ul>
        <UEmptyState v-else description="暂时没有已发送的好友申请。">
          <template #action>
            <UButton @click="openAddModal">添加好友</UButton>
          </template>
        </UEmptyState>
        <div v-if="lists.outgoing.cursor" class="social-load-more">
          <UButton
            outline
            :loading="lists.outgoing.loadingMore"
            :disabled="lists.outgoing.loadingMore"
            @click="loadList('outgoing', false)"
          >
            加载更多
          </UButton>
        </div>
      </template>
    </Card>

    <!-- 黑名单 -->
    <Card v-else-if="activeTab === 'blocks'" title="黑名单" icon="🚫">
      <UAlert v-if="lists.blocks.error" variant="error">
        <span>{{ lists.blocks.error }}</span>
        <template #action>
          <UButton outline @click="loadList('blocks', true)">重试</UButton>
        </template>
      </UAlert>
      <ULoading v-else-if="lists.blocks.loading && !lists.blocks.items.length" text="正在加载黑名单…" />
      <template v-else>
        <ul v-if="lists.blocks.items.length" class="social-list">
          <li v-for="item in lists.blocks.items" :key="item.user.id" class="social-row">
            <UAvatar :name="item.user.display_name" />
            <div class="social-row__main">
              <div class="social-row__title">
                <strong>{{ item.user.display_name }}</strong>
                <UBadge tone="danger">已拉黑</UBadge>
              </div>
              <span class="social-row__sub">拉黑于 {{ formatDate(item.blocked_at) }} · 解除后不恢复关注与好友</span>
            </div>
            <div class="social-row__actions">
              <UButton
                outline
                :loading="busyKey === `unblock:${item.user.id}`"
                :disabled="Boolean(busyKey)"
                @click="unblockUser(item)"
              >
                解除拉黑
              </UButton>
            </div>
          </li>
        </ul>
        <UEmptyState v-else description="黑名单为空。拉黑会解除好友关系并取消双向关注。" />
        <div v-if="lists.blocks.cursor" class="social-load-more">
          <UButton
            outline
            :loading="lists.blocks.loadingMore"
            :disabled="lists.blocks.loadingMore"
            @click="loadList('blocks', false)"
          >
            加载更多
          </UButton>
        </div>
      </template>
    </Card>

    <!-- 我的关注 -->
    <Card v-else title="我的关注" icon="👀">
      <UAlert v-if="lists.following.error" variant="error">
        <span>{{ lists.following.error }}</span>
        <template #action>
          <UButton outline @click="loadList('following', true)">重试</UButton>
        </template>
      </UAlert>
      <ULoading v-else-if="lists.following.loading && !lists.following.items.length" text="正在加载关注列表…" />
      <template v-else>
        <ul v-if="lists.following.items.length" class="social-list">
          <li v-for="user in lists.following.items" :key="user.id" class="social-row">
            <UAvatar :name="user.display_name" />
            <div class="social-row__main">
              <div class="social-row__title">
                <strong>{{ user.display_name }}</strong>
                <UBadge v-if="isFriendUser(user.id)" tone="success">好友</UBadge>
              </div>
              <span class="social-row__sub">
                {{ isFriendUser(user.id) ? '已是好友，需先删除好友后才能取消关注' : '单向或互相关注均可追踪动态' }}
              </span>
            </div>
            <div class="social-row__actions">
              <ULink :to="`/user/${user.id}`">主页</ULink>
              <UButton
                outline
                :title="isFriendUser(user.id) ? '已是好友，请先删除好友后再取消关注' : '取消关注'"
                :loading="busyKey === `unfollow:${user.id}`"
                :disabled="Boolean(busyKey) || isFriendUser(user.id)"
                @click="unfollowUser(user)"
              >
                取消关注
              </UButton>
            </div>
          </li>
        </ul>
        <UEmptyState v-else description="还没有关注任何人。可以在用户主页点击「关注」追踪 TA 的动态。" />
        <div v-if="lists.following.cursor" class="social-load-more">
          <UButton
            outline
            :loading="lists.following.loadingMore"
            :disabled="lists.following.loadingMore"
            @click="loadList('following', false)"
          >
            加载更多
          </UButton>
        </div>
      </template>
    </Card>

    <Card title="好友设置" icon="🔒">
      <div class="friend-setting">
        <div>
          <strong>允许他人向我发送好友申请</strong>
          <p>
            关闭后其他人无法向你发送新的好友申请，已有申请仍可接受或拒绝；不影响关注功能与关注动态。
          </p>
        </div>
        <USwitch
          v-model="allowRequests"
          :disabled="policyBusy"
          checked-label="已开启"
          unchecked-label="已关闭"
        />
      </div>
    </Card>

    <UModal
      :open="addModalOpen"
      title="添加好友"
      description="输入用户 ID 或粘贴用户主页链接（/user/<uuid>）；对方同意后自动互相关注。"
      @close="addModalOpen = false"
    >
      <div class="friend-add-form">
        <UField
          label="用户 ID 或主页链接"
          for-id="friend-add-user"
          hint="支持纯 UUID 或 /user/<uuid> 链接"
        >
          <UInput
            id="friend-add-user"
            v-model="addInput"
            type="text"
            placeholder="粘贴主页链接或输入用户 ID"
            autocomplete="off"
          />
        </UField>
        <UField label="附言" optional hint="最多 120 字" for-id="friend-add-message">
          <UTextarea
            id="friend-add-message"
            v-model="addMessage"
            rows="3"
            maxlength="120"
            placeholder="介绍一下自己，或者说明来意…"
          />
        </UField>
        <p class="friend-add-count">{{ addMessage.length }} / 120</p>
        <UAlert v-if="addError" variant="error"><span>{{ addError }}</span></UAlert>
      </div>
      <template #footer>
        <UButton outline :disabled="addBusy" @click="addModalOpen = false">取消</UButton>
        <UButton :loading="addBusy" :disabled="addBusy" @click="submitAddFriend">
          发送申请
        </UButton>
      </template>
    </UModal>

    <UModal
      :open="confirmState.open"
      :title="confirmState.title"
      :description="confirmState.description"
      size="small"
      @close="confirmState.open = false"
    >
      <template #footer>
        <UButton outline :disabled="Boolean(busyKey)" @click="confirmState.open = false">
          取消
        </UButton>
        <UButton
          :danger="confirmState.danger"
          :loading="Boolean(busyKey)"
          :disabled="Boolean(busyKey)"
          @click="runConfirm"
        >
          {{ confirmState.confirmText }}
        </UButton>
      </template>
    </UModal>
  </div>
</template>

<style scoped>
.friends-page {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.social-summary {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 12px;
}

.summary-card {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 4px;
  padding: 14px 16px;
  border: 1px solid var(--border);
  border-radius: 14px;
  background: var(--surface);
  box-shadow: var(--shadow);
  color: var(--text);
  font: inherit;
  text-align: left;
  cursor: pointer;
  transition: border-color 0.2s ease, background-color 0.2s ease;
}

.summary-card:hover,
.summary-card.active {
  border-color: var(--accent);
  background: var(--accent-10);
}

.summary-card:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.summary-card strong {
  font-size: 22px;
  font-weight: 700;
  line-height: 1.2;
  font-variant-numeric: tabular-nums;
}

.summary-card span {
  color: var(--text-muted);
  font-size: 12px;
}

.friends-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.social-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.social-row {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface-strong);
}

.social-row__main {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
  gap: 3px;
}

.social-row__title {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.social-row__title strong {
  color: var(--text);
  font-size: 14px;
  font-weight: 600;
}

.social-row__message {
  color: var(--text);
  font-size: 13px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.social-row__sub {
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.5;
}

.social-row__actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
}

.social-load-more {
  display: flex;
  justify-content: center;
  margin-top: 12px;
}

.friend-setting {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 12px 18px;
}

.friend-setting strong {
  color: var(--text);
  font-size: 14px;
  font-weight: 600;
}

.friend-setting p {
  margin-top: 4px;
  max-width: 640px;
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.6;
}

.friend-add-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.friend-add-count {
  color: var(--text-muted);
  font-size: 11px;
  text-align: right;
}

@media (max-width: 760px) {
  .social-summary {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .social-row {
    flex-wrap: wrap;
  }

  .social-row__actions {
    width: 100%;
    justify-content: flex-start;
  }
}
</style>
