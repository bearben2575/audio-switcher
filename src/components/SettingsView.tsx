import { useState } from "react";
import { Download, FolderOpen, Upload } from "lucide-react";
import { AppSettings, SceneConflictPolicy, Scheme } from "../types";

interface SettingsViewProps {
  settings: AppSettings;
  schemes: Scheme[];
  onSaveSettings: (next: AppSettings) => void;
  onOpenConfigDir: () => void;
  onExportConfig: () => void;
  onImportConfig: () => void;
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
}: SettingsViewProps) {
  const update = <K extends keyof AppSettings>(key: K, val: AppSettings[K]) => {
    onSaveSettings({ ...settings, [key]: val });
  };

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
    </div>
  );
}
