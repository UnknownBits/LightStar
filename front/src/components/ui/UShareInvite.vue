<script setup lang="ts">
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  useId,
  watch,
  type CSSProperties,
} from 'vue'
import { createNamespace } from '@/utils/com-factory'
import {
  SHARE_MOTION,
  lerp,
  runMotion,
  spring,
  type MotionTrack,
} from '@/utils/share-invite-motion'
import type {
  ShareInviteLocale,
  ShareInviteMember,
  ShareInviteRole,
  ShareInviteTone,
} from '@/utils/ui'

type InviteRole = Exclude<ShareInviteRole, 'Owner'>
type CopyState = 'idle' | 'copied' | 'failed'
type SendState = 'idle' | 'sending' | 'sent'
type MorphStyle = {
  left: number
  top: number
  width: number
  height: number
  paddingLeft: number
  gap: number
  fontSize: number
  fontWeight: number
}

const props = withDefaults(
  defineProps<{
    /** 分享标题，例如 `Q4 Plan`。 */
    title?: string
    /** 场景建议高度（px），内容较多时布局会相应延展。 */
    height?: number
    /** 覆盖系统的减少动态效果偏好；减少动态效果仍保留完整交互状态。 */
    reducedMotion?: boolean
    /** 面板语言，默认 en。 */
    locale?: ShareInviteLocale
    /** 复制链接时写入的 hash，默认 q4-plan。 */
    shareHash?: string
    /** 是否显示底部 open / close 形变切换控件。 */
    showToggle?: boolean
    /** 初始成员列表。 */
    members?: ShareInviteMember[]
    /** 初始邀请权限。 */
    defaultRole?: InviteRole
  }>(),
  {
    title: 'Q4 Plan',
    height: 500,
    reducedMotion: undefined,
    locale: 'en',
    shareHash: 'q4-plan',
    showToggle: true,
    defaultRole: 'Editor',
    members: undefined,
  },
)

const emit = defineEmits<{
  open: []
  close: []
  /** 本地模拟邀请发送完成（不会发送真实邮件或权限请求）。 */
  invite: [members: ShareInviteMember[]]
  copied: [url: string]
}>()

const bem = createNamespace('share-invite')
const panelId = `u-share-invite-${useId()}`

const DEFAULT_MEMBERS: ShareInviteMember[] = [
  { name: 'Ava Chen', initials: 'AC', role: 'Owner', tone: 'sand', email: 'ava.chen@example.com' },
  {
    name: 'Marco Rossi',
    initials: 'MR',
    role: 'Editor',
    tone: 'sage',
    email: 'marco.rossi@example.com',
  },
  {
    name: 'Lena Park',
    initials: 'LP',
    role: 'Viewer',
    tone: 'lilac',
    email: 'lena.park@example.com',
  },
]

interface Copy {
  shareTitle: string
  share: string
  closePanel: string
  expandPanel: string
  collapsePanel: string
  emailPlaceholder: string
  invitationRole: string
  editor: string
  viewer: string
  owner: string
  peopleTitle: string
  pending: string
  remove: string
  copyLink: string
  copied: string
  tryAgain: string
  sendInvite: string
  sending: string
  inviteSent: string
  close: string
  invalidEmail: string
  duplicateEmail: string
  copiedStatus: string
  failedStatus: string
  invitedStatus: string
}

const TRANSLATIONS: Record<ShareInviteLocale, Copy> = {
  en: {
    shareTitle: 'Share “{title}”',
    share: 'Share',
    closePanel: 'Close share panel',
    expandPanel: 'Expand share panel',
    collapsePanel: 'Collapse share panel',
    emailPlaceholder: 'Add people by email',
    invitationRole: 'Invitation role',
    editor: 'Editor',
    viewer: 'Viewer',
    owner: 'Owner',
    peopleTitle: 'People with access',
    pending: 'Pending invitations',
    remove: 'Remove',
    copyLink: 'Copy link',
    copied: 'Copied',
    tryAgain: 'Try again',
    sendInvite: 'Send invite',
    sending: 'Sending',
    inviteSent: 'Invite sent',
    close: 'close',
    invalidEmail: 'Enter a valid email address',
    duplicateEmail: 'This person already has access or is in your invite list',
    copiedStatus: 'Link copied to clipboard',
    failedStatus: 'Clipboard unavailable. Allow clipboard access and try again.',
    invitedStatus: 'Invitations added to this preview',
  },
  zh: {
    shareTitle: '分享“{title}”',
    share: '分享',
    closePanel: '关闭分享面板',
    expandPanel: '展开分享面板',
    collapsePanel: '收起分享面板',
    emailPlaceholder: '添加邮箱邀请',
    invitationRole: '邀请权限',
    editor: '可编辑',
    viewer: '仅查看',
    owner: '所有者',
    peopleTitle: '拥有访问权限的成员',
    pending: '待邀请成员',
    remove: '移除',
    copyLink: '复制链接',
    copied: '已复制',
    tryAgain: '重试',
    sendInvite: '发送邀请',
    sending: '发送中',
    inviteSent: '已发送',
    close: '收起',
    invalidEmail: '请输入有效的邮箱地址',
    duplicateEmail: '该成员已拥有权限或已在邀请列表中',
    copiedStatus: '链接已复制到剪贴板',
    failedStatus: '无法访问剪贴板，请允许访问后重试',
    invitedStatus: '成员已添加到本地演示',
  },
}

interface PendingInvite {
  email: string
  role: InviteRole
}

const stageRef = ref<HTMLElement | null>(null)
const shellRef = ref<HTMLElement | null>(null)
const panelRef = ref<HTMLElement | null>(null)
const morphRef = ref<HTMLButtonElement | null>(null)
const compactRef = ref<HTMLElement | null>(null)
const inputRef = ref<HTMLInputElement | null>(null)
const roleButtonRef = ref<HTMLButtonElement | null>(null)
const rolePositionerRef = ref<HTMLElement | null>(null)

const open = ref(true)
const people = ref<ShareInviteMember[]>([])
const recipients = ref<PendingInvite[]>([])
const role = ref<InviteRole>(props.defaultRole)
const inputValue = ref('')
const error = ref('')
const sending = ref(false)
const sent = ref(false)
const copyState = ref<CopyState>('idle')
const menuOpen = ref(false)
const menuHighlight = ref(0)
const announcement = ref('')

const systemReducedMotion = ref(false)
const reducedMotion = computed(() => props.reducedMotion ?? systemReducedMotion.value)

const t = computed(() => TRANSLATIONS[props.locale])
const titleLabel = computed(() => t.value.shareTitle.replace('{title}', props.title))
const copyLabel = computed(() =>
  copyState.value === 'copied'
    ? t.value.copied
    : copyState.value === 'failed'
      ? t.value.tryAgain
      : t.value.copyLink,
)
const sendLabel = computed(() =>
  sending.value
    ? t.value.sending
    : sent.value
      ? t.value.inviteSent
      : t.value.sendInvite,
)
const sendState = computed<SendState>(() =>
  sending.value ? 'sending' : sent.value ? 'sent' : 'idle',
)
const sendDisabled = computed(
  () => sending.value || sent.value || !(recipients.value.length > 0 || isValidEmail(inputValue.value.trim())),
)
const compactStack = computed(() => {
  const shown = people.value.slice(0, 3)
  const extra = people.value.length - shown.length
  return { shown, extra }
})

