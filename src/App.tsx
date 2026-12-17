import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Layers, RotateCcw, Settings as SettingsIcon, Sliders, Speaker } from "lucide-react";
import {
  AppSettings,
  AppStatePayload,
  AudioFlow,
  SceneRule,
  Scheme,
  SwitchToSceneResult,
} from "./types";
import { DevicesView } from "./components/DevicesView";
import { SchemesView } from "./components/SchemesView";
import { ScenesView } from "./components/ScenesView";
import { SettingsView } from "./components/SettingsView";

type Tab = "devices" | "schemes" | "scenes" | "settings";

export function App() {
  const [tab, setTab] = useState<Tab>("devices");
  const [state, setState] = useState<AppStatePayload | null>(null);
  const [banner, setBanner] = useState<{ kind: "info" | "warn" | "error"; text: string } | null>(
    null
  );

  const showBanner = (kind: "info" | "warn" | "error", text: string) => {
    setBanner({ kind, text });
    window.setTimeout(() => {
      setBanner((prev) => (prev?.text === text ? null : prev));
    }, 3800);
  };

  useEffect(() => {
    invoke<AppStatePayload>("get_app_state")
      .then(setState)
      .catch((err) => showBanner("error", `读取设备状态失败: ${String(err)}`));

    const unlistenState = listen<AppStatePayload>("state-updated", (event) => {
      setState(event.payload);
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

  const isScene = state?.status.activeSourceKind === "scene";
  const isOverride = state?.status.mode.kind === "manualOverride";

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="status-cluster">
          <div
            className={`status-pill ${isScene ? "is-scene" : ""} ${
              isOverride ? "is-override" : ""
            }`}
            title={state?.status.activeSourceName}
          >
            <span className="status-dot" />
            <span>
              {!state
                ? "正在读取系统音频..."
                : isScene
                ? `场景生效 · ${state.status.activeSourceName}`
                : isOverride
                ? `方案接管 · ${state.status.activeSourceName}`
                : `默认方案 · ${state.status.activeSourceName}`}
            </span>
          </div>

          {state && isOverride && (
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
          <button
            type="button"
            className={`segmented-btn ${tab === "devices" ? "active" : ""}`}
            onClick={() => setTab("devices")}
          >
            <Speaker size={13} />
            设备
          </button>
          <button
            type="button"
            className={`segmented-btn ${tab === "schemes" ? "active" : ""}`}
            onClick={() => setTab("schemes")}
          >
            <Sliders size={13} />
            方案
          </button>
          <button
            type="button"
            className={`segmented-btn ${tab === "scenes" ? "active" : ""}`}
            onClick={() => setTab("scenes")}
          >
            <Layers size={13} />
            场景
          </button>
          <button
            type="button"
            className={`segmented-btn ${tab === "settings" ? "active" : ""}`}
            onClick={() => setTab("settings")}
          >
            <SettingsIcon size={13} />
            设置
          </button>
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

      <main className="content">
        {!state ? (
          <div className="empty-state">正在连接原生音频服务...</div>
        ) : tab === "devices" ? (
          <DevicesView
            audio={state.audio}
            onSelectDevice={handleSelectDevice}
            onRefresh={() =>
              invoke<AppStatePayload>("get_app_state").then(setState).catch(() => {})
            }
          />
        ) : tab === "schemes" ? (
          <SchemesView
            schemes={state.config.schemes}
            audio={state.audio}
            activeSchemeId={state.config.activeSchemeId}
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
          />
        )}
      </main>
    </div>
  );
}

export default App;
