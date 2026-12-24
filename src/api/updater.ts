import {
  type AppUpdateInfo,
  type DownloadEvent,
  type InstallUpdateOutcome,
  commands,
} from '@/api/bindings'
import { Channel, invokeSafe } from '@/api/tauri'

export type { AppUpdateInfo, DownloadEvent, InstallUpdateOutcome }

export function fetchAppVersion(): Promise<string> {
  return invokeSafe(() => commands.getAppVersion())
}

export function checkAppUpdate(): Promise<AppUpdateInfo> {
  return invokeSafe(() => commands.checkAppUpdate())
}

export function installAppUpdate(
  version: string,
  onEvent: (event: DownloadEvent) => void,
): Promise<InstallUpdateOutcome> {
  const channel = new Channel<DownloadEvent>()
  channel.onmessage = onEvent
  return invokeSafe(() => commands.installUpdate(version, channel))
}

export function cancelUpdateDownload(): Promise<void> {
  return invokeSafe(() => commands.cancelUpdateDownload())
}

export function openReleaseUrl(url: string): Promise<null> {
  return invokeSafe(() => commands.openReleaseUrl(url))
}

export function restartApp(): Promise<null> {
  return invokeSafe(() => commands.restartApp())
}
