import { useState } from "react";
import { Download, ExternalLink, FolderOpen, RefreshCw, Upload } from "lucide-react";
import {
  AppSettings,
  SceneConflictPolicy,
  Scheme,
  UpdateInfo,
  UpdateProgress,
} from "../types";

interface SettingsViewProps {
  settings: AppSettings;
  schemes: Scheme[];
  onSaveSettings: (next: AppSettings) => void;
  onOpenConfigDir: () => void;
  onExportConfig: () => void;
  onImportConfig: () => void;
  appVersion: string;
  updateInfo: UpdateInfo | null;
  updateChecking: boolean;
  updateProgress: UpdateProgress | null;
  updateError: string | null;
  onCheckUpdate: () => void;
  onInstallUpdate: (preferInstaller?: boolean) => void;
  onOpenReleasePage: (url?: string) => void;
}

function formatBytes(bytes: number): string {
  if (!bytes || bytes <= 0) return "";
  const mb = bytes / (1024 * 1024);
  return `${mb.toFixed(mb >= 10 ? 1 : 2)} MB`;
}

function formatKeyEvent(e: React.KeyboardEvent<HTMLInputElement>): string | null {
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (e.metaKey) mods.push("Super");

  const ignore = new Set(["Control", "Alt", "Shift", "Meta"]);
  if (ignore.has(e.key)) return null;

  let key = e.key;
  if (key === " ") key = "Space";
  else if (key.length === 1) key = key.toUpperCase();
  else if (key.startsWith("Arrow")) key = key.replace("Arrow", "");

  if (mods.length === 0 && !/^F\d+$/.test(key)) {
    return null;
  }
  return [...mods, key].join("+");
}

function HotkeyRecorder({
  label,
  desc,
  value,
  onChange,
}: {
  label: string;
  desc: string;
  value: string | null;
  onChange: (next: string | null) => void;
}) {
  const [recording, setRecording] = useState(false);

  return (
    <div className="setting-row">
      <div>
        <div style={{ fontWeight: 500 }}>{label}</div>
        <div className="setting-desc">{desc}</div>
      </div>
      <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
        <input
          readOnly
          className="input"
          style={{ width: 155, textAlign: "center", cursor: "pointer" }}
          value={recording ? "请按下组合键..." : value ?? "未设置"}
          onFocus={() => setRecording(true)}
          onBlur={() => setRecording(false)}
          onKeyDown={(e) => {
            e.preventDefault();
            if (e.key === "Escape" || e.key === "Backspace") {
              onChange(null);
              setRecording(false);
              (e.target as HTMLInputElement).blur();
              return;
            }
            const combo = formatKeyEvent(e);
            if (combo) {
              onChange(combo);
              setRecording(false);
              (e.target as HTMLInputElement).blur();
            }
          }}
        />
        {value && (
          <button type="button" className="btn compact" onClick={() => onChange(null)}>
            清除
          </button>
        )}
      </div>
    </div>
  );
}

