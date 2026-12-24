import {
  type ClashInfo_Serialize,
  type DeepLinkImportPayload,
  type IProfiles_Serialize,
  type IVerge_Deserialize,
  type IVerge_Serialize,
  type RunStateView_Serialize,
  type ValidationOutcome,
  commands,
} from '@/api/bindings'
import { invokeSafe } from '@/api/tauri'

export type ProfilesConfig = IProfiles_Serialize
export type VergeConfig = IVerge_Serialize
export type VergePatch = IVerge_Deserialize
export type RunStateView = RunStateView_Serialize
export type ClashInfo = ClashInfo_Serialize
export type DeepLinkImportEvent = DeepLinkImportPayload

export function fetchProfiles(): Promise<ProfilesConfig> {
  return invokeSafe(() => commands.getProfiles())
}

export function takeDeepLinkImportEvent(): Promise<DeepLinkImportEvent | null> {
  return invokeSafe(() => commands.takeDeepLinkImportEvent())
}

export function importProfileFromUrl(url: string): Promise<null> {
  return invokeSafe(() => commands.importProfile(url, null))
}

export function importLocalProfileFile(): Promise<boolean> {
  return invokeSafe(() => commands.importLocalProfileFile())
}

export function createLocalProfile(
  name: string,
  yamlContent: string,
): Promise<null> {
  return invokeSafe(() =>
    commands.createProfile(
      {
        type: 'local',
        name,
        desc: null,
        url: null,
        option: null,
      },
      yamlContent,
    ),
  )
}

export function updateProfileById(uid: string): Promise<null> {
  return invokeSafe(() => commands.updateProfile(uid, null))
}

export function patchProfileSchedule(
  uid: string,
  allowAutoUpdate: boolean,
  updateInterval: number | null,
): Promise<null> {
  return invokeSafe(() =>
    commands.patchProfile(uid, {
      option: {
        allow_auto_update: allowAutoUpdate,
        update_interval: updateInterval,
      },
    }),
  )
}

export function fetchNextUpdateTime(uid: string): Promise<number | null> {
  return invokeSafe(() => commands.getNextUpdateTime(uid))
}

export function deleteProfileById(uid: string): Promise<null> {
  return invokeSafe(() => commands.deleteProfile(uid))
}

export function enhanceProfiles(): Promise<ValidationOutcome> {
  return invokeSafe(() => commands.enhanceProfiles())
}

export function fetchVergeConfig(): Promise<VergeConfig> {
  return invokeSafe(() => commands.getVergeConfig())
}

export function patchVergeConfig(patch: VergePatch): Promise<null> {
  return invokeSafe(() => commands.patchVergeConfig(patch))
}

export function fetchRuntimeState(): Promise<RunStateView> {
  return invokeSafe(() => commands.getRuntimeState())
}

export function fetchClashInfo(): Promise<ClashInfo> {
  return invokeSafe(() => commands.getClashInfo())
}

export function fetchClashLogs(): Promise<string[]> {
  return invokeSafe(() => commands.getClashLogs())
}
