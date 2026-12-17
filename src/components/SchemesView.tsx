import { useState } from "react";
import { Pencil, Play, Plus, Star, Trash2 } from "lucide-react";
import { AudioDevice, AudioSnapshot, Scheme } from "../types";

interface SchemesViewProps {
  schemes: Scheme[];
  audio: AudioSnapshot;
  activeSchemeId: string;
  activeSourceKind: "scene" | "scheme" | "manual";
  defaultSchemeId: string;
  onActivate: (id: string) => void;
  onSetDefault: (id: string) => void;
  onSaveSchemes: (schemes: Scheme[]) => void;
}

export function findSelectedDevice(
  devices: AudioDevice[],
  id: string | null,
  key: string | null,
  name: string | null
): AudioDevice | undefined {
  if (id) {
    const byId = devices.find((d) => d.id === id);
    if (byId) return byId;
  }
  if (key) {
    const upper = key.toUpperCase();
    if (name) {
      const byKeyName = devices.find(
        (d) =>
          d.hardwareKey &&
          d.hardwareKey.toUpperCase().startsWith(upper) &&
          d.name === name
      );
      if (byKeyName) return byKeyName;
    }
    const byKey =
      devices.find((d) => d.hardwareKey && d.hardwareKey.toUpperCase().startsWith(upper)) ??
      devices.find((d) => d.id === key);
    if (byKey) return byKey;
  }
  return undefined;
}

export function resolveDeviceLabel(
  devices: AudioDevice[],
  id: string | null,
  key: string | null,
  name: string | null
): string {
  if (!id && !key) return "保持当前不变";
  const found = findSelectedDevice(devices, id, key, name);
  if (found) return found.name;
  return `离线设备 (${name || key || id})`;
}

export function SchemesView({
  schemes,
  audio,
  activeSchemeId,
  activeSourceKind,
  defaultSchemeId,
  onActivate,
  onSetDefault,
  onSaveSchemes,
}: SchemesViewProps) {
  const [editing, setEditing] = useState<Scheme | null>(null);
  const [isNew, setIsNew] = useState(false);

  const openCreate = () => {
    const firstOut = audio.speakers[0];
    const firstIn = audio.microphones[0];
    setIsNew(true);
    setEditing({
      id: `scheme-${Date.now()}`,
      name: "",
      isBuiltin: false,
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

  const openEdit = (scheme: Scheme) => {
    setIsNew(false);
    setEditing({ ...scheme });
  };

  const handleSave = () => {
    if (!editing || !editing.name.trim()) return;
    const clean = { ...editing, name: editing.name.trim() };
    const next = isNew
      ? [...schemes, clean]
      : schemes.map((s) => (s.id === clean.id ? clean : s));
    onSaveSchemes(next);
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
          音频方案（预设 3 套，支持自定义扩展与可选自动音量；场景触发时若手动切方案则临时接管）
        </span>
        <button type="button" className="btn primary compact" onClick={openCreate}>
          <Plus size={13} />
          新建方案
        </button>
      </div>

      <div className="card-list">
        {schemes.map((s) => {
          const isCurrent = activeSourceKind === "scheme" && activeSchemeId === s.id;
          const isDefault = defaultSchemeId === s.id;
          return (
            <div key={s.id} className={`card ${isCurrent ? "active" : ""}`}>
              <div className="card-top">
                <div className="card-title-row">
                  <span className="card-title">{s.name}</span>
                  {isCurrent && <span className="badge primary">生效中</span>}
                  {isDefault && <span className="badge green">默认兜底</span>}
                  {s.isBuiltin && <span className="badge muted">内置</span>}
                </div>
                <div className="card-actions">
                  <button
                    type="button"
                    className={`btn compact ${isCurrent ? "" : "primary"}`}
                    onClick={() => onActivate(s.id)}
                  >
                    <Play size={11} />
                    {isCurrent ? "重新应用" : "启用"}
                  </button>
                  {!isDefault && (
                    <button
                      type="button"
                      className="btn compact"
                      onClick={() => onSetDefault(s.id)}
                      title="场景退出后将还原为此默认方案"
                    >
                      <Star size={11} />
                      设为默认
                    </button>
                  )}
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
                    disabled={schemes.length <= 1}
                    onClick={() => onSaveSchemes(schemes.filter((x) => x.id !== s.id))}
                    title="删除"
                  >
                    <Trash2 size={13} />
                  </button>
                </div>
              </div>
              <div className="card-meta">
                <span>
                  扬声器：{resolveDeviceLabel(audio.speakers, s.outputId, s.outputKey, s.outputName)}
                  {s.outputVolume !== null ? ` (${s.outputVolume}%)` : ""}
                </span>
                <span>
                  麦克风：{resolveDeviceLabel(audio.microphones, s.inputId, s.inputKey, s.inputName)}
                  {s.inputVolume !== null ? ` (${s.inputVolume}%)` : ""}
                </span>
                <span>通讯角色：{s.syncCommRole ? "同步切换" : "仅默认多媒体"}</span>
              </div>
            </div>
          );
        })}
      </div>

      {editing && (
        <div className="modal-backdrop" onClick={() => setEditing(null)}>
          <div className="modal" onClick={(e) => e.stopPropagation()}>
            <div className="modal-header">
              <span>{isNew ? "新建方案" : "编辑方案"}</span>
              <button type="button" className="btn compact" onClick={() => setEditing(null)}>
                取消
              </button>
            </div>
            <div className="modal-body">
              <div>
                <label className="field-label">方案名称</label>
                <input
                  className="input"
                  value={editing.name}
                  placeholder="例如：深夜低音模式"
                  onChange={(e) => setEditing({ ...editing, name: e.target.value })}
                />
              </div>

              <div>
                <label className="field-label">扬声器（输出）</label>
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
                    切换后预设扬声器音量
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
                <label className="field-label">麦克风（输入）</label>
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
                    切换后预设麦克风音量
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
                  <div className="setting-desc">开启后语音通话设备也会随该方案一并切换</div>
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
                disabled={!editing.name.trim()}
                onClick={handleSave}
              >
                保存方案
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