function roleLabel(value: ShareInviteRole): string {
  if (value === 'Owner') return t.value.owner
  if (value === 'Viewer') return t.value.viewer
  return t.value.editor
}

const panelWidth = ref(320)

const stageStyle = computed(() =>
  ({
    '--share-height': `${props.height}px`,
    '--share-width': `${panelWidth.value}px`,
  }) as CSSProperties,
)

const rootClass = computed(() =>
  bem(undefined, {
    'reduced-motion': reducedMotion.value,
    [props.locale]: true,
  }),
)

const roleMenuPos = reactive({ left: 0, top: 0 })
const roleMenuStyle = computed(
  () =>
    ({
      left: `${roleMenuPos.left}px`,
      top: `${roleMenuPos.top}px`,
    }) as CSSProperties,
)

const ROLE_OPTIONS: InviteRole[] = ['Editor', 'Viewer']

let cancelMotion: (() => void) | undefined
let cancelCompactVisibility: (() => void) | undefined
let cancelHeightMotion: (() => void) | undefined
let cancelTransfer: (() => void) | undefined
let cancelChipMotion: (() => void) | undefined
let cancelMemberMotion: (() => void) | undefined
let sendTimer: number | undefined
let restoreTimer: number | undefined
let copyTimer: number | undefined
let resizeObserver: ResizeObserver | undefined
let panelObserver: ResizeObserver | undefined
let mediaQuery: MediaQueryList | undefined
let lastStageWidth = 0
let lastPanelHeight = 0
let transferring = false

function clampPanelWidth(stageWidth: number): number {
  return Math.max(0, Math.min(320, stageWidth - 12))
}

function isValidEmail(value: string): boolean {
  return /^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(value)
}

function morphTarget(isOpen: boolean, width: number): MorphStyle {
  return isOpen
    ? {
        left: 8,
        top: 8,
        width: width - 74,
        height: 48,
        paddingLeft: 16,
        gap: 10,
        fontSize: 16,
        fontWeight: 600,
      }
    : {
        left: 96,
        top: 5,
        width: 99,
        height: 44,
        paddingLeft: 15,
        gap: 8,
        fontSize: 14,
        fontWeight: 500,
      }
}

function readNumber(style: CSSStyleDeclaration, name: string, fallback: number): number {
  const parsed = Number.parseFloat(style.getPropertyValue(name))
  return Number.isFinite(parsed) ? parsed : fallback
}

function snapshotMorph(): MorphStyle {
  const target = morphTarget(open.value, panelWidth.value)
  const el = morphRef.value
  if (!el) return target
  const style = getComputedStyle(el)
  return {
    left: readNumber(style, 'left', target.left),
    top: readNumber(style, 'top', target.top),
    width: readNumber(style, 'width', target.width),
    height: readNumber(style, 'height', target.height),
    paddingLeft: readNumber(style, 'padding-left', target.paddingLeft),
    gap: readNumber(style, 'gap', target.gap),
    fontSize: readNumber(style, 'font-size', target.fontSize),
    fontWeight: readNumber(style, 'font-weight', target.fontWeight),
  }
}

function applyMorph(value: MorphStyle) {
  const el = morphRef.value
  if (!el) return
  el.style.left = `${value.left}px`
  el.style.top = `${value.top}px`
  el.style.width = `${value.width}px`
  el.style.height = `${value.height}px`
  el.style.paddingLeft = `${value.paddingLeft}px`
  el.style.gap = `${value.gap}px`
  el.style.fontSize = `${value.fontSize}px`
  el.style.fontWeight = String(value.fontWeight)
}

function readOpacity(el: HTMLElement | null, fallback: number): number {
  if (!el) return fallback
  const parsed = Number.parseFloat(getComputedStyle(el).opacity)
  return Number.isFinite(parsed) ? parsed : fallback
}

function readBlur(el: HTMLElement | null): number {
  if (!el) return 0
  const match = /blur\(([\d.]+)px\)/.exec(getComputedStyle(el).filter)
  return match?.[1] ? Number.parseFloat(match[1]) : 0
}

function clearTimers() {
  if (sendTimer !== undefined) window.clearTimeout(sendTimer)
  if (restoreTimer !== undefined) window.clearTimeout(restoreTimer)
  if (copyTimer !== undefined) window.clearTimeout(copyTimer)
  sendTimer = undefined
  restoreTimer = undefined
  copyTimer = undefined
}

/** 终止所有正在进行的动画，并立即落到当前状态的最终值。 */
function snapToState() {
  cancelMotion?.()
  cancelMotion = undefined
  cancelCompactVisibility?.()
  cancelCompactVisibility = undefined
  cancelHeightMotion?.()
  cancelHeightMotion = undefined
  cancelChipMotion?.()
  cancelChipMotion = undefined
  cancelMemberMotion?.()
  cancelMemberMotion = undefined
  clearTransfer()

  const width = open.value ? panelWidth.value : 200
  const height = open.value ? Math.max(376, lastPanelHeight + 2) : 56
  const shell = shellRef.value
  if (shell) {
    shell.style.width = `${width}px`
    shell.style.height = `${height}px`
    shell.style.borderRadius = open.value ? '32px' : '30px'
  }
  applyMorph(morphTarget(open.value, panelWidth.value))

  const compact = compactRef.value
  if (compact) {
    compact.style.opacity = open.value ? '0' : '1'
    compact.style.visibility = open.value ? 'hidden' : 'visible'
  }
  const panel = panelRef.value
  if (panel) {
    panel.style.opacity = open.value ? '1' : '0'
    panel.style.filter = open.value ? 'blur(0px)' : 'blur(5px)'
    panel.style.visibility = open.value ? 'visible' : 'hidden'
  }
  setReveal(open.value ? 1 : 0, false)
}

function revealNodes(): HTMLElement[] {
  return panelRef.value
    ? Array.from(panelRef.value.querySelectorAll<HTMLElement>('[data-reveal]'))
    : []
}

/** progress=1 为完全可见；inline=false 时移除开始状态样式。 */
function setReveal(progress: number, inline = true) {
  for (const node of revealNodes()) {
    if (!inline && progress >= 1) {
      node.style.removeProperty('opacity')
      node.style.removeProperty('transform')
      node.style.removeProperty('filter')
      continue
    }
    node.style.opacity = String(progress)
    node.style.transform = `translateY(${lerp(10, 0, progress)}px)`
    node.style.filter = `blur(${lerp(3, 0, progress)}px)`
  }
}

function setCompactVisibility(visible: boolean) {
  const el = compactRef.value
  if (!el) return
  el.style.visibility = visible ? 'visible' : 'hidden'
}

function setPanelVisibility(visible: boolean) {
  const el = panelRef.value
  if (!el) return
  el.style.visibility = visible ? 'visible' : 'hidden'
}

