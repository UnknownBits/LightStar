/**
 * WebAuthn 浏览器侧辅助函数。
 * 服务端返回的 challenge / 凭证 ID 都是 base64url 字符串，需要转换成 ArrayBuffer
 * 才能传给 navigator.credentials；浏览器返回的 ArrayBuffer 也要转回 base64url。
 */

interface CredentialDescriptor {
  type: string
  id: string
  transports?: string[]
}

export interface WebAuthnOptions {
  challenge: string
  rp?: { id: string; name: string }
  user?: { id: string; name: string; displayName: string }
  pubKeyCredParams?: Array<{ type: string; alg: number }>
  timeout?: number
  attestation?: string
  authenticatorSelection?: Record<string, unknown>
  excludeCredentials?: CredentialDescriptor[]
  rpId?: string
  userVerification?: string
  allowCredentials?: CredentialDescriptor[]
}

export function toB64url(buffer: ArrayBuffer | Uint8Array): string {
  const bytes = buffer instanceof Uint8Array ? buffer : new Uint8Array(buffer)
  let binary = ''
  bytes.forEach((byte) => {
    binary += String.fromCharCode(byte)
  })
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')
}

export function fromB64url(value: string): ArrayBuffer {
  const base64 = value.replace(/-/g, '+').replace(/_/g, '/')
  const padded = base64 + '='.repeat((4 - (base64.length % 4)) % 4)
  const binary = atob(padded)
  const bytes = new Uint8Array(binary.length)
  for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i)
  return bytes.buffer
}

function descriptors(list?: CredentialDescriptor[]): PublicKeyCredentialDescriptor[] {
  return (list ?? []).map((item) => ({
    type: item.type,
    id: fromB64url(item.id),
    ...(item.transports ? { transports: item.transports } : {}),
  })) as PublicKeyCredentialDescriptor[]
}

export function webAuthnSupported(): boolean {
  return typeof window !== 'undefined' && Boolean(window.PublicKeyCredential)
}

/** 注册通行密钥：把服务端的注册选项转换成浏览器选项，并序列化结果。 */
export async function createPasskey(options: WebAuthnOptions) {
  if (!options.rp || !options.user) throw new Error('服务端注册选项不完整')

  const publicKey: PublicKeyCredentialCreationOptions = {
    challenge: fromB64url(options.challenge),
    rp: options.rp,
    user: {
      id: fromB64url(options.user.id),
      name: options.user.name,
      displayName: options.user.displayName,
    },
    pubKeyCredParams: (options.pubKeyCredParams ?? []) as PublicKeyCredentialParameters[],
    timeout: options.timeout,
    attestation: (options.attestation as AttestationConveyancePreference) ?? undefined,
    authenticatorSelection: options.authenticatorSelection as
      | AuthenticatorSelectionCriteria
      | undefined,
    excludeCredentials: descriptors(options.excludeCredentials),
  }

  const credential = (await navigator.credentials.create({
    publicKey,
  })) as PublicKeyCredential | null
  if (!credential) throw new Error('未能创建通行密钥')

  const response = credential.response as AuthenticatorAttestationResponse
  return {
    id: credential.id,
    rawId: credential.id,
    type: credential.type,
    response: {
      clientDataJSON: toB64url(response.clientDataJSON),
      attestationObject: toB64url(response.attestationObject),
      transports:
        typeof response.getTransports === 'function' ? response.getTransports() : [],
    },
  }
}

/** 使用通行密钥登录：把服务端的认证选项转换成浏览器选项，并序列化断言。 */
export async function getPasskey(
  options: WebAuthnOptions,
  mediation?: 'conditional' | 'optional',
) {
  const publicKey: PublicKeyCredentialRequestOptions = {
    challenge: fromB64url(options.challenge),
    rpId: options.rpId,
    timeout: options.timeout,
    userVerification: (options.userVerification as UserVerificationRequirement) ?? undefined,
    allowCredentials: descriptors(options.allowCredentials),
  }

  const credential = (await navigator.credentials.get({
    publicKey,
    ...(mediation ? { mediation } : {}),
  })) as PublicKeyCredential | null
  if (!credential) throw new Error('未能获取通行密钥')

  const response = credential.response as AuthenticatorAssertionResponse
  return {
    id: credential.id,
    rawId: credential.id,
    type: credential.type,
    response: {
      clientDataJSON: toB64url(response.clientDataJSON),
      authenticatorData: toB64url(response.authenticatorData),
      signature: toB64url(response.signature),
      userHandle: response.userHandle ? toB64url(response.userHandle) : null,
    },
  }
}

export function describeWebAuthnError(err: unknown): string {
  const error = err as { name?: string; message?: string } | null
  switch (error?.name) {
    case 'NotAllowedError':
      return '操作已取消或等待超时，可以再试一次'
    case 'InvalidStateError':
      return '这台设备上已经存在该通行密钥，请换一台设备或改用密码登录'
    case 'NotSupportedError':
      return '当前浏览器或设备不支持通行密钥'
    case 'SecurityError':
      return '通行密钥要求安全上下文（HTTPS 或 localhost）'
    case 'AbortError':
      return '操作被中断，请重试'
    default:
      return error?.message || '通行密钥操作失败，请重试'
  }
}