export function SettingsView({
  settings,
  schemes,
  onSaveSettings,
  onOpenConfigDir,
  onExportConfig,
  onImportConfig,
  appVersion,
  updateInfo,
  updateChecking,
  updateProgress,
  updateError,
  onCheckUpdate,
  onInstallUpdate,
  onOpenReleasePage,
}: SettingsViewProps) {
  const update = <K extends keyof AppSettings>(key: K, val: AppSettings[K]) => {
    onSaveSettings({ ...settings, [key]: val });
  };
  const isUpdating =
    updateProgress !== null && updateProgress.phase !== "error";
  const targetAsset = updateInfo?.preferredAsset ?? null;
  const publishedDate = updateInfo?.publishedAt
    ? updateInfo.publishedAt.slice(0, 10)
    : "";

  return (
    <div>
      <div className="section-block">
        <div className="section-header">
          <span className="section-title">通知、护栏与窗口行为</span>
        </div>
        <div className="settings-group">
          <div className="setting-row">
            <div>
              <div style={{ fontWeight: 500 }}>切换设备时发送系统通知</div>
              <div className="setting-desc">默认开启，场景自动切换或启用方案时弹出系统提示</div>
            </div>
            <button
              type="button"
              className={`switch ${settings.notificationsEnabled ? "on" : ""}`}
              onClick={() => update("notificationsEnabled", !settings.notificationsEnabled)}
            >
              <span className="switch-knob" />
            </button>
          </div>

          <div className="setting-row">
            <div>
              <div style={{ fontWeight: 500 }}>暂停全部场景自动切换</div>
              <div className="setting-desc">临时冻结场景自动监听，只通过手动方案或设备页切换</div>
            </div>
            <button
              type="button"
              className={`switch ${settings.scenesPaused ? "on" : ""}`}
              onClick={() => update("scenesPaused", !settings.scenesPaused)}
            >
              <span className="switch-knob" />
            </button>
          </div>

          <div className="setting-row">
            <div>
              <div style={{ fontWeight: 500 }}>远程会话防抢占保护（UU远程 / RDP）</div>
              <div className="setting-desc">
                检测到远程桌面或虚拟远程声卡接管默认输出时，自动暂停场景抢切
              </div>
            </div>
            <button
              type="button"
              className={`switch ${settings.remoteGuardEnabled ? "on" : ""}`}
              onClick={() => update("remoteGuardEnabled", !settings.remoteGuardEnabled)}
            >
              <span className="switch-knob" />
            </button>
          </div>

          <div className="setting-row">
            <div>
              <div style={{ fontWeight: 500 }}>关闭窗口时最小化到系统托盘</div>
              <div className="setting-desc">销毁界面释放 WebView2 内存，仅保留极轻 Rust 后台监听</div>
            </div>
            <button
              type="button"
              className={`switch ${settings.minimizeToTrayOnClose ? "on" : ""}`}
              onClick={() => update("minimizeToTrayOnClose", !settings.minimizeToTrayOnClose)}
            >
              <span className="switch-knob" />
            </button>
          </div>

          <div className="setting-row">
            <div>
              <div style={{ fontWeight: 500 }}>开机自动启动（静默进托盘）</div>
              <div className="setting-desc">登录系统时自动启动纯 Rust 托盘后台，不弹出主窗口</div>
            </div>
            <button
              type="button"
              className={`switch ${settings.launchAtStartup ? "on" : ""}`}
              onClick={() => update("launchAtStartup", !settings.launchAtStartup)}
            >
              <span className="switch-knob" />
            </button>
          </div>
        </div>
      </div>

      <div className="section-block">
        <div className="section-header">
          <span className="section-title">全局快捷键（点击输入框后直接按下组合键）</span>
        </div>
        <div className="settings-group">
          <HotkeyRecorder
            label="循环切换方案"
            desc="全屏游戏或看视频时直接顺次切换内置及自定义方案"
            value={settings.hotkeyCycleSchemes}
            onChange={(val) => update("hotkeyCycleSchemes", val)}
          />
          <HotkeyRecorder
            label="一键切回场景模式"
            desc="手动方案接管时校验并恢复当前满足条件的场景"
            value={settings.hotkeySwitchToScene}
            onChange={(val) => update("hotkeySwitchToScene", val)}
          />
          <HotkeyRecorder
            label="静音 / 取消静音当前麦克风"
            desc="快速切换当前默认输入麦克风的静音状态"
            value={settings.hotkeyToggleMicMute}
            onChange={(val) => update("hotkeyToggleMicMute", val)}
          />
        </div>
      </div>

      <div className="section-block">
        <div className="section-header">
          <span className="section-title">默认模式与多场景冲突规则</span>
        </div>
        <div className="settings-group">
          <div className="setting-row">
            <div>
              <div style={{ fontWeight: 500 }}>默认兜底方案</div>
              <div className="setting-desc">所有监听场景退出或离开前台后，自动还原为此方案</div>
            </div>
            <select
              className="select select-inline"
              value={settings.defaultSchemeId}
              onChange={(e) => update("defaultSchemeId", e.target.value)}
            >
              {schemes.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </select>
          </div>

          <div className="setting-row">
            <div>
              <div style={{ fontWeight: 500 }}>同时触发多个场景时的判断策略</div>
              <div className="setting-desc">
                当两个及以上场景规则同时满足时，决定优先使用哪一个场景
              </div>
            </div>
            <select
              className="select select-inline"
              value={settings.sceneConflictPolicy}
              onChange={(e) =>
                update("sceneConflictPolicy", e.target.value as SceneConflictPolicy)
              }
            >
              <option value="priorityThenFocusThenRecent">
                优先级排序 → 前台窗口 → 最近触发（推荐）
              </option>
              <option value="priorityOnly">严格按场景列表顺序（#1 优先）</option>
              <option value="mostRecent">最近刚触发的场景优先（LIFO）</option>
            </select>
          </div>
        </div>
      </div>

      <div className="section-block">
        <div className="section-header">
          <span className="section-title">配置备份与目录</span>
        </div>
        <div className="settings-group">
          <div className="setting-row">
            <div>
              <div style={{ fontWeight: 500 }}>配置文件管理</div>
              <div className="setting-desc">快速打开本地配置文件夹，或导入导出完整方案/场景备份</div>
            </div>
            <div style={{ display: "flex", gap: 6 }}>
              <button type="button" className="btn compact" onClick={onOpenConfigDir}>
                <FolderOpen size={12} />
                打开目录
              </button>
              <button type="button" className="btn compact" onClick={onExportConfig}>
                <Download size={12} />
                导出
              </button>
              <button type="button" className="btn compact" onClick={onImportConfig}>
                <Upload size={12} />
                导入
              </button>
            </div>
          </div>
        </div>
      </div>

      <div className="section-block">
        <div className="section-header">
          <span className="section-title">软件更新</span>
        </div>
        <div className="settings-group">
          <div className="setting-row">
            <div>
              <div style={{ fontWeight: 500 }}>启动时自动检查更新</div>
              <div className="setting-desc">
                启动后静默检查一次 GitHub Releases，离线或受限时不会弹窗打扰
              </div>
            </div>
            <button
              type="button"
              className={`switch ${settings.autoCheckUpdates ? "on" : ""}`}
              onClick={() => update("autoCheckUpdates", !settings.autoCheckUpdates)}
            >
              <span className="switch-knob" />
            </button>
          </div>

          <div className="setting-row" style={{ flexDirection: "column", alignItems: "stretch", gap: 10 }}>
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
              <div>
                <div style={{ display: "flex", alignItems: "center", gap: 8, fontWeight: 500 }}>
                  <span>当前版本：v{appVersion}</span>
                  {updateInfo && (
                    <span className="badge muted">
                      {updateInfo.installKind === "installer" ? "安装版" : "便携版"}
                    </span>
                  )}
                  {updateInfo?.hasUpdate && (
                    <span className="badge primary">新版本 v{updateInfo.latestVersion}</span>
                  )}
                  {updateInfo && !updateInfo.hasUpdate && (
                    <span className="badge green">已是最新</span>
                  )}
                </div>
                <div className="setting-desc">
                  {!updateInfo
                    ? "点击右侧按钮检查 GitHub Releases 最新版本（下载后自动校验 SHA-256）"
                    : updateInfo.hasUpdate
                    ? `发现 ${updateInfo.releaseName}${publishedDate ? ` · 发布于 ${publishedDate}` : ""}${
                        targetAsset?.size ? ` · ${formatBytes(targetAsset.size)}` : ""
                      }`
                    : `已与 GitHub 最新正式版 v${updateInfo.latestVersion} 保持一致`}
                </div>
              </div>

              <div style={{ display: "flex", gap: 6, flexShrink: 0 }}>
                <button
                  type="button"
                  className="btn compact"
                  disabled={updateChecking || isUpdating}
                  onClick={onCheckUpdate}
                >
                  <RefreshCw size={12} className={updateChecking ? "spin" : ""} />
                  {updateChecking ? "检查中..." : "检查更新"}
                </button>
                {updateInfo?.hasUpdate && targetAsset && (
                  <button
                    type="button"
                    className="btn primary compact"
                    disabled={isUpdating}
                    onClick={() => onInstallUpdate()}
                  >
                    <Download size={12} />
                    {isUpdating
                      ? "更新中..."
                      : updateInfo.installKind === "installer"
                      ? "下载并安装"
                      : "一键更新"}
                  </button>
                )}
                <button
                  type="button"
                  className="btn compact"
                  onClick={() => onOpenReleasePage(updateInfo?.htmlUrl)}
                  title="在浏览器中打开发布页"
                >
                  <ExternalLink size={12} />
                  发布页
                </button>
              </div>
            </div>

            {updateInfo?.hasUpdate && updateInfo.releaseNotes.trim() && (
              <div className="update-notes">{updateInfo.releaseNotes.trim()}</div>
            )}

            {updateProgress && (
              <div className="update-progress-wrap">
                <div className="update-progress-meta">
                  <span>{updateProgress.message}</span>
                  <span>
                    {updateProgress.totalBytes > 0
                      ? `${formatBytes(updateProgress.downloadedBytes)} / ${formatBytes(updateProgress.totalBytes)}`
                      : `${updateProgress.percent}%`}
                  </span>
                </div>
                <div className="update-progress-track">
                  <div
                    className="update-progress-fill"
                    style={{ width: `${Math.min(100, Math.max(0, updateProgress.percent))}%` }}
                  />
                </div>
              </div>
            )}

            {updateError && <div className="update-error">{updateError}</div>}
          </div>
        </div>
      </div>
    </div>
  );
}
