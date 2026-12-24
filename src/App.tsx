import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { Layers, RotateCcw, Settings as SettingsIcon, Sliders, Speaker } from "lucide-react";
import {
  AppSettings,
  AppStatePayload,
  AudioDiagnosticsReport,
  AudioFlow,
  NavTab,
  normalizeNavTabOrder,
  SceneRule,
  Scheme,
  SwitchToSceneResult,
  UpdateInfo,
  UpdateProgress,
} from "./types";
import { DevicesView } from "./components/DevicesView";
import { SchemesView } from "./components/SchemesView";
import { ScenesView } from "./components/ScenesView";
import { SettingsView } from "./components/SettingsView";

const NAV_TAB_META: Record<NavTab, { label: string; icon: React.ReactNode }> = {
  devices: { label: "设备", icon: <Speaker size={13} /> },
  schemes: { label: "方案", icon: <Sliders size={13} /> },
  scenes: { label: "场景", icon: <Layers size={13} /> },
  settings: { label: "设置", icon: <SettingsIcon size={13} /> },
};

export function App() {
  const [tab, setTab] = useState<NavTab>("devices");
  const initialTabApplied = useRef(false);
  const [state, setState] = useState<AppStatePayload | null>(null);
  const [banner, setBanner] = useState<{ kind: "info" | "warn" | "error"; text: string } | null>(
    null
  );
  const [appVersion, setAppVersion] = useState("0.4.2");
  const [updateInfo, setUpdateInfo] = useState<UpdateInfo | null>(null);
  const [updateChecking, setUpdateChecking] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgress | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [updateBannerDismissed, setUpdateBannerDismissed] = useState(false);
  const [diagnosticsReport, setDiagnosticsReport] = useState<AudioDiagnosticsReport | null>(null);
  const [diagnosticsRunning, setDiagnosticsRunning] = useState(false);
  const [diagnosticsError, setDiagnosticsError] = useState<string | null>(null);

  const showBanner = (kind: "info" | "warn" | "error", text: string) => {
    setBanner({ kind, text });
    window.setTimeout(() => {
      setBanner((prev) => (prev?.text === text ? null : prev));
    }, 3800);
  };

  useEffect(() => {
    invoke<AppStatePayload>("get_app_state")
      .then((payload) => {
        setState(payload);
        if (!initialTabApplied.current) {
          initialTabApplied.current = true;
          setTab(normalizeNavTabOrder(payload.config.settings.navTabOrder)[0]);
        }
      })
      .catch((err) => showBanner("error", `读取设备状态失败: ${String(err)}`));

    invoke<string>("get_app_version")
      .then((v) => {
        if (v) setAppVersion(v);
      })
      .catch(() => {});

    invoke<UpdateInfo | null>("get_cached_update")
      .then((info) => {
        if (info) setUpdateInfo(info);
      })
      .catch(() => {});

    const unlistenState = listen<AppStatePayload>("state-updated", (event) => {
      setState(event.payload);
    });

    const unlistenUpdateAvailable = listen<UpdateInfo>("update-available", (event) => {
      setUpdateInfo(event.payload);
      setUpdateBannerDismissed(false);
    });

    const unlistenUpdateProgress = listen<UpdateProgress>("update-progress", (event) => {
      setUpdateProgress(event.payload);
      if (event.payload.phase === "error") {
        setUpdateError(event.payload.message);
      }
    });

    const appWin = getCurrentWindow();
    appWin
      .theme()
      .then((t) => {
        if (t) document.documentElement.dataset.theme = t;
      })
      .catch(() => {});
    const unlistenTheme = appWin.onThemeChanged(({ payload }) => {
      document.documentElement.dataset.theme = payload;
    });

    return () => {
      unlistenState.then((u) => u());
      unlistenUpdateAvailable.then((u) => u());
      unlistenUpdateProgress.then((u) => u());
      unlistenTheme.then((u) => u());
    };
  }, []);

  const handleSelectDevice = async (flow: AudioFlow, deviceId: string) => {
    try {
      const next = await invoke<AppStatePayload>("select_device", { flow, deviceId });
      setState(next);
    } catch (err) {
      showBanner("error", String(err));
    }
  };

  const handleSetVolume = async (deviceId: string, volumePercent: number) => {
    try {
      const next = await invoke<AppStatePayload>("set_device_volume", {
        deviceId,
        volumePercent,
      });
      setState(next);
    } catch (err) {
      showBanner("error", String(err));
    }
  };

  const handleToggleMicMute = async () => {
    try {
      const next = await invoke<AppStatePayload>("toggle_active_mic_mute");
      setState(next);
    } catch (err) {
      showBanner("error", String(err));
    }
  };

  const handleActivateScheme = async (schemeId: string) => {
    try {
      const next = await invoke<AppStatePayload>("activate_scheme", { schemeId });
      setState(next);
    } catch (err) {
      showBanner("error", String(err));
    }
  };

  const handleSwitchToSceneMode = async () => {
    try {
      const res = await invoke<SwitchToSceneResult>("switch_to_scene_mode");
      const next = await invoke<AppStatePayload>("get_app_state");
      setState(next);
      showBanner(res.switched ? "info" : "warn", res.message);
    } catch (err) {
      showBanner("error", String(err));
    }
  };

  const handleSaveSchemes = async (schemes: Scheme[]) => {
    try {
      const next = await invoke<AppStatePayload>("save_schemes", { schemes });
      setState(next);
    } catch (err) {
      showBanner("error", String(err));
    }
  };

  const handleSaveScenes = async (scenes: SceneRule[]) => {
    try {
      const next = await invoke<AppStatePayload>("save_scenes", { scenes });
      setState(next);
    } catch (err) {
      showBanner("error", String(err));
    }
  };

  const handleSaveSettings = async (settings: AppSettings) => {
    try {
      const next = await invoke<AppStatePayload>("save_settings", { settings });
      setState(next);
    } catch (err) {
      showBanner("error", String(err));
    }
  };

  const handleOpenConfigDir = async () => {
    try {
      await invoke("open_config_dir");
    } catch (err) {
      showBanner("error", String(err));
    }
  };

  const handleExportConfig = async () => {
    try {
      const file = await saveDialog({
        defaultPath: "audio-switcher-config.json",
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (typeof file === "string" && file) {
        await invoke("export_config_file", { path: file });
        showBanner("info", "配置已成功导出备份");
      }
    } catch (err) {
      showBanner("error", String(err));
    }
  };

  const handleImportConfig = async () => {
    try {
      const file = await openDialog({
        multiple: false,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (typeof file === "string" && file) {
        const next = await invoke<AppStatePayload>("import_config_file", { path: file });
        setState(next);
        showBanner("info", "配置已导入并立即应用");
      }
    } catch (err) {
      showBanner("error", String(err));
    }
  };

  const handleCheckUpdate = async () => {
    setUpdateChecking(true);
    setUpdateError(null);
    setUpdateProgress(null);
    try {
      const info = await invoke<UpdateInfo>("check_for_updates");
      setUpdateInfo(info);
      if (info.hasUpdate) {
        setUpdateBannerDismissed(false);
        showBanner("info", `发现新版本 v${info.latestVersion}`);
      } else {
        showBanner("info", `当前已是最新版本（v${info.currentVersion}）`);
      }
    } catch (err) {
      const msg = String(err);
      setUpdateError(msg);
      showBanner("error", msg);
    } finally {
      setUpdateChecking(false);
    }
  };

  const handleInstallUpdate = async (preferInstaller?: boolean) => {
    setUpdateError(null);
    setUpdateProgress({
      phase: "downloading",
      downloadedBytes: 0,
      totalBytes: 0,
      percent: 0,
      message: "正在准备下载更新...",
    });
    try {
      await invoke("install_update", {
        preferInstaller: preferInstaller ?? null,
      });
      showBanner("info", "校验通过，正在启动更新程序...");
    } catch (err) {
      const msg = String(err);
      setUpdateError(msg);
      setUpdateProgress(null);
      showBanner("error", msg);
    }
  };

  const handleOpenReleasePage = async (url?: string) => {
    try {
      await invoke("open_release_page", { url: url ?? null });
    } catch (err) {
      showBanner("error", String(err));
    }
  };

  const handleRunDiagnostics = async () => {
    setDiagnosticsRunning(true);
    setDiagnosticsError(null);
    try {
      const report = await invoke<AudioDiagnosticsReport>("run_port_diagnostics");
      setDiagnosticsReport(report);
    } catch (err) {
      const msg = String(err);
      setDiagnosticsError(msg);
      showBanner("error", `接口诊断失败: ${msg}`);
    } finally {
      setDiagnosticsRunning(false);
    }
  };

  const isScene = state?.status.activeSourceKind === "scene";
  const isManual = state?.status.activeSourceKind === "manual";
  const isOverride = state?.status.mode.kind === "manualOverride";
  const isRemoteBlocked = Boolean(
    state?.status.remoteSessionActive && state?.config.settings.remoteGuardEnabled
  );

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="status-cluster">
          <div
            className={`status-pill ${isScene ? "is-scene" : ""} ${
              isOverride || state?.status.scenesPaused || isRemoteBlocked ? "is-override" : ""
            }`}
            title={state?.status.activeSourceName}
          >
            <span className="status-dot" />
            <span>
              {!state
                ? "正在读取系统音频..."
                : state.status.scenesPaused
                ? `已暂停场景 · ${state.status.activeSourceName}`
                : isRemoteBlocked
                ? `远程保护 · ${state.status.currentOutputName}`
                : isScene
                ? `场景生效 · ${state.status.activeSourceName}`
                : isOverride
                ? `方案接管 · ${state.status.activeSourceName}`
                : isManual
                ? `手动设备 · ${state.status.activeSourceName}`
                : state.status.activeSourceId === state.config.settings.defaultSchemeId
                ? `默认方案 · ${state.status.activeSourceName}`
                : `当前方案 · ${state.status.activeSourceName}`}
            </span>
          </div>

          {state && isOverride && !state.status.scenesPaused && (
            <button
              type="button"
              className="btn compact"
              onClick={handleSwitchToSceneMode}
              title="检测当前是否有满足条件的场景并切回"
            >
              <RotateCcw size={12} />
              切回场景
            </button>
          )}
        </div>

        <nav className="segmented" aria-label="视图切换">
          {normalizeNavTabOrder(state?.config.settings.navTabOrder).map((item) => {
            const meta = NAV_TAB_META[item];
            return (
              <button
                key={item}
                type="button"
                className={`segmented-btn ${tab === item ? "active" : ""}`}
                onClick={() => setTab(item)}
              >
                {meta.icon}
                {meta.label}
                {item === "settings" && updateInfo?.hasUpdate && (
                  <span className="tab-dot" title="发现新版本" />
                )}
              </button>
            );
          })}
        </nav>
      </header>

      {banner && (
        <div className={`banner ${banner.kind}`}>
          <span>{banner.text}</span>
          <button type="button" className="btn compact" onClick={() => setBanner(null)}>
            知道了
          </button>
        </div>
      )}

      {!banner && updateInfo?.hasUpdate && !updateBannerDismissed && tab !== "settings" && (
        <div className="banner info">
          <span>
            发现新版本 <strong>v{updateInfo.latestVersion}</strong>（当前 v{appVersion}）
          </span>
          <div style={{ display: "flex", gap: 6 }}>
            <button
              type="button"
              className="btn primary compact"
              onClick={() => setTab("settings")}
            >
              前往更新
            </button>
            <button
              type="button"
              className="btn compact"
              onClick={() => setUpdateBannerDismissed(true)}
            >
              稍后
            </button>
          </div>
        </div>
      )}

      <main className="content">
        {!state ? (
          <div className="empty-state">正在连接原生音频服务...</div>
        ) : tab === "devices" ? (
          <DevicesView
            audio={state.audio}
            onSelectDevice={handleSelectDevice}
            onSetVolume={handleSetVolume}
            onToggleMicMute={handleToggleMicMute}
            onRefresh={() =>
              invoke<AppStatePayload>("get_app_state").then(setState).catch(() => {})
            }
          />
        ) : tab === "schemes" ? (
          <SchemesView
            schemes={state.config.schemes}
            audio={state.audio}
            activeSchemeId={state.status.activeSourceId ?? state.config.activeSchemeId}
            activeSourceKind={state.status.activeSourceKind}
            defaultSchemeId={state.config.settings.defaultSchemeId}
            onActivate={handleActivateScheme}
            onSetDefault={(id) =>
              handleSaveSettings({ ...state.config.settings, defaultSchemeId: id })
            }
            onSaveSchemes={handleSaveSchemes}
          />
        ) : tab === "scenes" ? (
          <ScenesView
            scenes={state.config.scenes}
            audio={state.audio}
            status={state.status}
            onSaveScenes={handleSaveScenes}
            onSwitchToSceneMode={handleSwitchToSceneMode}
          />
        ) : (
          <SettingsView
            settings={state.config.settings}
            schemes={state.config.schemes}
            onSaveSettings={handleSaveSettings}
            onOpenConfigDir={handleOpenConfigDir}
            onExportConfig={handleExportConfig}
            onImportConfig={handleImportConfig}
            appVersion={appVersion}
            updateInfo={updateInfo}
            updateChecking={updateChecking}
            updateProgress={updateProgress}
            updateError={updateError}
            onCheckUpdate={handleCheckUpdate}
            onInstallUpdate={handleInstallUpdate}
            onOpenReleasePage={handleOpenReleasePage}
            diagnosticsReport={diagnosticsReport}
            diagnosticsRunning={diagnosticsRunning}
            diagnosticsError={diagnosticsError}
            onRunDiagnostics={handleRunDiagnostics}
          />
        )}
      </main>
    </div>
  );
}

export default App;