function measurePanelHeight(): number {
  return panelRef.value?.offsetHeight ?? 376
}

/** 面板内容变化时只重定向高度，不重播展开动效。 */
function retargetHeight(immediate = false) {
  if (!open.value) return
  const nextHeight = measurePanelHeight() + 2
  lastPanelHeight = measurePanelHeight()
  const shell = shellRef.value
  if (!shell) return
  const from = readNumber(getComputedStyle(shell), 'height', nextHeight)
  cancelHeightMotion?.()
  cancelHeightMotion = undefined
  if (immediate || reducedMotion.value || Math.abs(from - nextHeight) < 0.5) {
    shell.style.height = `${nextHeight}px`
    return
  }
  const ease = spring(SHARE_MOTION.resize)
  cancelHeightMotion = runMotion([
    {
      duration: SHARE_MOTION.resize.duration,
      ease,
      apply: (p) => {
        shell.style.height = `${lerp(from, nextHeight, p)}px`
      },
    },
  ])
}

/** 展开 / 收起形变：取消旧动画后从当前实际值继续。 */
function animatePanel(isOpen: boolean) {
  cancelMotion?.()
  cancelMotion = undefined
  cancelCompactVisibility?.()
  cancelCompactVisibility = undefined
  cancelHeightMotion?.()
  cancelHeightMotion = undefined
  const width = isOpen ? panelWidth.value : 200
  const height = isOpen ? Math.max(376, measurePanelHeight() + 2) : 56
  const radius = isOpen ? 32 : 30
  const motion = isOpen ? SHARE_MOTION.open : SHARE_MOTION.close

  if (reducedMotion.value) {
    snapToState()
    return
  }

  const shell = shellRef.value
  const shellStyle = shell ? getComputedStyle(shell) : null
  const fromWidth = shellStyle ? readNumber(shellStyle, 'width', isOpen ? 200 : width) : width
  const fromHeight = shellStyle ? readNumber(shellStyle, 'height', isOpen ? 56 : height) : height
  const fromRadius = shellStyle ? readNumber(shellStyle, 'border-radius', isOpen ? 30 : 32) : radius
  const fromMorph = snapshotMorph()
  const toMorph = morphTarget(isOpen, panelWidth.value)
  const fromCompact = readOpacity(compactRef.value, isOpen ? 1 : 0)
  const fromPanel = readOpacity(panelRef.value, isOpen ? 0 : 1)
  const fromBlur = readBlur(panelRef.value)
  const widthEase = spring(motion.width)
  const heightEase = spring(motion.height)

  const tracks: MotionTrack[] = []
  if (shell) {
    tracks.push(
      {
        delay: motion.width.delay,
        duration: motion.width.duration,
        ease: widthEase,
        apply: (p) => {
          shell.style.width = `${lerp(fromWidth, width, p)}px`
        },
      },
      {
        delay: motion.height.delay,
        duration: motion.height.duration,
        ease: heightEase,
        apply: (p) => {
          shell.style.height = `${lerp(fromHeight, height, p)}px`
        },
      },
      {
        duration: 0.22,
        apply: (p) => {
          shell.style.borderRadius = `${lerp(fromRadius, radius, p)}px`
        },
      },
    )
  }

  tracks.push({
    delay: motion.width.delay,
    duration: motion.width.duration,
    ease: widthEase,
    apply: (p) => {
      applyMorph({
        left: lerp(fromMorph.left, toMorph.left, p),
        top: lerp(fromMorph.top, toMorph.top, p),
        width: lerp(fromMorph.width, toMorph.width, p),
        height: lerp(fromMorph.height, toMorph.height, p),
        paddingLeft: lerp(fromMorph.paddingLeft, toMorph.paddingLeft, p),
        gap: lerp(fromMorph.gap, toMorph.gap, p),
        fontSize: lerp(fromMorph.fontSize, toMorph.fontSize, p),
        fontWeight: lerp(fromMorph.fontWeight, toMorph.fontWeight, p),
      })
    },
  })

  const compact = compactRef.value
  if (compact) {
    const compactStart = isOpen ? 0 : 0.35
    const compactDuration = 0.14
    tracks.push({
      delay: compactStart,
      duration: compactDuration,
      apply: (p) => {
        compact.style.opacity = String(lerp(fromCompact, isOpen ? 0 : 1, p))
      },
    })
    // 收起时头像在淡入后才显示；展开时立即隐藏，避免形变过程中露出残影。
    if (isOpen) compact.style.visibility = 'hidden'
    else {
      const showTimer = window.setTimeout(() => {
        if (!open.value) compact.style.visibility = 'visible'
        cancelCompactVisibility = undefined
      }, compactStart * 1000)
      cancelCompactVisibility = () => window.clearTimeout(showTimer)
    }
  }

  const panel = panelRef.value
  if (panel) {
    tracks.push({
      delay: isOpen ? 0.12 : 0,
      duration: isOpen ? 0.24 : 0.18,
      onStart: () => setPanelVisibility(isOpen),
      apply: (p) => {
        panel.style.opacity = String(lerp(fromPanel, isOpen ? 1 : 0, p))
        panel.style.filter = `blur(${lerp(fromBlur, isOpen ? 0 : 5, p)}px)`
      },
      onComplete: () => setPanelVisibility(isOpen),
    })
  }

  if (isOpen) {
    const nodes = revealNodes()
    const revealEase = spring({
      stiffness: SHARE_MOTION.reveal.stiffness,
      damping: SHARE_MOTION.reveal.damping,
      duration: SHARE_MOTION.reveal.duration,
    })
    nodes.forEach((node, index) => {
      tracks.push({
        delay: SHARE_MOTION.reveal.delay + index * SHARE_MOTION.reveal.stagger,
        duration: SHARE_MOTION.reveal.duration,
        ease: revealEase,
        apply: (p) => {
          node.style.opacity = String(p)
          node.style.transform = `translateY(${lerp(10, 0, p)}px)`
          node.style.filter = `blur(${lerp(3, 0, p)}px)`
        },
        onComplete: () => {
          node.style.removeProperty('opacity')
          node.style.removeProperty('transform')
          node.style.removeProperty('filter')
        },
      })
    })
  } else {
    setReveal(0, false)
  }

  cancelMotion = runMotion(tracks, () => {
    cancelMotion = undefined
    cancelCompactVisibility?.()
    cancelCompactVisibility = undefined
    if (isOpen) retargetHeight()
  })
}

function syncRoleMenuWidth() {
  const menu = rolePositionerRef.value?.firstElementChild as HTMLElement | null
  if (menu) menu.style.minWidth = `${Math.max(116, panelWidth.value - 16)}px`
}

function setOpen(value: boolean) {
  if (open.value === value) return
  const hadFocus =
    typeof document !== 'undefined' &&
    shellRef.value?.contains(document.activeElement) === true
  open.value = value
  closeMenu(false)
  if (hadFocus) {
    void nextTick(() => {
      if (open.value) closeButtonRef.value?.focus({ preventScroll: true })
      else morphRef.value?.focus({ preventScroll: true })
    })
  }
  if (value) emit('open')
  else emit('close')
  animatePanel(value)
}

