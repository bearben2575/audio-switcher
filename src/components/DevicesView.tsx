import { Check, Mic, MicOff, RefreshCw, Volume2 } from "lucide-react";
import { AudioDevice, AudioFlow, AudioSnapshot } from "../types";

interface DevicesViewProps {
  audio: AudioSnapshot;
  onSelectDevice: (flow: AudioFlow, deviceId: string) => void;
  onSetVolume: (deviceId: string, volumePercent: number) => void;
  onToggleMicMute: () => void;
  onRefresh: () => void;
}

function DeviceSection({
  title,
  icon,
  devices,
  flow,
  onSelectDevice,
  onSetVolume,
  onToggleMicMute,
}: {
  title: string;
  icon: React.ReactNode;
  devices: AudioDevice[];
  flow: AudioFlow;
  onSelectDevice: (flow: AudioFlow, deviceId: string) => void;
  onSetVolume: (deviceId: string, volumePercent: number) => void;
  onToggleMicMute: () => void;
}) {
  return (
    <div className="section-block">
      <div className="section-header">
        <span className="section-title">
          {icon}
          {title}（{devices.length}）
        </span>
      </div>
      {devices.length === 0 ? (
        <div className="empty-state">未检测到在线设备</div>
      ) : (
        <div className="device-group">
          {devices.map((dev, index) => (
            <div
              key={dev.id}
              role="button"
              tabIndex={0}
              className={`device-row ${dev.isDefault ? "active" : ""}`}
              onClick={() => onSelectDevice(flow, dev.id)}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onSelectDevice(flow, dev.id);
                }
              }}
            >
              <div className="device-main">
                <div className="device-icon-wrap">
                  {flow === "render" ? (
                    <Volume2 size={16} />
                  ) : dev.isMuted ? (
                    <MicOff size={16} />
                  ) : (
                    <Mic size={16} />
                  )}
                </div>
                <div className="device-text">
                  <div className="device-name">{dev.name}</div>
                  <div className="device-sub">{dev.hardwareKey || "系统默认端点"}</div>
                </div>
              </div>

              <div className="badge-row" onClick={(e) => e.stopPropagation()}>
                {dev.volumePercent !== null && (
                  <div className="vol-inline" title={`音量 ${dev.volumePercent}%`}>
                    <input
                      type="range"
                      min={0}
                      max={100}
                      value={dev.volumePercent}
                      className="vol-slider"
                      onChange={(e) => onSetVolume(dev.id, Number(e.target.value))}
                    />
                    <span className="vol-num">{dev.volumePercent}%</span>
                  </div>
                )}
                {flow === "capture" && dev.isDefault && (
                  <button
                    type="button"
                    className={`btn compact ${dev.isMuted ? "danger" : ""}`}
                    onClick={onToggleMicMute}
                    title={dev.isMuted ? "取消静音" : "静音麦克风"}
                  >
                    {dev.isMuted ? <MicOff size={12} /> : <Mic size={12} />}
                    {dev.isMuted ? "已静音" : "静音"}
                  </button>
                )}
                {dev.isVirtual && <span className="badge muted">虚拟</span>}
                {dev.isCommDefault && !dev.isDefault && (
                  <span className="badge">默认通讯</span>
                )}
                {dev.isDefault && index === 0 && (
                  <span className="badge primary">
                    <Check size={11} strokeWidth={2.8} />
                    当前使用
                  </span>
                )}
              </div>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export function DevicesView({
  audio,
  onSelectDevice,
  onSetVolume,
  onToggleMicMute,
  onRefresh,
}: DevicesViewProps) {
  return (
    <div>
      <div className="section-header" style={{ marginBottom: 12 }}>
        <span className="section-title">系统实时音频端点（当前使用设备自动置顶高亮）</span>
        <button type="button" className="btn compact" onClick={onRefresh}>
          <RefreshCw size={12} />
          刷新设备
        </button>
      </div>

      <DeviceSection
        title="扬声器（输出）"
        icon={<Volume2 size={14} />}
        devices={audio.speakers}
        flow="render"
        onSelectDevice={onSelectDevice}
        onSetVolume={onSetVolume}
        onToggleMicMute={onToggleMicMute}
      />

      <DeviceSection
        title="麦克风（输入）"
        icon={<Mic size={14} />}
        devices={audio.microphones}
        flow="capture"
        onSelectDevice={onSelectDevice}
        onSetVolume={onSetVolume}
        onToggleMicMute={onToggleMicMute}
      />
    </div>
  );
}
