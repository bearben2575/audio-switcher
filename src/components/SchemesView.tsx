import { useState } from "react";
import { Plus, Pencil, Trash2, Play, Star } from "lucide-react";
import { AudioDevice, AudioSnapshot, Scheme } from "../types";

interface SchemesViewProps {
  schemes: Scheme[];
  audio: AudioSnapshot;
  activeSchemeId: string;
  activeSourceKind: "scene" | "scheme";
  defaultSchemeId: string;
  onActivate: (id: string) => void;
  onSetDefault: (id: string) => void;
  onSaveSchemes: (schemes: Scheme[]) => void;
}

export function resolveDeviceLabel(devices: AudioDevice[], key: string | null): string {
  if (!key) return "保持当前不变";
  const upper = key.toUpperCase();
  const found =
    devices.find((d) => d.hardwareKey && d.hardwareKey.toUpperCase().startsWith(upper)) ??
    devices.find((d) => d.id === key);
  return found ? found.name : `离线设备 (${key})`;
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
    setIsNew(true);
    setEditing({
      id: `scheme-${Date.now()}`,
      name: "",
      isBuiltin: false,
      outputKey: audio.speakers[0]?.hardwareKey || audio.speakers[0]?.id || null,
      inputKey: audio.microphones[0]?.hardwareKey || audio.microphones[0]?.id || null,
      syncCommRole: true,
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

  const handleDelete = (id: string) => {
    if (schemes.length <= 1) return;
    onSaveSchemes(schemes.filter((s) => s.id !== id));
  };

  return (
    <div>
      <div className="section-header" style={{ marginBottom: 12 }}>
        <span className="section-title">
          音频方案（预设 3 套，支持自定义扩展；场景触发时若手动切方案则临时接管）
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
                    onClick={() => handleDelete(s.id)}
                    title="删除"
                  >
                    <Trash2 size={13} />
                  </button>
                </div>
              </div>
              <div className="card-meta">
                <span>扬声器：{resolveDeviceLabel(audio.speakers, s.outputKey)}</span>
                <span>麦克风：{resolveDeviceLabel(audio.microphones, s.inputKey)}</span>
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
                <label className="field-label">麦克风（输入）</label>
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