const closeButtonRef = ref<HTMLButtonElement | null>(null)

function toggle() {
  setOpen(!open.value)
}

function onStageKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape') return
  if (menuOpen.value) {
    event.preventDefault()
    closeMenu(true)
    return
  }
  if (open.value) {
    event.preventDefault()
    setOpen(false)
  }
}

function onStagePointerDown(event: PointerEvent) {
  if (!menuOpen.value) return
  const path = event.composedPath()
  const menu = rolePositionerRef.value
  const trigger = roleButtonRef.value
  if (
    (menu && path.includes(menu)) ||
    (trigger && path.includes(trigger))
  ) {
    return
  }
  closeMenu()
}

/* ------------------------------ 邮箱标签 ------------------------------ */

function stageEmails(values: string[]): boolean {
  const list = values.map((value) => value.trim().toLowerCase()).filter(Boolean)
  if (!list.length) {
    error.value = ''
    return true
  }
  if (!list.every(isValidEmail)) {
    setError(t.value.invalidEmail)
    return false
  }
  const unique = [...new Set(list)].filter(
    (email) =>
      !people.value.some((person) => person.email?.toLowerCase() === email) &&
      !recipients.value.some((item) => item.email === email),
  )
  if (!unique.length) {
    setError(t.value.duplicateEmail)
    return false
  }
  recipients.value.push(...unique.map((email) => ({ email, role: role.value })))
  inputValue.value = ''
  setError('')
  void nextTick(() => {
    retargetHeight()
    animateChips()
  })
  return true
}

function setError(message: string) {
  error.value = message
  void nextTick(() => retargetHeight())
}

function removeRecipient(email: string) {
  if (sending.value) return
  recipients.value = recipients.value.filter((item) => item.email !== email)
  void nextTick(() => retargetHeight())
}

function onInputKeydown(event: KeyboardEvent) {
  if (event.key === 'Enter' || event.key === ',' || event.key === ';') {
    event.preventDefault()
    stageEmails([inputValue.value])
  }
}

function onInputPaste(event: ClipboardEvent) {
  const values = (event.clipboardData?.getData('text') ?? '')
    .split(/[\s,;]+/)
    .filter(Boolean)
  if (values.length > 1) {
    event.preventDefault()
    stageEmails(values)
  }
}

function onInput() {
  if (sent.value) sent.value = false
  if (error.value) error.value = ''
}

function animateChips() {
  if (reducedMotion.value) return
  cancelChipMotion?.()
  const chips = Array.from(
    panelRef.value?.querySelectorAll<HTMLElement>('[data-chip]') ?? [],
  ).slice(-Math.min(recipients.value.length, 4))
  if (!chips.length) return
  const ease = spring(SHARE_MOTION.chip)
  cancelChipMotion = runMotion(
    chips.map((chip) => ({
      duration: SHARE_MOTION.chip.duration,
      ease,
      apply: (p) => {
        chip.style.opacity = String(p)
        chip.style.transform = `translateY(${lerp(-5, 0, p)}px) scale(${lerp(0.96, 1, p)})`
      },
      onComplete: () => {
        chip.style.removeProperty('opacity')
        chip.style.removeProperty('transform')
      },
    })),
    () => {
      cancelChipMotion = undefined
    },
  )
}

/* ------------------------------ 角色弹层 ------------------------------ */

function currentRoleIndex(): number {
  return Math.max(0, ROLE_OPTIONS.indexOf(role.value))
}

function openMenu() {
  if (sending.value) return
  menuOpen.value = true
  menuHighlight.value = currentRoleIndex()
  void nextTick(() => {
    const button = roleButtonRef.value
    const positioner = rolePositionerRef.value
    const stage = stageRef.value
    if (!button || !positioner || !stage) return
    const buttonRect = button.getBoundingClientRect()
    const stageRect = stage.getBoundingClientRect()
    const menuWidth = Math.max(116, panelWidth.value - 16)
    roleMenuPos.left = buttonRect.right - stageRect.left - menuWidth
    roleMenuPos.top = buttonRect.bottom - stageRect.top + 6
    focusHighlightedOption()
  })
}

function closeMenu(restoreFocus = false) {
  if (!menuOpen.value) return
  menuOpen.value = false
  if (restoreFocus) roleButtonRef.value?.focus({ preventScroll: true })
}

function focusHighlightedOption() {
  const options = rolePositionerRef.value?.querySelectorAll<HTMLButtonElement>('[data-role-option]')
  options?.[menuHighlight.value]?.focus({ preventScroll: true })
}

function onRoleButtonKeydown(event: KeyboardEvent) {
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault()
    if (!menuOpen.value) {
      openMenu()
      return
    }
    }
  if (event.key === 'Enter' || event.key === ' ') {
    event.preventDefault()
    if (!menuOpen.value) openMenu()
  }
}

function onMenuKeydown(event: KeyboardEvent) {
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault()
    const delta = event.key === 'ArrowDown' ? 1 : -1
    menuHighlight.value = (menuHighlight.value + delta + ROLE_OPTIONS.length) % ROLE_OPTIONS.length
    focusHighlightedOption()
    return
  }
  if (event.key === 'Enter' || event.key === ' ') {
    event.preventDefault()
    selectRole(ROLE_OPTIONS[menuHighlight.value] ?? 'Editor')
    return
  }
  if (event.key === 'Escape' || event.key === 'Tab') {
    event.preventDefault()
    event.stopPropagation()
    closeMenu(true)
  }
}

function selectRole(nextRole: InviteRole) {
  role.value = nextRole
  // 标签创建时已记录所选权限；此处仅更新后续邀请的默认权限。
  closeMenu(true)
}

function onRoleButtonPointerDown() {
  if (reducedMotion.value) return
  const button = roleButtonRef.value
  if (!button) return
  button.style.transform = 'scale(0.97)'
  button.style.transition = 'transform 0.12s ease-out'
}

function onWindowPointerUp() {
  const button = roleButtonRef.value
  if (!button) return
  button.style.transition = 'transform 0.42s cubic-bezier(0.2, 0.8, 0.2, 1)'
  button.style.transform = 'scale(1)'
}

/* ------------------------------ 模拟邀请 ------------------------------ */

function nameFromEmail(email: string): { name: string; initials: string } {
  const words = (email.split('@')[0] ?? '')
    .split(/[._+-]+/)
    .filter(Boolean)
  const name = words.map((word) => (word[0] ?? '').toUpperCase() + word.slice(1)).join(' ')
  const initials = (
    words.length > 1
      ? words.slice(0, 2).map((word) => word[0] ?? '').join('')
      : email.slice(0, 2)
  ).toUpperCase()
  return { name, initials }
}

function clearTransfer() {
  cancelTransfer?.()
  cancelTransfer = undefined
  stageRef.value
    ?.querySelectorAll('.u-share-invite__transfer')
    .forEach((node) => node.remove())
  transferring = false
}

