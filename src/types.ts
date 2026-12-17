export type AudioFlow = "render" | "capture";

export interface AudioDevice {
  id: string;
  hardwareKey: string;
  name: string;
  flow: AudioFlow;
  isDefault: boolean;
  isCommDefault: boolean;
  isVirtual: boolean;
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
  outputKey: string | null;
  inputKey: string | null;
  syncCommRole: boolean;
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
  outputKey: string | null;
  inputKey: string | null;
  syncCommRole: boolean;
}

export interface AppSettings {
  notificationsEnabled: boolean;
  sceneConflictPolicy: SceneConflictPolicy;
  defaultSchemeId: string;
  launchAtStartup: boolean;
  minimizeToTrayOnClose: boolean;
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
  activeSourceKind: "scene" | "scheme";
  activeSourceId: string | null;
  activeSourceName: string;
  matchedSceneIds: string[];
  currentOutputName: string;
  currentInputName: string;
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
