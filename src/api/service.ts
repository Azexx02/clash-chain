import {
  commands,
  type ServiceFallbackNotice,
  type ServiceInstallOutcome,
} from '@/api/bindings'
import { invokeSafe } from '@/api/tauri'

export type { ServiceFallbackNotice, ServiceInstallOutcome }

export function installService(): Promise<ServiceInstallOutcome> {
  return invokeSafe(() => commands.installService())
}

export function uninstallService(): Promise<null> {
  return invokeSafe(() => commands.uninstallService())
}

export function reinstallService(): Promise<ServiceInstallOutcome> {
  return invokeSafe(() => commands.reinstallService())
}

export function repairService(): Promise<ServiceInstallOutcome> {
  return invokeSafe(() => commands.repairService())
}

export function continueWithSidecar(): Promise<null> {
  return invokeSafe(() => commands.continueWithSidecar())
}

export function restartCore(): Promise<null> {
  return invokeSafe(() => commands.restartCore())
}

export function takeServiceFallbackNotice(): Promise<ServiceFallbackNotice | null> {
  return invokeSafe(() => commands.takeServiceFallbackNotice())
}
