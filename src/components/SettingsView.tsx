import { useRef, useState } from "react";
import {
  Activity,
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  Download,
  ExternalLink,
  FolderOpen,
  GripVertical,
  Info,
  Layers,
  RefreshCw,
  RotateCcw,
  Settings as SettingsIcon,
  Sliders,
  Speaker,
  Upload,
} from "lucide-react";
import {
  AppSettings,
  AudioDiagnosticsReport,
  DEFAULT_NAV_TAB_ORDER,
  EndpointTopologyInfo,
  NavTab,
  normalizeNavTabOrder,
  SceneConflictPolicy,
  Scheme,
  UpdateInfo,
  UpdateProgress,
} from "../types";

const NAV_TAB_LABELS: Record<NavTab, { label: string; icon: React.ReactNode }> = {
  devices: { label: "设备", icon: <Speaker size={13} /> },
  schemes: { label: "方案", icon: <Sliders size={13} /> },
  scenes: { label: "场景", icon: <Layers size={13} /> },
  settings: { label: "设置", icon: <SettingsIcon size={13} /> },
};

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
  diagnosticsReport: AudioDiagnosticsReport | null;
  diagnosticsRunning: boolean;
  diagnosticsError: string | null;
  onRunDiagnostics: () => void;
}

function formatDiagTime(ms: number): string {
  if (!ms) return "";
  try {
    return new Date(ms).toLocaleTimeString("zh-CN", {
      hour12: false,
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
    });
  } catch {
    return "";
  }
}

function formatBusLabel(busType: string): string {
  switch (busType) {
    case "USB":
      return "USB";
    case "Bluetooth":
      return "蓝牙";
    case "HDMI/DP":
      return "HDMI/DP";
    case "Built-in":
      return "板载声卡";
    case "Virtual":
      return "虚拟设备";
    default:
      return "未知总线";
  }
}

function formatDeviceSpec(dev: EndpointTopologyInfo): string {
  const parts: string[] = [];
  if (dev.sampleRateHz) parts.push(`${dev.sampleRateHz} Hz`);
  if (dev.channels) parts.push(`${dev.channels} ch`);
  if (dev.bitsPerSample) parts.push(`${dev.bitsPerSample} bit`);
  return parts.join(" · ");
}

