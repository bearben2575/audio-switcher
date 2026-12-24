export type AudioFlow = "render" | "capture";

export interface AudioDevice {
  id: string;
  hardwareKey: string;
  name: string;
  flow: AudioFlow;
  isDefault: boolean;
  isCommDefault: boolean;
  isVirtual: boolean;
  volumePercent: number | null;
  isMuted: boolean;
}

export interface AudioSnapshot {
  speakers: AudioDevice[];
  microphones: AudioDevice[];
}

export interface ProcessInfo {
  pid: number;
  name: string;
  exePath: string;
  windowTitle: string | null;
}

export interface Scheme {
  id: string;
  name: string;
  isBuiltin: boolean;
  outputId: string | null;
  outputKey: string | null;
  outputName: string | null;
  inputId: string | null;
  inputKey: string | null;
  inputName: string | null;
  syncCommRole: boolean;
  outputVolume: number | null;
  inputVolume: number | null;
}

export type SceneTriggerMode = "foregroundWindow" | "processRunning";

export type SceneConflictPolicy =
  | "priorityThenFocusThenRecent"
  | "priorityOnly"
  | "mostRecent";

export interface SceneRule {
  id: string;
  name: string;
  enabled: boolean;
  priority: number;
  triggerMode: SceneTriggerMode;
  processNames: string[];
  windowTitleKeywords: string[];
  leaveDelaySecs: number;
  outputId: string | null;
  outputKey: string | null;
  outputName: string | null;
  inputId: string | null;
  inputKey: string | null;
  inputName: string | null;
  syncCommRole: boolean;
  outputVolume: number | null;
  inputVolume: number | null;
}

export type NavTab = "devices" | "schemes" | "scenes" | "settings";

export const DEFAULT_NAV_TAB_ORDER: NavTab[] = [
  "devices",
  "schemes",
  "scenes",
  "settings",
];

export function normalizeNavTabOrder(order?: NavTab[] | null): NavTab[] {
  const out: NavTab[] = [];
  for (const tab of order ?? []) {
    if (DEFAULT_NAV_TAB_ORDER.includes(tab) && !out.includes(tab)) {
      out.push(tab);
    }
  }
  for (const tab of DEFAULT_NAV_TAB_ORDER) {
    if (!out.includes(tab)) {
      out.push(tab);
    }
  }
  return out;
}

export interface AppSettings {
  notificationsEnabled: boolean;
  sceneConflictPolicy: SceneConflictPolicy;
  defaultSchemeId: string;
  launchAtStartup: boolean;
  minimizeToTrayOnClose: boolean;
  scenesPaused: boolean;
  remoteGuardEnabled: boolean;
  autoCheckUpdates: boolean;
  navTabOrder: NavTab[];
  restoreDefaultOnStartup: boolean;
  hotkeyCycleSchemes: string | null;
  hotkeySwitchToScene: string | null;
  hotkeyToggleMicMute: string | null;
}

export interface PersistedConfig {
  schemes: Scheme[];
  scenes: SceneRule[];
  settings: AppSettings;
  activeSchemeId: string;
}

export type RuntimeMode =
  | { kind: "auto" }
  | { kind: "manualOverride"; schemeId: string; suppressedSceneIds: string[] };

export interface EffectiveStatus {
  mode: RuntimeMode;
  activeSourceKind: "scene" | "scheme" | "manual";
  activeSourceId: string | null;
  activeSourceName: string;
  matchedSceneIds: string[];
  currentOutputName: string;
  currentInputName: string;
  activeMicMuted: boolean;
  remoteSessionActive: boolean;
  scenesPaused: boolean;
}

export interface AppStatePayload {
  audio: AudioSnapshot;
  config: PersistedConfig;
  status: EffectiveStatus;
}

export interface SwitchToSceneResult {
  switched: boolean;
  sceneName: string | null;
  message: string;
}

export type InstallKind = "installer" | "portable";

export interface UpdateAsset {
  name: string;
  url: string;
  size: number;
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseName: string;
  releaseNotes: string;
  publishedAt: string;
  htmlUrl: string;
  installKind: InstallKind;
  preferredAsset: UpdateAsset | null;
  setupAsset: UpdateAsset | null;
  portableAsset: UpdateAsset | null;
  sha256sumsUrl: string | null;
}

export interface UpdateProgress {
  phase: "downloading" | "verifying" | "installing" | "error";
  downloadedBytes: number;
  totalBytes: number;
  percent: number;
  message: string;
}

export type DiagnosticSeverity = "ok" | "info" | "warn";

export interface EndpointTopologyInfo {
  name: string;
  flow: AudioFlow;
  hardwareKey: string;
  isDefault: boolean;
  isVirtual: boolean;
  busType: string;
  parentHubId: string | null;
  parentHubName: string | null;
  isBehindHub: boolean;
  hubDeviceCount: number | null;
  sampleRateHz: number | null;
  channels: number | null;
  bitsPerSample: number | null;
  issueLevel: DiagnosticSeverity;
  issues: string[];
}

export interface AudioDiagnosticsReport {
  platform: string;
  supported: boolean;
  checkedAtMs: number;
  overallSeverity: DiagnosticSeverity;
  summary: string;
  tips: string[];
  devices: EndpointTopologyInfo[];
}
