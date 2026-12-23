import { useEffect, useRef, useState } from "react";
import {
  Check,
  Cpu,
  Layers,
  Mic,
  MicOff,
  Settings,
  ShieldCheck,
  Sliders,
  Speaker,
  Volume2,
  Zap,
} from "lucide-react";
import { StageAccent } from "./ThreeSoundStage";

type MockTab = "devices" | "schemes" | "scenes";

interface HeroAppMockupProps {
  releaseTag: string;
  accentMode: StageAccent;
  activeSpeakerId: string;
  onSelectSpeaker: (id: string) => void;
  gameActive: boolean;
  meetingActive: boolean;
  onToggleGame: () => void;
  onToggleMeeting: () => void;
}

const MOCK_SPEAKERS = [
  { id: "spk", name: "G1500", sub: "HECATE G1500 BAR", vol: 42 },
  { id: "hs", name: "G5Plus", sub: "2- HECATE G5 Plus", vol: 28 },
  { id: "rtk", name: "Realtek Digital", sub: "Optical Output", vol: 100 },
];

export function HeroAppMockup({
  releaseTag,
  accentMode,
  activeSpeakerId,
  onSelectSpeaker,
  gameActive,
  meetingActive,
  onToggleGame,
  onToggleMeeting,
}: HeroAppMockupProps) {
  const stageRef = useRef<HTMLDivElement | null>(null);
  const frameRef = useRef<HTMLDivElement | null>(null);
  const [tab, setTab] = useState<MockTab>("devices");
  const [micMuted, setMicMuted] = useState(false);

  // Smooth interactive 3D tilt following cursor
  useEffect(() => {
    const stage = stageRef.current;
    const frame = frameRef.current;
    if (!stage || !frame) return;

    let targetRx = 5;
    let targetRy = -11;
    let curRx = 5;
    let curRy = -11;
    let sheenX = 68;
    let sheenY = 26;
    let rafId = 0;

    const tick = () => {
      rafId = requestAnimationFrame(tick);
      if (window.innerWidth < 960) {
        frame.style.transform = "";
        return;
      }
      curRx += (targetRx - curRx) * 0.08;
      curRy += (targetRy - curRy) * 0.08;
      frame.style.transform = `perspective(1200px) rotateX(${curRx.toFixed(2)}deg) rotateY(${curRy.toFixed(2)}deg)`;
      frame.style.setProperty("--sheen-x", `${sheenX.toFixed(1)}%`);
      frame.style.setProperty("--sheen-y", `${sheenY.toFixed(1)}%`);
    };

    const onMove = (e: PointerEvent) => {
      const rect = stage.getBoundingClientRect();
      const nx = Math.max(-1, Math.min(1, ((e.clientX - rect.left) / Math.max(1, rect.width) - 0.5) * 2));
      const ny = Math.max(-1, Math.min(1, ((e.clientY - rect.top) / Math.max(1, rect.height) - 0.5) * 2));
      targetRy = -10 + nx * 9;
      targetRx = 4 - ny * 7;
      sheenX = 50 + nx * 38;
      sheenY = 50 + ny * 34;
    };

    const onLeave = () => {
      targetRx = 5;
      targetRy = -11;
      sheenX = 68;
      sheenY = 26;
    };

    tick();
    stage.addEventListener("pointermove", onMove);
    stage.addEventListener("pointerleave", onLeave);
    return () => {
      cancelAnimationFrame(rafId);
      stage.removeEventListener("pointermove", onMove);
      stage.removeEventListener("pointerleave", onLeave);
    };
  }, []);

  const orderedSpeakers = [...MOCK_SPEAKERS].sort((a, b) =>
    a.id === activeSpeakerId ? -1 : b.id === activeSpeakerId ? 1 : 0
  );

  const statusText =
    accentMode === "override"
      ? "方案接管 · 日常音响"
      : accentMode === "scene"
      ? `场景生效 · ${meetingActive ? "会议" : "游戏"}`
      : activeSpeakerId === "hs"
      ? "当前方案 · 沉浸耳机"
      : activeSpeakerId === "rtk"
      ? "手动设备 · Realtek"
      : "默认方案 · 日常音响";

  return (
    <div ref={stageRef} className="hero-mockup-stage">
      <div className="mockup-glow-halo" aria-hidden="true" />

      <div ref={frameRef} className="mockup-window">
        <div className="mockup-sheen" aria-hidden="true" />

        {/* Window Titlebar */}
        <div className="mockup-titlebar">
          <div className="mockup-app-id">
            <span className="mockup-app-icon">
              <Volume2 size={11} />
            </span>
            <span>Audio Switcher</span>
          </div>
          <div className="mockup-win-dots" aria-hidden="true">
            <span />
            <span />
            <span />
          </div>
        </div>

        {/* App Topbar matching real Audio Switcher chrome */}
        <div className="mockup-topbar">
          <div className={`mockup-status-pill ${accentMode}`}>
            <span className="mockup-dot" />
            <span>{statusText}</span>
          </div>

          <div className="mockup-segmented" role="tablist" aria-label="界面预览切换">
            <button
              type="button"
              className={`mockup-seg-btn ${tab === "devices" ? "active" : ""}`}
              onClick={() => setTab("devices")}
            >
              <Speaker size={11} />
              设备
            </button>
            <button
              type="button"
              className={`mockup-seg-btn ${tab === "schemes" ? "active" : ""}`}
              onClick={() => setTab("schemes")}
            >
              <Sliders size={11} />
              方案
            </button>
            <button
              type="button"
              className={`mockup-seg-btn ${tab === "scenes" ? "active" : ""}`}
              onClick={() => setTab("scenes")}
            >
              <Layers size={11} />
              场景
            </button>
            <span className="mockup-seg-btn is-muted" aria-hidden="true">
              <Settings size={11} />
              <span className="mockup-update-dot" />
            </span>
          </div>
        </div>

        {/* Window Body */}
        <div className="mockup-body">
          {tab === "devices" && (
            <>
              <div className="mockup-section-label">
                <Volume2 size={11} />
                <span>扬声器（输出）· 当前设备置顶</span>
              </div>
              <div className="mockup-list">
                {orderedSpeakers.map((dev, i) => {
                  const active = dev.id === activeSpeakerId;
                  return (
                    <button
                      key={dev.id}
                      type="button"
                      className={`mockup-row ${active ? "active" : ""}`}
                      onClick={() => onSelectSpeaker(dev.id)}
                    >
                      <div className="mockup-row-left">
                        <span className="mockup-row-icon">
                          <Volume2 size={12} />
                        </span>
                        <div className="mockup-row-text">
                          <span className="mockup-row-name">{dev.name}</span>
                          <span className="mockup-row-sub">{dev.sub}</span>
                        </div>
                      </div>
                      <div className="mockup-row-right">
                        <div className="mockup-vol-bar">
                          <div className="mockup-vol-fill" style={{ width: `${dev.vol}%` }} />
                        </div>
                        {active && i === 0 ? (
                          <span className="mockup-badge-active">
                            <Check size={10} strokeWidth={3} />
                            当前使用
                          </span>
                        ) : (
                          <span className="mockup-badge-idle">切换</span>
                        )}
                      </div>
                    </button>
                  );
                })}
              </div>

              <div className="mockup-section-label" style={{ marginTop: 12 }}>
                {micMuted ? <MicOff size={11} /> : <Mic size={11} />}
                <span>麦克风（输入）</span>
              </div>
              <div className="mockup-row active">
                <div className="mockup-row-left">
                  <span className="mockup-row-icon">
                    {micMuted ? <MicOff size={12} /> : <Mic size={12} />}
                  </span>
                  <div className="mockup-row-text">
                    <span className="mockup-row-name">
                      {activeSpeakerId === "hs" ? "InG5Plus" : "InG1500"}
                    </span>
                    <span className="mockup-row-sub">
                      {activeSpeakerId === "hs" ? "HECATE G5 Plus Mic" : "HECATE G1500 Mic"}
                    </span>
                  </div>
                </div>
                <button
                  type="button"
                  className={`mockup-mute-btn ${micMuted ? "muted" : ""}`}
                  onClick={() => setMicMuted((m) => !m)}
                >
                  {micMuted ? <MicOff size={10} /> : <Mic size={10} />}
                  {micMuted ? "已静音" : "静音"}
                </button>
              </div>
            </>
          )}

          {tab === "schemes" && (
            <div className="mockup-list">
              <div className="mockup-section-label">
                <Sliders size={11} />
                <span>预设方案 · 一键切换设备与音量</span>
              </div>
              <button
                type="button"
                className={`mockup-row ${activeSpeakerId === "spk" ? "active" : ""}`}
                onClick={() => onSelectSpeaker("spk")}
              >
                <div className="mockup-row-text">
                  <span className="mockup-row-name">日常音响</span>
                  <span className="mockup-row-sub">G1500 · InG1500 · 默认兜底</span>
                </div>
                <span className={activeSpeakerId === "spk" ? "mockup-badge-active" : "mockup-badge-idle"}>
                  {activeSpeakerId === "spk" ? "生效中" : "启用"}
                </span>
              </button>
              <button
                type="button"
                className={`mockup-row ${activeSpeakerId === "hs" ? "active" : ""}`}
                onClick={() => onSelectSpeaker("hs")}
              >
                <div className="mockup-row-text">
                  <span className="mockup-row-name">沉浸耳机</span>
                  <span className="mockup-row-sub">G5Plus · InG5Plus · 音量 28%</span>
                </div>
                <span className={activeSpeakerId === "hs" ? "mockup-badge-active" : "mockup-badge-idle"}>
                  {activeSpeakerId === "hs" ? "生效中" : "启用"}
                </span>
              </button>
              <button
                type="button"
                className={`mockup-row ${activeSpeakerId === "rtk" ? "active" : ""}`}
                onClick={() => onSelectSpeaker("rtk")}
              >
                <div className="mockup-row-text">
                  <span className="mockup-row-name">语音沟通</span>
                  <span className="mockup-row-sub">光纤输出 · 通讯角色同步</span>
                </div>
                <span className={activeSpeakerId === "rtk" ? "mockup-badge-active" : "mockup-badge-idle"}>
                  {activeSpeakerId === "rtk" ? "生效中" : "启用"}
                </span>
              </button>
            </div>
          )}

          {tab === "scenes" && (
            <div className="mockup-list">
              <div className="mockup-section-label">
                <Layers size={11} />
                <span>前台进程自动仲裁（点击模拟触发）</span>
              </div>
              <button
                type="button"
                className={`mockup-row ${meetingActive ? "active is-scene-row" : ""}`}
                onClick={onToggleMeeting}
              >
                <div className="mockup-row-text">
                  <span className="mockup-row-name">#1 会议模式 · TencentMeeting.exe</span>
                  <span className="mockup-row-sub">高优先级 · 自动切到降噪耳机与麦克风</span>
                </div>
                <span className={meetingActive ? "mockup-badge-scene" : "mockup-badge-idle"}>
                  {meetingActive ? "生效中" : "模拟"}
                </span>
              </button>
              <button
                type="button"
                className={`mockup-row ${gameActive ? "active is-scene-row" : ""}`}
                onClick={onToggleGame}
              >
                <div className="mockup-row-text">
                  <span className="mockup-row-name">#2 游戏模式 · CS2.exe</span>
                  <span className="mockup-row-sub">仅前台激活 · 离开延迟 5s 还原</span>
                </div>
                <span className={gameActive ? "mockup-badge-scene" : "mockup-badge-idle"}>
                  {gameActive ? "前台" : "模拟"}
                </span>
              </button>
            </div>
          )}
        </div>
      </div>

      {/* Floating Glass Satellite Badges giving genuine 3D parallax depth */}
      <div className="mockup-float float-top-right">
        <span className="float-dot-green" />
        <div>
          <div className="float-val">4.08 MB</div>
          <div className="float-lbl">纯 Rust 托盘内存</div>
        </div>
      </div>

      <div className="mockup-float float-bottom-left">
        <ShieldCheck size={15} className="float-icon-blue" />
        <div>
          <div className="float-val">SHA-256 自动校验</div>
          <div className="float-lbl">{releaseTag} 应用内一键更新</div>
        </div>
      </div>

      <div className="mockup-float float-bottom-right">
        <Zap size={13} className="float-icon-amber" />
        <span className="float-inline-text">COM &lt; 5 ms</span>
      </div>

      <div className="mockup-float float-top-left">
        <Cpu size={13} className="float-icon-green" />
        <span className="float-inline-text">待机 0.00% CPU</span>
      </div>
    </div>
  );
}