function formatTopologyText(dev: EndpointTopologyInfo): string {
  if (dev.isVirtual) return "软件虚拟端点（不占用物理接口）";
  if (dev.busType === "USB") {
    if (dev.isBehindHub) {
      const hub = dev.parentHubName || "USB 集线器";
      const cnt = dev.hubDeviceCount !== null ? `共 ${dev.hubDeviceCount} 个设备` : "经过集线器";
      return `经由非根集线器：${hub}（${cnt}）`;
    }
    if (dev.parentHubName) {
      return `直连 ${dev.parentHubName}`;
    }
    return "USB 根控制器直连";
  }
  if (dev.busType === "Bluetooth") return "无线蓝牙连接";
  if (dev.busType === "HDMI/DP") return "显卡数字音频通道";
  if (dev.busType === "Built-in") return "主板集成音频通道";
  return "未识别物理总线";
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
  diagnosticsReport,
  diagnosticsRunning,
  diagnosticsError,
  onRunDiagnostics,
}: SettingsViewProps) {
  const update = <K extends keyof AppSettings>(key: K, val: AppSettings[K]) => {
    onSaveSettings({ ...settings, [key]: val });
  };
  const [draggingTab, setDraggingTab] = useState<NavTab | null>(null);
  const [dragOverTab, setDragOverTab] = useState<NavTab | null>(null);
  const [dragOffsetX, setDragOffsetX] = useState(0);
  const dragPointerId = useRef<number | null>(null);
  const dragStartX = useRef(0);
  const draggingTabRef = useRef<NavTab | null>(null);
  const dragOverTabRef = useRef<NavTab | null>(null);
  const chipRefs = useRef<Partial<Record<NavTab, HTMLDivElement | null>>>({});
  const navOrder = normalizeNavTabOrder(settings.navTabOrder);
  const isDefaultNavOrder = navOrder.every((t, i) => t === DEFAULT_NAV_TAB_ORDER[i]);

  const moveNavTab = (fromIndex: number, toIndex: number) => {
    if (toIndex < 0 || toIndex >= navOrder.length || fromIndex === toIndex) return;
    const next = [...navOrder];
    const [moved] = next.splice(fromIndex, 1);
    next.splice(toIndex, 0, moved);
    update("navTabOrder", next);
  };

  const findHitNavTab = (clientX: number): NavTab | null => {
    let nearest: NavTab | null = null;
    let nearestDist = Number.POSITIVE_INFINITY;
    for (const item of navOrder) {
      const el = chipRefs.current[item];
      if (!el) continue;
      const rect = el.getBoundingClientRect();
      if (clientX >= rect.left && clientX <= rect.right) {
        return item;
      }
      const center = rect.left + rect.width / 2;
      const dist = Math.abs(clientX - center);
      if (dist < nearestDist) {
        nearestDist = dist;
        nearest = item;
      }
    }
    return nearest;
  };

  const finishPointerDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    if (dragPointerId.current !== e.pointerId) return;
    try {
      e.currentTarget.releasePointerCapture(e.pointerId);
    } catch {
      // ignore if capture was already released
    }
    const fromTab = draggingTabRef.current;
    const toTab = dragOverTabRef.current;
    if (fromTab && toTab && fromTab !== toTab) {
      moveNavTab(navOrder.indexOf(fromTab), navOrder.indexOf(toTab));
    }
    dragPointerId.current = null;
    draggingTabRef.current = null;
    dragOverTabRef.current = null;
    setDraggingTab(null);
    setDragOverTab(null);
    setDragOffsetX(0);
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
          <span className="section-title">右上角导航栏排列</span>
          {!isDefaultNavOrder && (
            <button
              type="button"
              className="btn compact"
              onClick={() => update("navTabOrder", [...DEFAULT_NAV_TAB_ORDER])}
            >
              <RotateCcw size={12} />
              恢复默认顺序
            </button>
          )}
        </div>
        <div className="settings-group">
          <div
            className="setting-row"
            style={{ flexDirection: "column", alignItems: "stretch", gap: 10 }}
          >
            <div>
              <div style={{ fontWeight: 500 }}>自定义导航按钮顺序</div>
              <div className="setting-desc">
                拖拽标签或点击左右箭头即时调整右上角排列并自动保存；打开窗口时默认进入排在第 1 位的页面
              </div>
            </div>
            <div className="nav-order-strip">
              {navOrder.map((item, idx) => {
                const meta = NAV_TAB_LABELS[item];
                const isDragging = draggingTab === item;
                const isOver = dragOverTab === item && draggingTab !== item;
                return (
                  <div
                    key={item}
                    ref={(el) => {
                      chipRefs.current[item] = el;
                    }}
                    className={`nav-order-chip ${isDragging ? "is-dragging" : ""} ${
                      isOver ? "is-drop-target" : ""
                    }`}
                    style={
                      isDragging
                        ? { transform: `translateX(${dragOffsetX}px) scale(1.03)` }
                        : undefined
                    }
                    onPointerDown={(e) => {
                      if (e.button !== 0) return;
                      if ((e.target as HTMLElement).closest("button")) return;
                      e.preventDefault();
                      e.currentTarget.setPointerCapture(e.pointerId);
                      dragPointerId.current = e.pointerId;
                      dragStartX.current = e.clientX;
                      draggingTabRef.current = item;
                      dragOverTabRef.current = item;
                      setDraggingTab(item);
                      setDragOverTab(item);
                      setDragOffsetX(0);
                    }}
                    onPointerMove={(e) => {
                      if (dragPointerId.current !== e.pointerId || !draggingTabRef.current) return;
                      setDragOffsetX(e.clientX - dragStartX.current);
                      const hit = findHitNavTab(e.clientX);
                      if (hit && hit !== dragOverTabRef.current) {
                        dragOverTabRef.current = hit;
                        setDragOverTab(hit);
                      }
                    }}
                    onPointerUp={finishPointerDrag}
                    onPointerCancel={finishPointerDrag}
                  >
                    <div className="nav-order-chip-head">
                      <GripVertical size={13} className="nav-order-grip" />
                      {meta.icon}
                      <span className="nav-order-label">{meta.label}</span>
                    </div>
                    <div className="nav-order-chip-foot">
                      <span className={`nav-order-rank ${idx === 0 ? "is-first" : ""}`}>
                        {idx === 0 ? "#1 默认" : `#${idx + 1}`}
                      </span>
                      <div className="nav-order-arrows">
                        <button
                          type="button"
                          className="btn icon-btn nav-arrow-btn"
                          disabled={idx === 0}
                          onClick={() => moveNavTab(idx, idx - 1)}
                          title="向左移动"
                        >
                          <ArrowLeft size={12} />
                        </button>
                        <button
                          type="button"
                          className="btn icon-btn nav-arrow-btn"
                          disabled={idx === navOrder.length - 1}
                          onClick={() => moveNavTab(idx, idx + 1)}
                          title="向右移动"
                        >
                          <ArrowRight size={12} />
                        </button>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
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
              <div style={{ fontWeight: 500 }}>重启 / 启动后自动还原到默认方案</div>
              <div className="setting-desc">
                电脑重启自启或重新打开程序时，自动切换为上方「默认兜底方案」（远程保护生效或设备离线时跳过）
              </div>
            </div>
            <button
              type="button"
              className={`switch ${settings.restoreDefaultOnStartup ? "on" : ""}`}
              onClick={() => update("restoreDefaultOnStartup", !settings.restoreDefaultOnStartup)}
            >
              <span className="switch-knob" />
            </button>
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
          <span className="section-title">接口与音频诊断</span>
          <div style={{ display: "flex", gap: 6 }}>
            <button
              type="button"
              className="btn compact"
              disabled={diagnosticsRunning}
              onClick={onRunDiagnostics}
            >
              <RefreshCw size={12} className={diagnosticsRunning ? "spin" : ""} />
              {diagnosticsRunning
                ? "检测中..."
                : diagnosticsReport
                ? "重新检测"
                : "开始检测"}
            </button>
          </div>
        </div>
        <div className="settings-group">
          <div
            className="setting-row"
            style={{ flexDirection: "column", alignItems: "stretch", gap: 10 }}
          >
            <div style={{ display: "flex", alignItems: "flex-start", gap: 10 }}>
              <Activity size={15} style={{ marginTop: 2, color: "var(--accent)", flexShrink: 0 }} />
              <div style={{ minWidth: 0, flex: 1 }}>
                <div style={{ fontWeight: 500 }}>USB 接口拓扑与音频格式体检</div>
                <div className="setting-desc">
                  仅在点击检测时读取一次（零后台驻留占用），排查多设备共用非根 USB Hub、多声道带宽敏感、采样率不一致等问题；已预留跨平台接口以兼容后续 macOS。
                </div>
              </div>
            </div>

            {diagnosticsError && <div className="update-error">{diagnosticsError}</div>}

            {diagnosticsReport && (
              <>
                <div className={`diag-summary is-${diagnosticsReport.overallSeverity}`}>
                  <div className="diag-summary-head">
                    {diagnosticsReport.overallSeverity === "warn" ? (
                      <AlertTriangle size={14} />
                    ) : diagnosticsReport.overallSeverity === "ok" ? (
                      <CheckCircle2 size={14} />
                    ) : (
                      <Info size={14} />
                    )}
                    <span className="diag-summary-text">{diagnosticsReport.summary}</span>
                  </div>
                  <div className="diag-summary-meta">
                    <span className="badge muted">
                      {diagnosticsReport.platform === "macos"
                        ? "macOS"
                        : diagnosticsReport.platform === "windows"
                        ? "Windows"
                        : diagnosticsReport.platform}
                    </span>
                    {formatDiagTime(diagnosticsReport.checkedAtMs) && (
                      <span>{formatDiagTime(diagnosticsReport.checkedAtMs)}</span>
                    )}
                  </div>
                </div>

                {diagnosticsReport.tips.length > 0 && (
                  <ul className="diag-tips">
                    {diagnosticsReport.tips.map((tip, i) => (
                      <li key={i}>{tip}</li>
                    ))}
                  </ul>
                )}

                {diagnosticsReport.supported && diagnosticsReport.devices.length > 0 && (
                  <div className="diag-list">
                    {diagnosticsReport.devices.map((dev, i) => {
                      const spec = formatDeviceSpec(dev);
                      return (
                        <div key={`${dev.flow}-${dev.name}-${i}`} className="diag-row">
                          <div className="diag-row-top">
                            <span className="diag-dev-name">{dev.name}</span>
                            <div className="diag-badges">
                              {dev.isDefault && <span className="badge primary">默认</span>}
                              <span className="badge muted">
                                {dev.flow === "render" ? "扬声器" : "麦克风"}
                              </span>
                              <span className="badge muted">{formatBusLabel(dev.busType)}</span>
                            </div>
                          </div>
                          <div className="diag-meta">
                            <span>{formatTopologyText(dev)}</span>
                            {spec && <span> · {spec}</span>}
                          </div>
                          {dev.issues.map((issue, idx) => (
                            <div
                              key={idx}
                              className={`diag-issue is-${dev.issueLevel}`}
                            >
                              {issue}
                            </div>
                          ))}
                        </div>
                      );
                    })}
                  </div>
                )}
              </>
            )}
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
