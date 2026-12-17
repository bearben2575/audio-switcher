import { AppSettings, SceneConflictPolicy, Scheme } from "../types";

interface SettingsViewProps {
  settings: AppSettings;
  schemes: Scheme[];
  onSaveSettings: (next: AppSettings) => void;
}

export function SettingsView({ settings, schemes, onSaveSettings }: SettingsViewProps) {
  const update = <K extends keyof AppSettings>(key: K, val: AppSettings[K]) => {
    onSaveSettings({ ...settings, [key]: val });
  };

  return (
    <div>
      <div className="section-block">
        <div className="section-header">
          <span className="section-title">通知与窗口行为</span>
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
              <div style={{ fontWeight: 500 }}>关闭窗口时最小化到系统托盘</div>
              <div className="setting-desc">保持后台进程监听不中断，可从右下角托盘随时打开</div>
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
              <div style={{ fontWeight: 500 }}>开机自动启动</div>
              <div className="setting-desc">登录系统时自动在后台静默开启音频切换监听</div>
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
          <span className="section-title">优先级规则说明</span>
        </div>
        <div className="card">
          <div style={{ fontSize: 12.5, color: "var(--text-secondary)", lineHeight: 1.65 }}>
            1. 平时默认<strong>场景模式高于方案模式</strong>：当场景条件满足时自动切换到场景配置。<br />
            2. 若在场景生效期间你<strong>手动切到某个方案或设备</strong>，该方案会<strong>临时获得最高优先级</strong>，不会被当前场景抢回。<br />
            3. 随时点击顶部或托盘中的<strong>「切回场景模式」</strong>，系统会先校验当前是否有场景满足启动/前台条件，满足即刻恢复，不满足则提醒。
          </div>
        </div>
      </div>
    </div>
  );
}