function animateTransfer(email: string, clone: HTMLElement, row: HTMLElement, origin: DOMRect) {
  const avatar = row.querySelector<HTMLElement>('[data-avatar]')
  const label = clone.querySelector<HTMLElement>('[data-chip-email]')
  const remove = clone.querySelector<HTMLElement>('[data-chip-remove]')
  const chipAvatar = clone.querySelector<HTMLElement>('[data-chip-avatar]')
  if (!avatar || transferring) {
    clone.remove()
    return
  }
  const target = avatar.getBoundingClientRect()
  const from = {
    left: Number.parseFloat(clone.style.left),
    top: Number.parseFloat(clone.style.top),
    width: Number.parseFloat(clone.style.width),
    height: Number.parseFloat(clone.style.height),
  }
  const to = {
    left: target.left - origin.left,
    top: target.top - origin.top,
    width: 32,
    height: 32,
  }
  transferring = true
  const ease = spring(SHARE_MOTION.transfer)
  const tracks: MotionTrack[] = [
    {
      duration: SHARE_MOTION.transfer.duration,
      ease,
      apply: (p) => {
        clone.style.left = `${lerp(from.left, to.left, p)}px`
        clone.style.top = `${lerp(from.top, to.top, p)}px`
        clone.style.width = `${lerp(from.width, to.width, p)}px`
        clone.style.height = `${lerp(from.height, to.height, p)}px`
      },
    },
  ]
  if (label && remove) {
    tracks.push({
      duration: 0.15,
      apply: (p) => {
        label.style.opacity = String(1 - p)
        remove.style.opacity = String(1 - p)
      },
    })
  }
  if (chipAvatar) {
    tracks.push({
      duration: 0.4,
      apply: (p) => {
        chipAvatar.style.width = `${lerp(24, 32, p)}px`
        chipAvatar.style.height = `${lerp(24, 32, p)}px`
        chipAvatar.style.fontSize = `${lerp(9, 11, p)}px`
      },
    })
  }
  cancelTransfer = runMotion(tracks, () => {
    clone.remove()
    cancelTransfer = undefined
    transferring = false
    void email
  })
}

function animateNewMembers(start: number) {
  if (reducedMotion.value) return
  cancelMemberMotion?.()
  const rows = Array.from(
    panelRef.value?.querySelectorAll<HTMLElement>('[data-person-row]') ?? [],
  ).slice(start)
  if (!rows.length) return
  const ease = spring({
    stiffness: SHARE_MOTION.member.stiffness,
    damping: SHARE_MOTION.member.damping,
    duration: SHARE_MOTION.member.duration,
  })
  cancelMemberMotion = runMotion(
    rows.map((row, index) => ({
      delay: SHARE_MOTION.member.delay + index * 0.05,
      duration: SHARE_MOTION.member.duration,
      ease,
      apply: (p) => {
        row.style.opacity = String(p)
        row.style.transform = `translateY(${lerp(-10, 0, p)}px)`
        row.style.filter = `blur(${lerp(4, 0, p)}px)`
      },
      onComplete: () => {
        row.style.removeProperty('opacity')
        row.style.removeProperty('transform')
        row.style.removeProperty('filter')
      },
    })),
    () => {
      cancelMemberMotion = undefined
    },
  )
}

function invite() {
  if (sending.value || sent.value) return
  if (!stageEmails([inputValue.value]) || !recipients.value.length) return

  sending.value = true
  clearTransfer()
  void nextTick(() => {
    retargetHeight()
    const icon = sendButtonRef.value?.querySelector<SVGElement>('svg')
    if (icon && !reducedMotion.value) {
      icon.style.animation = 'u-share-invite-spin 0.8s linear infinite'
    }
  })

  sendTimer = window.setTimeout(() => {
    const stage = stageRef.value
    const origin = stage?.getBoundingClientRect()
    const clones: Array<{ email: string; clone: HTMLElement }> = []
    if (origin && !reducedMotion.value) {
      clones.push(
        ...Array.from(panelRef.value?.querySelectorAll<HTMLElement>('[data-chip]') ?? []).map(
          (chip) => {
            const rect = chip.getBoundingClientRect()
            const clone = chip.cloneNode(true) as HTMLElement
            clone.classList.add('u-share-invite__transfer')
            clone.setAttribute('aria-hidden', 'true')
            clone.inert = true
            Object.assign(clone.style, {
              left: `${rect.left - origin.left}px`,
              top: `${rect.top - origin.top}px`,
              width: `${rect.width}px`,
              height: `${rect.height}px`,
            })
            stage?.appendChild(clone)
            return {
              email: chip.dataset.email ?? '',
              clone,
            }
          },
        ),
      )
    }

    const start = people.value.length
    const added: ShareInviteMember[] = recipients.value.map((item) => {
      const { name, initials } = nameFromEmail(item.email)
      return {
        email: item.email,
        role: item.role,
        tone: 'wheat',
        name,
        initials,
      }
    })
    people.value.push(...added)
    recipients.value = []
    sending.value = false
    sent.value = true
    announcement.value = t.value.invitedStatus
    emit('invite', added)

    void nextTick(() => {
      retargetHeight()
      for (const { email, clone } of clones) {
        const row = Array.from(
          panelRef.value?.querySelectorAll<HTMLElement>('[data-person-row]') ?? [],
        ).find((node) => node.dataset.email === email)
        if (row && origin) animateTransfer(email, clone, row, origin)
        else clone.remove()
      }
      animateNewMembers(start)
    })

    restoreTimer = window.setTimeout(() => {
      sent.value = false
      const icon = sendButtonRef.value?.querySelector<SVGElement>('svg')
      if (icon) icon.style.animation = ''
      void nextTick(() => retargetHeight())
    }, 1500)
  }, 1050)
}

const sendButtonRef = ref<HTMLButtonElement | null>(null)

/* ------------------------------ 复制链接 ------------------------------ */

async function copyLink() {
  if (copyTimer !== undefined) window.clearTimeout(copyTimer)
  copyState.value = 'idle'
  let url: string
  try {
    const parsed = new URL(window.location.href)
    parsed.search = ''
    parsed.hash = props.shareHash
    url = parsed.href
    await navigator.clipboard.writeText(url)
    copyState.value = 'copied'
    announcement.value = t.value.copiedStatus
    emit('copied', url)
  } catch {
    copyState.value = 'failed'
    announcement.value = t.value.failedStatus
  }
  copyTimer = window.setTimeout(() => {
    copyState.value = 'idle'
    copyTimer = undefined
  }, 1800)
}

/* ------------------------------ 尺寸与生命周期 ------------------------------ */

function syncWidth(immediate = false) {
  const stage = stageRef.value
  if (!stage) return
  const width = clampPanelWidth(stage.clientWidth)
  if (width === panelWidth.value && lastStageWidth === stage.clientWidth) return
  lastStageWidth = stage.clientWidth
  panelWidth.value = width
  syncRoleMenuWidth()
  if (immediate) snapToState()
  else retargetHeight()
}

function onMediaChange(event: MediaQueryListEvent) {
  systemReducedMotion.value = event.matches
}

watch(reducedMotion, (value) => {
  if (value) snapToState()
})

