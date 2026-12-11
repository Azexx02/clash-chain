import {
  type IpInfoView,
  type JsonValue,
  type NetworkInterfaceView_Serialize,
  type ProxyPortSettings,
  type RuntimeTrafficSnapshot,
  type SaveProxyPortsOutcome,
  commands,
} from '@/api/bindings'
import { invokeSafe } from '@/api/tauri'

export type {
  IpInfoView,
  NetworkInterfaceView_Serialize,
  ProxyPortSettings,
  RuntimeTrafficSnapshot,
  SaveProxyPortsOutcome,
}

export type RuntimeConfigMap = Partial<Record<string, JsonValue>>

export function fetchIpInfo(): Promise<IpInfoView> {
  return invokeSafe(() => commands.getIpInfo())
}

export function fetchRuntimeTrafficSnapshot(): Promise<RuntimeTrafficSnapshot> {
  return invokeSafe(() => commands.getRuntimeTrafficSnapshot())
}

export function fetchRuntimeConfig(): Promise<RuntimeConfigMap | null> {
  return invokeSafe(() => commands.getRuntimeConfig())
}

export function patchClashSettings(
  patch: Record<string, JsonValue>,
): Promise<null> {
  return invokeSafe(() => commands.patchClashConfig(patch))
}

export function saveProxyPorts(
  settings: ProxyPortSettings,
): Promise<SaveProxyPortsOutcome> {
  return invokeSafe(() => commands.saveProxyPorts(settings))
}

export function fetchNetworkInterfacesInfo(): Promise<
  NetworkInterfaceView_Serialize[]
> {
  return invokeSafe(() => commands.getNetworkInterfacesInfo())
}

export function fetchDnsConfigContent(): Promise<string | null> {
  return invokeSafe(() => commands.getDnsConfigContent())
}

export function saveDnsConfigYaml(content: string): Promise<null> {
  return invokeSafe(() => commands.saveDnsConfigYaml(content))
}

export function toggleDnsOverride(enabled: boolean): Promise<boolean> {
  return invokeSafe(() => commands.setGlobalDnsOverride(enabled))
}
