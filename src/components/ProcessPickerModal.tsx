import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Search, FolderOpen } from "lucide-react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { ProcessInfo } from "../types";

interface ProcessPickerModalProps {
  onPick: (procNameOrPath: string) => void;
  onClose: () => void;
}

export function ProcessPickerModal({ onPick, onClose }: ProcessPickerModalProps) {
  const [procs, setProcs] = useState<ProcessInfo[]>([]);
  const [query, setQuery] = useState("");
  const [onlyWithWindow, setOnlyWithWindow] = useState(true);

  useEffect(() => {
    invoke<ProcessInfo[]>("list_running_processes")
      .then(setProcs)
      .catch(() => setProcs([]));
  }, []);

  const deduped = new Map<string, ProcessInfo>();
  for (const p of procs) {
    if (onlyWithWindow && !p.windowTitle) continue;
    const key = p.name.toLowerCase();
    if (!deduped.has(key)) deduped.set(key, p);
  }

  const q = query.trim().toLowerCase();
  const filtered = Array.from(deduped.values()).filter(
    (p) =>
      !q ||
      p.name.toLowerCase().includes(q) ||
      (p.windowTitle && p.windowTitle.toLowerCase().includes(q))
  );

  const browseExe = async () => {
    const file = await openDialog({
      multiple: false,
      filters: [{ name: "Executable", extensions: ["exe", "app"] }],
    });
    if (typeof file === "string" && file.trim()) {
      const base = file.split(/[\\/]/).pop() ?? file;
      onPick(base);
    }
  };

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal" onClick={(e) => e.stopPropagation()}>
        <div className="modal-header">
          <span>选择监听程序</span>
          <button type="button" className="btn compact" onClick={browseExe}>
            <FolderOpen size={12} />
            浏览文件
          </button>
        </div>
        <div className="modal-body">
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <div style={{ position: "relative", flex: 1 }}>
              <Search
                size={13}
                style={{
                  position: "absolute",
                  left: 10,
                  top: "50%",
                  transform: "translateY(-50%)",
                  color: "var(--text-tertiary)",
                }}
              />
              <input
                className="input"
                style={{ paddingLeft: 30 }}
                placeholder="搜索程序名或窗口标题..."
                value={query}
                onChange={(e) => setQuery(e.target.value)}
              />
            </div>
            <button
              type="button"
              className="btn compact"
              onClick={() => setOnlyWithWindow(!onlyWithWindow)}
            >
              {onlyWithWindow ? "仅显示有窗口" : "显示全部进程"}
            </button>
          </div>

          <div
            className="device-group"
            style={{ maxHeight: 290, overflowY: "auto" }}
          >
            {filtered.length === 0 ? (
              <div style={{ padding: 20, textAlign: "center", color: "var(--text-secondary)" }}>
                未找到匹配进程
              </div>
            ) : (
              filtered.map((p) => (
                <button
                  key={`${p.pid}-${p.name}`}
                  type="button"
                  className="device-row"
                  onClick={() => onPick(p.name)}
                >
                  <div className="device-text">
                    <div className="device-name">
                      {p.windowTitle ? `${p.windowTitle} (${p.name})` : p.name}
                    </div>
                    <div className="device-sub">{p.exePath}</div>
                  </div>
                  <span className="badge">选择</span>
                </button>
              ))
            )}
          </div>
        </div>
        <div className="modal-footer">
          <button type="button" className="btn" onClick={onClose}>
            关闭
          </button>
        </div>
      </div>
    </div>
  );
}