watch(
  () => [props.locale, props.height, props.title, props.shareHash, props.defaultRole],
  () => {
    if (menuOpen.value) closeMenu()
  },
)

onMounted(() => {
  people.value =
    props.members?.map((member) => ({ ...member })) ??
    DEFAULT_MEMBERS.map((member) => ({ ...member }))
  if (typeof window !== 'undefined') {
    mediaQuery = window.matchMedia('(prefers-reduced-motion: reduce)')
    systemReducedMotion.value = mediaQuery.matches
    mediaQuery.addEventListener('change', onMediaChange)
  }
  const stage = stageRef.value
  if (stage) {
    lastStageWidth = stage.clientWidth
    panelWidth.value = clampPanelWidth(stage.clientWidth)
    void nextTick(syncRoleMenuWidth)
    resizeObserver = new ResizeObserver(() => syncWidth(true))
    resizeObserver.observe(stage)
  }
  void nextTick(() => {
    lastPanelHeight = measurePanelHeight()
    snapToState()
    panelObserver = new ResizeObserver(() => {
      const next = measurePanelHeight()
      if (open.value && Math.abs(next - lastPanelHeight) >= 1) {
        lastPanelHeight = next
        retargetHeight()
      } else {
        lastPanelHeight = next
      }
    })
    if (panelRef.value) panelObserver.observe(panelRef.value)
  })
})

onBeforeUnmount(() => {
  clearTimers()
  cancelMotion?.()
  cancelCompactVisibility?.()
  cancelHeightMotion?.()
  cancelChipMotion?.()
  cancelMemberMotion?.()
  clearTransfer()
  resizeObserver?.disconnect()
  panelObserver?.disconnect()
  mediaQuery?.removeEventListener('change', onMediaChange)
})
</script>

<template>
  <div
    ref="stageRef"
    :class="rootClass"
    :style="stageStyle"
    @keydown="onStageKeydown"
    @pointerdown="onStagePointerDown"
  >
    <div ref="shellRef" :class="bem('shell')" :data-open="open">
      <div
        ref="compactRef"
        :class="bem('compact')"
        :inert="open"
        :aria-hidden="open"
      >
        <div :class="bem('stack')">
          <span
            v-for="person in compactStack.shown"
            :key="`compact-${person.name}-${person.initials}`"
            :class="[
              bem('avatar'),
              bem('avatar', { [person.tone ?? 'extra']: true }),
              bem('stack-avatar'),
            ]"
            aria-hidden="true"
          >
            {{ person.initials }}
          </span>
          <span
            v-if="compactStack.extra > 0"
            :class="[bem('avatar'), bem('avatar', { extra: true }), bem('stack-avatar')]"
            aria-hidden="true"
          >
            +{{ compactStack.extra }}
          </span>
        </div>
      </div>

      <button
        ref="morphRef"
        type="button"
        :class="bem('morph')"
        :aria-expanded="open"
        :aria-controls="panelId"
        @click="toggle"
      >
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M12 2v13" />
          <path d="m16 6-4-4-4 4" />
          <path d="M4 12v8a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8" />
        </svg>
        <span :class="bem('title')">{{ open ? titleLabel : t.share }}</span>
      </button>

      <div
        :id="panelId"
        ref="panelRef"
        :class="bem('panel')"
        :inert="!open"
        :aria-hidden="!open"
      >
        <header :class="bem('header')" data-reveal>
          <div :class="bem('title-slot')" />
          <button
            ref="closeButtonRef"
            type="button"
            :class="[bem('button'), bem('close')]"
            :aria-label="t.closePanel"
            @click="setOpen(false)"
          >
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M18 6 6 18" />
              <path d="m6 6 12 12" />
            </svg>
          </button>
        </header>

        <form :class="bem('form')" novalidate @submit.prevent="stageEmails([inputValue])">
          <div :class="bem('field')" data-reveal>
            <svg :class="bem('mail-icon')" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="m22 7-8.991 5.727a2 2 0 0 1-2.009 0L2 7" />
              <rect x="2" y="4" width="20" height="16" rx="2" />
            </svg>
            <input
              ref="inputRef"
              v-model="inputValue"
              :class="bem('input')"
              type="email"
              :placeholder="t.emailPlaceholder"
              :aria-label="t.emailPlaceholder"
              :aria-invalid="Boolean(error)"
              autocomplete="off"
              spellcheck="false"
              :disabled="sending"
              @input="onInput"
              @keydown="onInputKeydown"
              @paste="onInputPaste"
            >
            <button
              ref="roleButtonRef"
              type="button"
              :class="bem('role-trigger')"
              :aria-label="t.invitationRole"
              :aria-haspopup="'listbox'"
              :aria-expanded="menuOpen"
              :disabled="sending"
              @click="menuOpen ? closeMenu() : openMenu()"
              @keydown="onRoleButtonKeydown"
              @pointerdown="onRoleButtonPointerDown"
            >
              <span>{{ roleLabel(role) }}</span>
              <svg :class="bem('chevrons')" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                <path d="m7 15 5 5 5-5" />
                <path d="m7 9 5-5 5 5" />
              </svg>
            </button>
          </div>
          <div
            v-if="recipients.length"
            :class="bem('chips')"
            :aria-label="t.pending"
          >
            <div
              v-for="item in recipients"
              :key="item.email"
              :class="bem('chip')"
              :data-email="item.email"
              :data-chip="item.email"
            >
              <span
                :class="[bem('avatar'), bem('avatar', { wheat: true }), bem('chip-avatar')]"
                :data-chip-avatar="item.email"
                aria-hidden="true"
              >
                {{ (item.email[0] ?? '').toUpperCase() }}{{ (item.email.split('@')[1]?.[0] ?? '').toUpperCase() }}
              </span>
              <span :class="bem('chip-email')" data-chip-email>{{ item.email }}</span>
              <button
                type="button"
                :class="[bem('button'), bem('chip-remove')]"
                :aria-label="`${t.remove} ${item.email}`"
                data-chip-remove
                :disabled="sending"
                @click="removeRecipient(item.email)"
              >
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                  <path d="M18 6 6 18" />
                  <path d="m6 6 12 12" />
                </svg>
              </button>
            </div>
          </div>
          <p v-if="error" :class="bem('error')" role="alert">{{ error }}</p>
        </form>

        <section :class="bem('people')" data-reveal>
          <h2>{{ t.peopleTitle }}</h2>
          <ul :class="bem('list')">
            <li
              v-for="person in people"
              :key="person.email ?? `${person.name}-${person.initials}`"
              :class="bem('person')"
              :data-email="person.email ?? ''"
              data-person-row
            >
              <span
                :class="[bem('avatar'), bem('avatar', { [person.tone ?? 'extra']: true })]"
                data-avatar
                aria-hidden="true"
              >
                {{ person.initials }}
              </span>
              <span :class="bem('person-name')">{{ person.name }}</span>
              <span :class="bem('person-role')">{{ roleLabel(person.role) }}</span>
            </li>
          </ul>
        </section>

        <footer :class="bem('actions')" data-reveal>
          <button
            type="button"
            :class="[bem('button'), bem('copy'), { 'is-copied': copyState === 'copied' }]"
            @click="copyLink"
          >
            <svg v-if="copyState !== 'copied'" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
              <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
            </svg>
            <svg v-else viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M20 6 9 17l-5-5" />
            </svg>
            <span>{{ copyLabel }}</span>
          </button>
          <button
            ref="sendButtonRef"
            type="button"
            :class="[bem('button'), bem('send')]"
            :data-state="sendState"
            :disabled="sendDisabled"
            @click="invite"
          >
            <svg v-if="sendState === 'sending'" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M21 12a9 9 0 1 1-6.219-8.56" />
            </svg>
            <svg v-else-if="sendState === 'sent'" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M20 6 9 17l-5-5" />
            </svg>
            <svg v-else viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="M14.536 21.686a.5.5 0 0 0 .937-.024l6.5-19a.496.496 0 0 0-.635-.635l-19 6.5a.5.5 0 0 0-.024.937l7.93 3.18a2 2 0 0 1 1.112 1.11z" />
              <path d="m21.854 2.147-10.94 10.939" />
            </svg>
            <span>{{ sendLabel }}</span>
          </button>
        </footer>
      </div>
    </div>

    <button
      type="button"
      :class="bem('signature')"
      :aria-label="open ? t.collapsePanel : t.expandPanel"
      @click="toggle"
    >
      <span>{{ open ? t.close : t.share }}</span>
      <span aria-hidden="true">⟶</span>
      <span aria-hidden="true">{}</span>
    </button>

    <div
      ref="rolePositionerRef"
      :class="bem('role-positioner')"
      :hidden="!menuOpen"
      :style="roleMenuStyle"
    >
      <div :class="bem('role-menu')" role="listbox" :aria-label="t.invitationRole" @keydown="onMenuKeydown">
        <button
          v-for="(option, index) in ROLE_OPTIONS"
          :key="option"
          type="button"
          role="option"
          :class="bem('role-option')"
          :data-role-option="option"
          :aria-selected="role === option"
          :tabindex="menuHighlight === index ? 0 : -1"
          @click="selectRole(option)"
          @mouseenter="menuHighlight = index"
        >
          <svg v-if="role === option" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M20 6 9 17l-5-5" />
          </svg>
          <span>{{ roleLabel(option) }}</span>
        </button>
      </div>
    </div>

    <p :class="bem('sr-only')" role="status" aria-live="polite">{{ announcement }}</p>
  </div>
