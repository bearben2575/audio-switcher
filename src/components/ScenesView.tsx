import { useState } from "react";
import { ArrowDown, ArrowUp, Pencil, Plus, RotateCcw, Trash2 } from "lucide-react";
import {
  AudioSnapshot,
  EffectiveStatus,
  SceneRule,
  SceneTriggerMode,
} from "../types";
import { findSelectedDevice, resolveDeviceLabel } from "./SchemesView";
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
  const [titleInput, setTitleInput] = useState("");
  const [showPicker, setShowPicker] = useState(false);

  const sorted = [...scenes].sort((a, b) => b.priority - a.priority);

  const openCreate = () => {
    const maxPrio = sorted.length > 0 ? sorted[0].priority + 10 : 100;
    const firstOut = audio.speakers[0];
    const firstIn = audio.microphones[0];
    setIsNew(true);
    setProcInput("");
    setTitleInput("");
    setEditing({
      id: `scene-${Date.now()}`,
      name: "",
      enabled: true,
      priority: maxPrio,
      triggerMode: "foregroundWindow",
      processNames: [],
      windowTitleKeywords: [],
      leaveDelaySecs: 0,
      outputId: firstOut?.id ?? null,
      outputKey: firstOut?.hardwareKey || firstOut?.id || null,
      outputName: firstOut?.name ?? null,
      inputId: firstIn?.id ?? null,
      inputKey: firstIn?.hardwareKey || firstIn?.id || null,
      inputName: firstIn?.name ?? null,
      syncCommRole: true,
      outputVolume: null,
      inputVolume: null,
    });
  };

  const openEdit = (scene: SceneRule) => {
    setIsNew(false);
    setProcInput("");
    setTitleInput("");
    setEditing({
      ...scene,
      processNames: [...scene.processNames],
      windowTitleKeywords: [...(scene.windowTitleKeywords ?? [])],
    });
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

  const addTitleKeyword = (raw: string) => {
    if (!editing) return;
    const kw = raw.trim();
    if (!kw) return;
    if (!editing.windowTitleKeywords.some((k) => k.toLowerCase() === kw.toLowerCase())) {
      setEditing({
        ...editing,
        windowTitleKeywords: [...editing.windowTitleKeywords, kw],
      });
    }
    setTitleInput("");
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

  const selectedOutId = editing
    ? findSelectedDevice(audio.speakers, editing.outputId, editing.outputKey, editing.outputName)?.id ??
      ""
    : "";
  const selectedInId = editing
    ? findSelectedDevice(audio.microphones, editing.inputId, editing.inputKey, editing.inputName)?.id ??
      ""
    : "";

  return (
    <div>
      <div className="section-header" style={{ marginBottom: 12 }}>
        <span className="section-title">
          场景模式（越靠前优先级越高；默认仅前台窗口生效，支持标题过滤与延迟还原）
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
            添加游戏、会议或播放器后，切入前台会自动切换到预设耳机/音响并可选设置音量，退出后自动还原。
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
                      {s.triggerMode === "foregroundWindow"
                        ? s.leaveDelaySecs > 0
                          ? `仅前台 (延迟${s.leaveDelaySecs}s)`
                          : "仅前台窗口"
                        : "后台运行即生效"}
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
                  {s.windowTitleKeywords && s.windowTitleKeywords.length > 0 && (
                    <span>标题包含：{s.windowTitleKeywords.join(" / ")}</span>
                  )}
                  <span>
                    扬声器：{resolveDeviceLabel(audio.speakers, s.outputId, s.outputKey, s.outputName)}
                    {s.outputVolume !== null ? ` (${s.outputVolume}%)` : ""}
                  </span>
                  <span>
                    麦克风：{resolveDeviceLabel(audio.microphones, s.inputId, s.inputKey, s.inputName)}
                    {s.inputVolume !== null ? ` (${s.inputVolume}%)` : ""}
                  </span>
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
                  placeholder="例如：FPS 游戏模式 / 网页看剧"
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

              {editing.triggerMode === "foregroundWindow" && (
                <div>
                  <label className="field-label">离开前台延迟还原（防切出去回消息误恢复）</label>
                  <select
                    className="select"
                    value={editing.leaveDelaySecs}
                    onChange={(e) =>
                      setEditing({ ...editing, leaveDelaySecs: Number(e.target.value) })
                    }
                  >
                    <option value={0}>立即还原（0 秒）</option>
                    <option value={3}>延迟 3 秒还原</option>
                    <option value={5}>延迟 5 秒还原</option>
                    <option value={10}>延迟 10 秒还原</option>
                    <option value={30}>延迟 30 秒还原</option>
                  </select>
                </div>
              )}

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
                <label className="field-label">
                  窗口标题关键字过滤（可选，留空匹配该程序全部窗口）
                </label>
                <div style={{ display: "flex", gap: 6 }}>
                  <input
                    className="input"
                    value={titleInput}
                    placeholder="例如：哔哩哔哩、腾讯会议"
                    onChange={(e) => setTitleInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        addTitleKeyword(titleInput);
                      }
                    }}
                  />
                  <button
                    type="button"
                    className="btn"
                    onClick={() => addTitleKeyword(titleInput)}
                  >
                    添加
                  </button>
                </div>
                {editing.windowTitleKeywords.length > 0 && (
                  <div className="chip-list">
                    {editing.windowTitleKeywords.map((kw) => (
                      <span key={kw} className="chip">
                        {kw}
                        <button
                          type="button"
                          className="chip-remove"
                          onClick={() =>
                            setEditing({
                              ...editing,
                              windowTitleKeywords: editing.windowTitleKeywords.filter(
                                (x) => x !== kw
                              ),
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
                  value={selectedOutId}
                  onChange={(e) => {
                    const dev = audio.speakers.find((d) => d.id === e.target.value);
                    setEditing({
                      ...editing,
                      outputId: dev?.id ?? null,
                      outputKey: dev ? dev.hardwareKey || dev.id : null,
                      outputName: dev?.name ?? null,
                    });
                  }}
                >
                  <option value="">保持当前扬声器不变</option>
                  {audio.speakers.map((d) => (
                    <option key={d.id} value={d.id}>
                      {d.name}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <div className="setting-row" style={{ padding: 0, borderBottom: "none" }}>
                  <label className="field-label" style={{ marginBottom: 0 }}>
                    进入场景时预设扬声器音量
                  </label>
                  <button
                    type="button"
                    className={`switch ${editing.outputVolume !== null ? "on" : ""}`}
                    onClick={() =>
                      setEditing({
                        ...editing,
                        outputVolume:
                          editing.outputVolume === null
                            ? audio.speakers.find((d) => d.id === selectedOutId)?.volumePercent ?? 40
                            : null,
                      })
                    }
                  >
                    <span className="switch-knob" />
                  </button>
                </div>
                {editing.outputVolume !== null && (
                  <div className="vol-inline" style={{ marginTop: 8 }}>
                    <input
                      type="range"
                      min={0}
                      max={100}
                      value={editing.outputVolume}
                      style={{ flex: 1 }}
                      onChange={(e) =>
                        setEditing({ ...editing, outputVolume: Number(e.target.value) })
                      }
                    />
                    <span className="vol-num">{editing.outputVolume}%</span>
                  </div>
                )}
              </div>

              <div>
                <label className="field-label">切换麦克风（输入）</label>
                <select
                  className="select"
                  value={selectedInId}
                  onChange={(e) => {
                    const dev = audio.microphones.find((d) => d.id === e.target.value);
                    setEditing({
                      ...editing,
                      inputId: dev?.id ?? null,
                      inputKey: dev ? dev.hardwareKey || dev.id : null,
                      inputName: dev?.name ?? null,
                    });
                  }}
                >
                  <option value="">保持当前麦克风不变</option>
                  {audio.microphones.map((d) => (
                    <option key={d.id} value={d.id}>
                      {d.name}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <div className="setting-row" style={{ padding: 0, borderBottom: "none" }}>
                  <label className="field-label" style={{ marginBottom: 0 }}>
                    进入场景时预设麦克风音量
                  </label>
                  <button
                    type="button"
                    className={`switch ${editing.inputVolume !== null ? "on" : ""}`}
                    onClick={() =>
                      setEditing({
                        ...editing,
                        inputVolume:
                          editing.inputVolume === null
                            ? audio.microphones.find((d) => d.id === selectedInId)?.volumePercent ?? 80
                            : null,
                      })
                    }
                  >
                    <span className="switch-knob" />
                  </button>
                </div>
                {editing.inputVolume !== null && (
                  <div className="vol-inline" style={{ marginTop: 8 }}>
                    <input
                      type="range"
                      min={0}
                      max={100}
                      value={editing.inputVolume}
                      style={{ flex: 1 }}
                      onChange={(e) =>
                        setEditing({ ...editing, inputVolume: Number(e.target.value) })
                      }
                    />
                    <span className="vol-num">{editing.inputVolume}%</span>
                  </div>
                )}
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
