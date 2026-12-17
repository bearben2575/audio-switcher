import { useState } from "react";
import { ArrowDown, ArrowUp, Pencil, Plus, RotateCcw, Trash2 } from "lucide-react";
import {
  AudioSnapshot,
  EffectiveStatus,
  SceneRule,
  SceneTriggerMode,
} from "../types";
import { resolveDeviceLabel } from "./SchemesView";
import { ProcessPickerModal } from "./ProcessPickerModal";

interface ScenesViewProps {
  scenes: SceneRule[];
  audio: AudioSnapshot;
  status: EffectiveStatus;
  onSaveScenes: (scenes: SceneRule[]) => void;
  onSwitchToSceneMode: () => void;
}

export function ScenesView({
  scenes,
  audio,
  status,
  onSaveScenes,
  onSwitchToSceneMode,
}: ScenesViewProps) {
  const [editing, setEditing] = useState<SceneRule | null>(null);
  const [isNew, setIsNew] = useState(false);
  const [procInput, setProcInput] = useState("");
  const [showPicker, setShowPicker] = useState(false);

  const sorted = [...scenes].sort((a, b) => b.priority - a.priority);

  const openCreate = () => {
    const maxPrio = sorted.length > 0 ? sorted[0].priority + 10 : 100;
    setIsNew(true);
    setProcInput("");
    setEditing({
      id: `scene-${Date.now()}`,
      name: "",
      enabled: true,
      priority: maxPrio,
      triggerMode: "foregroundWindow",
      processNames: [],
      outputKey: audio.speakers[0]?.hardwareKey || audio.speakers[0]?.id || null,
      inputKey: audio.microphones[0]?.hardwareKey || audio.microphones[0]?.id || null,
      syncCommRole: true,
    });
  };

  const openEdit = (scene: SceneRule) => {
    setIsNew(false);
    setProcInput("");
    setEditing({ ...scene, processNames: [...scene.processNames] });
  };

  const normalizeOrderAndSave = (ordered: SceneRule[]) => {
    const count = ordered.length;
    const reindexed = ordered.map((s, idx) => ({
      ...s,
      priority: (count - idx) * 10,
    }));
    onSaveScenes(reindexed);
  };

  const moveScene = (index: number, delta: -1 | 1) => {
    const target = index + delta;
    if (target < 0 || target >= sorted.length) return;
    const copy = [...sorted];
    const [item] = copy.splice(index, 1);
    copy.splice(target, 0, item);
    normalizeOrderAndSave(copy);
  };

  const toggleEnabled = (id: string) => {
    onSaveScenes(
      scenes.map((s) => (s.id === id ? { ...s, enabled: !s.enabled } : s))
    );
  };

  const addProcessToken = (raw: string) => {
    if (!editing) return;
    const token = raw.trim();
    if (!token) return;
    if (!editing.processNames.some((p) => p.toLowerCase() === token.toLowerCase())) {
      setEditing({ ...editing, processNames: [...editing.processNames, token] });
    }
    setProcInput("");
  };

  const handleSave = () => {
    if (!editing || !editing.name.trim()) return;
    const clean = { ...editing, name: editing.name.trim() };
    const next = isNew
      ? [clean, ...sorted]
      : sorted.map((s) => (s.id === clean.id ? clean : s));
    normalizeOrderAndSave(next);
    setEditing(null);
  };

  return (
    <div>
      <div className="section-header" style={{ marginBottom: 12 }}>
        <span className="section-title">
          场景模式（越靠前优先级越高；默认仅窗口位于前台时生效，退出后还原默认方案）
        </span>
        <div style={{ display: "flex", gap: 6 }}>
          {status.mode.kind === "manualOverride" && (
            <button type="button" className="btn compact" onClick={onSwitchToSceneMode}>
              <RotateCcw size={12} />
              切回场景模式
            </button>
          )}
          <button type="button" className="btn primary compact" onClick={openCreate}>
            <Plus size={13} />
            新建场景
          </button>
        </div>
      </div>

      {sorted.length === 0 ? (
        <div className="empty-state">
          <div style={{ fontWeight: 600, marginBottom: 6 }}>还没有配置任何场景规则</div>
          <div style={{ fontSize: 12.5, marginBottom: 12 }}>
            添加游戏或语音软件后，程序进入前台时会自动切换到预设耳机/音响，退出后自动还原。
          </div>
          <button type="button" className="btn primary" onClick={openCreate}>
            <Plus size={13} />
            添加第一个场景
          </button>
        </div>
      ) : (
        <div className="card-list">
          {sorted.map((s, idx) => {
            const isWinning =
              status.activeSourceKind === "scene" && status.activeSourceId === s.id;
            const isMatched = status.matchedSceneIds.includes(s.id);
            return (
              <div key={s.id} className={`card ${isWinning ? "active" : ""}`}>
                <div className="card-top">
                  <div className="card-title-row">
                    <span className="rank-badge">#{idx + 1}</span>
                    <span className="card-title">{s.name}</span>
                    {isWinning && <span className="badge green">正在生效</span>}
                    {!isWinning && isMatched && (
                      <span className="badge">已触发（被高优或手动覆盖）</span>
                    )}
                    <span className="badge muted">
                      {s.triggerMode === "foregroundWindow" ? "仅前台窗口" : "后台运行即生效"}
                    </span>
                  </div>

                  <div className="card-actions">
                    <button
                      type="button"
                      className="btn icon-btn"
                      disabled={idx === 0}
                      onClick={() => moveScene(idx, -1)}
                      title="提高优先级"
                    >
                      <ArrowUp size={13} />
                    </button>
                    <button
                      type="button"
                      className="btn icon-btn"
                      disabled={idx === sorted.length - 1}
                      onClick={() => moveScene(idx, 1)}
                      title="降低优先级"
                    >
                      <ArrowDown size={13} />
                    </button>
                    <button
                      type="button"
                      className={`switch ${s.enabled ? "on" : ""}`}
                      onClick={() => toggleEnabled(s.id)}
                      title={s.enabled ? "点击停用" : "点击启用"}
                    >
                      <span className="switch-knob" />
                    </button>
                    <button
                      type="button"
                      className="btn icon-btn"
                      onClick={() => openEdit(s)}
                      title="编辑"
                    >
                      <Pencil size={13} />
                    </button>
                    <button
                      type="button"
                      className="btn icon-btn danger"
                      onClick={() =>
                        normalizeOrderAndSave(sorted.filter((item) => item.id !== s.id))
                      }
                      title="删除"
                    >
                      <Trash2 size={13} />
                    </button>
                  </div>
                </div>

                <div className="card-meta">
                  <span>
                    监听进程：
                    {s.processNames.length > 0 ? s.processNames.join(", ") : "未设置"}
                  </span>
                  <span>扬声器：{resolveDeviceLabel(audio.speakers, s.outputKey)}</span>
                  <span>麦克风：{resolveDeviceLabel(audio.microphones, s.inputKey)}</span>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {editing && (
        <div className="modal-backdrop" onClick={() => setEditing(null)}>
          <div className="modal" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <span>{isNew ? "新建场景规则" : "编辑场景规则"}</span>
              <button type="button" className="btn compact" onClick={() => setEditing(null)}>
                取消
              </button>
            </div>

            <div className="modal-body">
              <div>
                <label className="field-label">场景名称</label>
                <input
                  className="input"
                  value={editing.name}
                  placeholder="例如：FPS 游戏模式 / 腾讯会议"
                  onChange={(e) => setEditing({ ...editing, name: e.target.value })}
                />
              </div>

              <div>
                <label className="field-label">触发条件</label>
                <div className="segmented" style={{ width: "100%" }}>
                  {(
                    [
                      ["foregroundWindow", "仅窗口位于前台时生效（默认）"],
                      ["processRunning", "进程在后台运行即生效"],
                    ] as [SceneTriggerMode, string][]
                  ).map(([val, label]) => (
                    <button
                      key={val}
                      type="button"
                      style={{ flex: 1, justifyContent: "center" }}
                      className={`segmented-btn ${editing.triggerMode === val ? "active" : ""}`}
                      onClick={() => setEditing({ ...editing, triggerMode: val })}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              <div>
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <label className="field-label" style={{ marginBottom: 0 }}>
                    监听进程名（如 cs2.exe）
                  </label>
                  <button
                    type="button"
                    className="btn compact"
                    onClick={() => setShowPicker(true)}
                  >
                    从运行中程序选择
                  </button>
                </div>
                <div style={{ display: "flex", gap: 6, marginTop: 6 }}>
                  <input
                    className="input"
                    value={procInput}
                    placeholder="输入进程名后回车添加，如 notepad.exe"
                    onChange={(e) => setProcInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        addProcessToken(procInput);
                      }
                    }}
                  />
                  <button
                    type="button"
                    className="btn"
                    onClick={() => addProcessToken(procInput)}
                  >
                    添加
                  </button>
                </div>
                {editing.processNames.length > 0 && (
                  <div className="chip-list">
                    {editing.processNames.map((p) => (
                      <span key={p} className="chip">
                        {p}
                        <button
                          type="button"
                          className="chip-remove"
                          onClick={() =>
                            setEditing({
                              ...editing,
                              processNames: editing.processNames.filter((x) => x !== p),
                            })
                          }
                        >
                          ×
                        </button>
                      </span>
                    ))}
                  </div>
                )}
              </div>

              <div>
                <label className="field-label">切换扬声器（输出）</label>
                <select
                  className="select"
                  value={editing.outputKey ?? ""}
                  onChange={(e) =>
                    setEditing({ ...editing, outputKey: e.target.value || null })
                  }
                >
                  <option value="">保持当前扬声器不变</option>
                  {audio.speakers.map((d) => (
                    <option key={d.id} value={d.hardwareKey || d.id}>
                      {d.name}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <label className="field-label">切换麦克风（输入）</label>
                <select
                  className="select"
                  value={editing.inputKey ?? ""}
                  onChange={(e) =>
                    setEditing({ ...editing, inputKey: e.target.value || null })
                  }
                >
                  <option value="">保持当前麦克风不变</option>
                  {audio.microphones.map((d) => (
                    <option key={d.id} value={d.hardwareKey || d.id}>
                      {d.name}
                    </option>
                  ))}
                </select>
              </div>

              <div className="setting-row" style={{ padding: "8px 0 0", borderBottom: "none" }}>
                <div>
                  <div style={{ fontWeight: 500 }}>同步切换默认通讯设备</div>
                  <div className="setting-desc">开启后语音通话设备随场景一起切换</div>
                </div>
                <button
                  type="button"
                  className={`switch ${editing.syncCommRole ? "on" : ""}`}
                  onClick={() =>
                    setEditing({ ...editing, syncCommRole: !editing.syncCommRole })
                  }
                >
                  <span className="switch-knob" />
                </button>
              </div>
            </div>

            <div className="modal-footer">
              <button type="button" className="btn" onClick={() => setEditing(null)}>
                取消
              </button>
              <button
                type="button"
                className="btn primary"
                disabled={!editing.name.trim() || editing.processNames.length === 0}
                onClick={handleSave}
              >
                保存场景
              </button>
            </div>
          </div>
        </div>
      )}

      {showPicker && (
        <ProcessPickerModal
          onPick={(name) => {
            addProcessToken(name);
            setShowPicker(false);
          }}
          onClose={() => setShowPicker(false)}
        />
      )}
    </div>
  );
}