</template>

<style scoped>
.u-share-invite {
  color-scheme: light;
  position: relative;
  display: grid;
  width: 100%;
  min-width: 0;
  min-height: var(--share-height, 500px);
  grid-template-columns: minmax(0, 1fr);
  place-items: center;
  padding: 40px 6px 58px;
  background: #f6f4f0;
  color: #23231f;
  font-family: Inter, system-ui, -apple-system, 'Segoe UI', sans-serif;
  font-synthesis: none;
  text-rendering: optimizeLegibility;
  -webkit-font-smoothing: antialiased;
  --share-fill: #ecebe4;
  --share-muted: #898982;
  --share-border: #e5e3df;
  --share-focus: #6c6a5f;
}

.u-share-invite *,
.u-share-invite *::before,
.u-share-invite *::after {
  box-sizing: border-box;
}

.u-share-invite button,
.u-share-invite input {
  font: inherit;
}

.u-share-invite button {
  -webkit-tap-highlight-color: transparent;
}

.u-share-invite__shell {
  position: relative;
  width: var(--share-width, 320px);
  height: 376px;
  overflow: hidden;
  border: 1px solid var(--share-border);
  border-radius: 32px;
  background: #ffffff;
  box-shadow:
    0 16px 26px -14px #29272026,
    0 3px 6px -4px #29272026;
}

.u-share-invite__panel {
  position: absolute;
  inset: 0 auto auto 0;
  width: calc(var(--share-width, 320px) - 2px);
  padding: 8px;
}

.u-share-invite__button {
  display: inline-flex;
  flex: none;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 0;
  border: 0;
  border-radius: 999px;
  background: var(--share-fill);
  color: #23231f;
  font-size: 16px;
  font-weight: 600;
  line-height: 1;
  white-space: nowrap;
  cursor: pointer;
  transition: background-color 150ms, color 150ms;
}

.u-share-invite__button svg {
  width: 17px;
  height: 17px;
  stroke-width: 2;
  flex: none;
}

.u-share-invite__button:focus-visible,
.u-share-invite__role-trigger:focus-visible,
.u-share-invite__morph:focus-visible,
.u-share-invite__signature:focus-visible,
.u-share-invite__role-option:focus-visible {
  outline: 2px solid var(--share-focus);
  outline-offset: 3px;
}

.u-share-invite__button:hover:not(:disabled) {
  background: #e5e4dd;
}

.u-share-invite__button:active:not(:disabled) {
  background: #deddd5;
}

.u-share-invite__button:disabled {
  cursor: default;
}

.u-share-invite__header {
  display: flex;
  gap: 8px;
  height: 48px;
}

.u-share-invite__title-slot {
  flex: 1;
  min-width: 0;
}

.u-share-invite__close {
  width: 48px;
  height: 48px;
}

.u-share-invite__close svg {
  width: 19px;
  height: 19px;
}

.u-share-invite__morph {
  position: absolute;
  z-index: 3;
  left: 8px;
  top: 8px;
  display: inline-flex;
  align-items: center;
  justify-content: flex-start;
  gap: 10px;
  width: calc(var(--share-width, 320px) - 74px);
  height: 48px;
  padding: 0 0 0 16px;
  overflow: hidden;
  border: 0;
  border-radius: 999px;
  background: var(--share-fill);
  color: #23231f;
  font-size: 16px;
  font-weight: 600;
  line-height: 1;
  white-space: nowrap;
  cursor: pointer;
  transition: background-color 180ms, color 180ms;
}

.u-share-invite__morph svg {
  width: 16px;
  height: 16px;
  flex: none;
}

.u-share-invite__shell[data-open='false'] .u-share-invite__morph {
  background: #20211d;
  color: #ffffff;
}

.u-share-invite__shell[data-open='false'] .u-share-invite__morph:hover {
  background: #36372f;
}

.u-share-invite__title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.u-share-invite__compact {
  position: absolute;
  inset: 0;
  display: flex;
  align-items: center;
  padding: 5px 5px 5px 8px;
  gap: 8px;
  opacity: 0;
  visibility: hidden;
}

.u-share-invite__stack {
  display: flex;
  flex: 1;
  align-items: center;
  padding-left: 0;
}

.u-share-invite__stack-avatar {
  position: relative;
  width: 34px;
  height: 34px;
  border: 2px solid #ffffff;
  font-size: 10px;
}

.u-share-invite__stack-avatar + .u-share-invite__stack-avatar {
  margin-left: -15px;
}

.u-share-invite__stack-avatar:nth-child(1) { z-index: 4; }
.u-share-invite__stack-avatar:nth-child(2) { z-index: 3; }
.u-share-invite__stack-avatar:nth-child(3) { z-index: 2; }
.u-share-invite__stack-avatar:nth-child(4) { z-index: 1; }

.u-share-invite__form {
  margin-top: 16px;
}

.u-share-invite__field {
  display: flex;
  align-items: center;
  gap: 10px;
  height: 48px;
  padding: 5px 5px 5px 16px;
  border-radius: 999px;
  background: var(--share-fill);
}

.u-share-invite__field:focus-within {
  box-shadow: 0 0 0 1px #d6d4cb;
}

.u-share-invite__mail-icon {
  width: 17px;
  height: 17px;
  flex: none;
  color: var(--share-muted);
  stroke-width: 2;
}

.u-share-invite__input {
  flex: 1;
  width: 0;
  min-width: 0;
  height: 36px;
  padding: 0;
  border: 0;
  outline: none;
  border-radius: 0;
  background: transparent;
  color: #23231f;
  font-size: 16px;
  line-height: 24px;
  letter-spacing: -0.2px;
}

.u-share-invite__input::placeholder {
  color: #aaa9a2;
  opacity: 1;
}

.u-share-invite__input:disabled {
  cursor: not-allowed;
}

.u-share-invite__role-trigger {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: center;
  gap: 6px;
  height: 36px;
  padding: 0 12px;
  border: 0;
  border-radius: 999px;
  background: #ffffff;
  color: #23231f;
  font-size: 14px;
  font-weight: 600;
  box-shadow: 0 2px 3px #27251a08;
  cursor: pointer;
}

.u-share-invite__role-trigger:hover:not(:disabled) {
  background: #f8f7f3;
}

.u-share-invite__role-trigger:disabled {
  cursor: default;
}

.u-share-invite__chevrons {
  width: 13px;
  height: 13px;
  color: var(--share-muted);
  stroke-width: 2;
}

.u-share-invite__chips {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 8px;
}

.u-share-invite__chip {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 100%;
  height: 34px;
  padding: 4px 8px 4px 5px;
  border-radius: 999px;
  background: var(--share-fill);
}

.u-share-invite__chip-email {
  max-width: 128px;
  overflow: hidden;
  color: #23231f;
  font-size: 14px;
  letter-spacing: -0.15px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.u-share-invite__chip-remove {
  width: 20px;
  height: 24px;
  color: var(--share-muted);
}

.u-share-invite__chip-remove svg {
  width: 13px;
  height: 13px;
}

.u-share-invite__error {
  margin: 8px 8px 0;
  color: #a13f32;
  font-size: 12px;
  line-height: 17px;
}

.u-share-invite__people {
  margin: 24px 8px 0;
}

.u-share-invite__people h2 {
  margin: 0 0 4px;
  color: var(--share-muted);
  font-size: 13px;
  font-weight: 600;
  line-height: 18px;
}

.u-share-invite__list {
  max-height: min(276px, 44svh);
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
  scrollbar-width: thin;
}

.u-share-invite__person {
  display: flex;
  align-items: center;
  gap: 12px;
  height: 46px;
}

.u-share-invite__avatar {
  display: inline-flex;
  flex: none;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  border-radius: 50%;
  color: #5e5a50;
  font-size: 11px;
  font-weight: 600;
  line-height: 1;
  letter-spacing: -0.3px;
}

.u-share-invite__avatar--sand { background: #e6dcd0; }
.u-share-invite__avatar--sage { background: #d8e3d8; }
.u-share-invite__avatar--lilac { background: #e0d8e9; }
.u-share-invite__avatar--wheat { background: #ece2c7; }
.u-share-invite__avatar--extra { background: #eeede8; }

.u-share-invite__chip-avatar {
  width: 24px;
  height: 24px;
  font-size: 9px;
}

.u-share-invite__person-name {
  overflow: hidden;
  font-size: 16px;
  font-weight: 500;
  line-height: 20px;
  letter-spacing: -0.5px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.u-share-invite__person-role {
  margin-left: auto;
  padding-right: 8px;
  color: var(--share-muted);
  font-size: 14px;
  white-space: nowrap;
}

.u-share-invite__actions {
  display: flex;
  gap: 8px;
  height: 48px;
  margin-top: 16px;
}

.u-share-invite__copy {
  flex: 0 0 44%;
}

.u-share-invite__copy.is-copied {
  background: #e8eddf;
  color: #4c6c49;
}

.u-share-invite__send {
  flex: 1;
  background: #22231f;
  color: #ffffff;
}

.u-share-invite__send:hover:not(:disabled) {
  background: #36372f;
}

.u-share-invite__send:disabled {
  background: #c7c3b9;
  color: #ffffff;
}

.u-share-invite__send[data-state='sending'] {
  background: #2c2d27;
  color: #ffffff;
}

.u-share-invite__send[data-state='sent'] {
  background: #e4ebde;
  color: #49653e;
}

.u-share-invite__signature {
  position: absolute;
  bottom: 24px;
  left: 50%;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 5px;
  border: 0;
  border-radius: 4px;
  background: transparent;
  color: #aaa79e;
  font: 9px/1.3 ui-monospace, SFMono-Regular, Consolas, monospace;
  letter-spacing: 0.4px;
  transform: translateX(-50%);
  cursor: pointer;
}

.u-share-invite__signature:hover {
  color: #6c6a5f;
}

.u-share-invite__role-positioner {
  position: absolute;
  z-index: 10;
}

.u-share-invite__role-positioner[hidden] {
  display: none;
}

.u-share-invite__role-menu {
  display: flex;
  flex-direction: column;
  min-width: 116px;
  padding: 5px;
  border: 1px solid var(--share-border);
  border-radius: 16px;
  background: #ffffff;
  box-shadow: 0 6px 20px #22221612;
  color: #23231f;
  font-size: 14px;
}

.u-share-invite__role-option {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 38px;
  padding: 10px 12px 10px 30px;
  border: 0;
  border-radius: 10px;
  background: transparent;
  color: inherit;
  font: inherit;
  text-align: left;
  cursor: pointer;
  position: relative;
}

.u-share-invite__role-option svg {
  position: absolute;
  left: 10px;
  width: 11px;
  height: 11px;
  stroke-width: 2.4;
}

.u-share-invite__role-option:hover,
.u-share-invite__role-option:focus-visible,
.u-share-invite__role-option[aria-selected='true'] {
  background: var(--share-fill);
}

.u-share-invite__transfer {
  position: absolute;
  z-index: 4;
  margin: 0;
  overflow: hidden;
  pointer-events: none;
}

.u-share-invite__sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: -1px;
  padding: 0;
  overflow: hidden;
  border: 0;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
}

@keyframes u-share-invite-spin {
  to {
    transform: rotate(360deg);
  }
}

.u-share-invite--reduced-motion *,
.u-share-invite--reduced-motion *::before,
.u-share-invite--reduced-motion *::after {
  animation-duration: 0.01ms !important;
  transition-duration: 0.01ms !important;
}

@media (prefers-reduced-motion: reduce) {
  .u-share-invite *,
  .u-share-invite *::before,
  .u-share-invite *::after {
    animation-duration: 0.01ms !important;
    transition-duration: 0.01ms !important;
  }
}
</style>
