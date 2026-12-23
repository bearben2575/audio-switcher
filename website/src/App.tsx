import { useEffect, useState } from "react";
import {
  Activity,
  Check,
  Cpu,
  Download,
  Github,
  GripVertical,
  Headphones,
  Keyboard,
  Layers,
  Mic,
  Moon,
  Power,
  RefreshCw,
  RotateCcw,
  Shield,
  Sliders,
  Sparkles,
  Sun,
  Volume2,
  Zap,
} from "lucide-react";
import { StageAccent, ThreeSoundStage } from "./components/ThreeSoundStage";
import { HeroAppMockup } from "./components/HeroAppMockup";

interface ReleaseAsset {
  name: string;
  browser_download_url: string;
  size: number;
}

interface ReleaseInfo {
  tag: string;
  htmlUrl: string;
  setupUrl: string;
  portableZipUrl: string;
}

const REPO_URL = "https://github.com/bearben2575/audio-switcher";
const RELEASES_URL = `${REPO_URL}/releases`;

interface DemoDevice {
  id: string;
  name: string;
  hwKey: string;
  vol: number;
}

const INITIAL_SPEAKERS: DemoDevice[] = [
  { id: "spk", name: "G1500 (HECATE G1500 BAR)", hwKey: "USB\\VID_35BB&PID_B001", vol: 42 },
  { id: "hs", name: "G5Plus (2- HECATE G5 Plus)", hwKey: "USB\\VID_2D99&PID_0028", vol: 28 },
  { id: "rtk", name: "Realtek Digital Output", hwKey: "HDAUDIO\\VEN_10EC&DEV_0897", vol: 100 },
];

interface ReleaseNoteItem {
  version: string;
  date: string;
  latest?: boolean;
  summary: string;
  points: string[];
}

const RELEASE_HIGHLIGHTS: ReleaseNoteItem[] = [
  {
    version: "v0.4.0",
    date: "2026-12-21",
    latest: true,
    summary: "交互个性化与开机策略升级",
    points: [
      "右上角「设备 / 方案 / 场景 / 设置」支持 Pointer Events 丝滑拖拽或左右箭头排序并记忆，下次打开默认进入第 1 项。",
      "新增「重启 / 启动后自动还原到默认方案」可选开关，兼容远程保护与设备离线安全回退。",
    ],
  },
  {
    version: "v0.3.0",
    date: "2026-12-21",
    summary: "原生自动检查与一键更新",
    points: [
      "接入 GitHub Releases API 与 SHA256SUMS.txt 强制校验，按需请求用完释放，待机零额外占用。",
      "自动识别安装版（NSIS 向导）与便携版（隐藏脚本覆盖重启），提供更新日志预览与实时进度条。",
    ],
  },
  {
    version: "v0.2.1",
    date: "2026-12-18",
    summary: "重启状态同步与稳定性修复",
    points: [
      "启动与空闲评估优先校验真实默认设备与已保存方案，避免重启或修改设置后误显默认兜底。",
      "补齐无线/USB 外设开机慢枚举同步，修复半指定方案误判问题。",
    ],
  },
  {
    version: "v0.2.0",
    date: "2026-12-17",
    summary: "高阶自动化与安全护栏",
    points: [
      "新增全局快捷键、分场景音量记忆、窗口标题过滤、离开前台延迟还原与远程会话防抢占保护。",
      "支持同硬件 ID 多端点精准消歧与反作弊保护进程 Toolhelp 兜底识别。",
    ],
  },
];

export function App() {
  const [theme, setTheme] = useState<"dark" | "light">(() =>
    window.matchMedia?.("(prefers-color-scheme: light)").matches ? "light" : "dark"
  );
  const [scrollPct, setScrollPct] = useState(0);

  // Interactive preview state coupled to Three.js Soundstage
  const [activeSpeakerId, setActiveSpeakerId] = useState("spk");
  const [speakers, setSpeakers] = useState(INITIAL_SPEAKERS);
  const [gameActive, setGameActive] = useState(false);
  const [meetingActive, setMeetingActive] = useState(false);
  const [manualOverride, setManualOverride] = useState(false);
  const [simNotice, setSimNotice] = useState<string | null>(null);
  const [pulseCount, setPulseCount] = useState(0);

  const [release, setRelease] = useState<ReleaseInfo>({
    tag: "v0.4.0",
    htmlUrl: RELEASES_URL,
    setupUrl: RELEASES_URL,
    portableZipUrl: RELEASES_URL,
  });

  // Sync theme attribute on <html>
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  // Listen to OS Dark/Light changes automatically
  useEffect(() => {
    const mq = window.matchMedia?.("(prefers-color-scheme: dark)");
    if (!mq) return;
    const handler = (e: MediaQueryListEvent) => setTheme(e.matches ? "dark" : "light");
    mq.addEventListener("change", handler);
    return () => mq.removeEventListener("change", handler);
  }, []);

  // Fetch latest GitHub Release links dynamically
  useEffect(() => {
    fetch("https://api.github.com/repos/bearben2575/audio-switcher/releases/latest")
      .then((r) => (r.ok ? r.json() : null))
      .then((data) => {
        if (!data || !data.tag_name) return;
        const assets: ReleaseAsset[] = Array.isArray(data.assets) ? data.assets : [];
        const setup = assets.find((a) => a.name.endsWith("-setup.exe"));
        const zip = assets.find((a) => a.name.endsWith("-portable.zip"));
        setRelease({
          tag: data.tag_name,
          htmlUrl: data.html_url || RELEASES_URL,
          setupUrl: setup?.browser_download_url || data.html_url || RELEASES_URL,
          portableZipUrl: zip?.browser_download_url || data.html_url || RELEASES_URL,
        });
      })
      .catch(() => {});
  }, []);

  // Scroll parallax + IntersectionObserver reveals
  useEffect(() => {
    const revealEls = Array.from(document.querySelectorAll<HTMLElement>(".reveal"));
    const revealVisibleNow = () => {
      const vh = window.innerHeight;
      for (const el of revealEls) {
        if (el.getBoundingClientRect().top < vh * 0.94) {
          el.classList.add("visible");
        }
      }
    };
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting || entry.boundingClientRect.top < window.innerHeight) {
            entry.target.classList.add("visible");
          }
        }
      },
      { threshold: 0.08 }
    );
    revealEls.forEach((el) => observer.observe(el));
    revealVisibleNow();

    const parallaxEls = Array.from(
      document.querySelectorAll<HTMLElement>("[data-parallax]")
    );
    let rafId = 0;
    const updateParallax = () => {
      rafId = 0;
      revealVisibleNow();
      const maxScroll = Math.max(1, document.documentElement.scrollHeight - window.innerHeight);
      setScrollPct((window.scrollY / maxScroll) * 100);

      const isMobile = window.innerWidth < 900;
      const vh = window.innerHeight;
      for (const el of parallaxEls) {
        if (isMobile) {
          el.style.transform = "";
          continue;
        }
        const speed = Number(el.dataset.parallax || "0");
        const rect = el.getBoundingClientRect();
        const centerOffset = rect.top + rect.height / 2 - vh / 2;
        const dy = Math.max(-64, Math.min(64, centerOffset * speed));
        el.style.transform = `translate3d(0, ${dy.toFixed(1)}px, 0)`;
      }
    };

    const onScroll = () => {
      if (!rafId) rafId = requestAnimationFrame(updateParallax);
    };
    updateParallax();
    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", onScroll);

    return () => {
      observer.disconnect();
      if (rafId) cancelAnimationFrame(rafId);
      window.removeEventListener("scroll", onScroll);
      window.removeEventListener("resize", onScroll);
    };
  }, []);

  const bumpPulse = () => setPulseCount((c) => c + 1);

  // Arbiter simulator logic mirroring Rust backend
  const winningScene = meetingActive
    ? "会议场景 (P1)"
    : gameActive
    ? "游戏场景 (P2)"
    : null;
  const effectiveMode: StageAccent =
    manualOverride && (gameActive || meetingActive)
      ? "override"
      : winningScene
      ? "scene"
      : "scheme";

  const sortedSpeakers = [...speakers].sort((a, b) =>
    a.id === activeSpeakerId ? -1 : b.id === activeSpeakerId ? 1 : 0
  );

  const handleSelectSimDevice = (id: string) => {
    setActiveSpeakerId(id);
    setSimNotice(null);
    bumpPulse();
  };

  const handleToggleGame = () => {
    const next = !gameActive;
    setGameActive(next);
    if (!next && !meetingActive) setManualOverride(false);
    setSimNotice(null);
    bumpPulse();
  };

  const handleToggleMeeting = () => {
    const next = !meetingActive;
    setMeetingActive(next);
    if (!next && !gameActive) setManualOverride(false);
    setSimNotice(null);
    bumpPulse();
  };

  const handleManualSchemeOverride = () => {
    setManualOverride(true);
    setActiveSpeakerId("spk");
    setSimNotice("已进入手动方案接管：不会被当前活跃场景抢回");
    bumpPulse();
  };

  const handleSwitchBackToScene = () => {
    if (!gameActive && !meetingActive) {
      setManualOverride(false);
      setSimNotice("校验未通过：当前没有已启动或处于前台的场景");
      return;
    }
    setManualOverride(false);
    setActiveSpeakerId("hs");
    setSimNotice(`校验通过：已恢复「${meetingActive ? "会议场景" : "游戏场景"}」`);
    bumpPulse();
  };

  return (
    <>
      <ThreeSoundStage
        theme={theme}
        accentMode={effectiveMode}
        energyPulse={pulseCount}
      />

      <div className="scroll-rail">
        <div className="scroll-rail-fill" style={{ width: `${scrollPct.toFixed(1)}%` }} />
      </div>

      <div className="site-content">
        <nav className="navbar">
          <div className="navbar-inner">
            <a href="#top" className="brand">
              <span className="brand-mark">
                <Volume2 size={15} />
              </span>
              <span>Audio Switcher</span>
            </a>

            <div className="nav-links">
              <a href="#devices" className="nav-link">
                原生枚举
              </a>
              <a href="#arbiter" className="nav-link">
                方案与场景
              </a>
              <a href="#features" className="nav-link">
                核心特性
              </a>
              <a href="#performance" className="nav-link">
                极低占用
              </a>
              <a href="#changelog" className="nav-link">
                更新动态
              </a>
            </div>

            <div className="nav-actions">
              <button
                type="button"
                className="pill-btn icon-toggle"
                onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
                title={theme === "dark" ? "切换浅色模式" : "切换深色模式"}
              >
                {theme === "dark" ? <Sun size={15} /> : <Moon size={15} />}
              </button>
              <a
                href={REPO_URL}
                target="_blank"
                rel="noreferrer"
                className="pill-btn"
              >
                <Github size={14} />
                GitHub
              </a>
              <a href="#download" className="pill-btn primary">
                <Download size={14} />
                下载 {release.tag}
              </a>
            </div>
          </div>
        </nav>

        {/* HERO */}
        <header id="top" className="hero">
          <div className="hero-copy">
            <div className="hero-eyebrow parallax-layer" data-parallax="-0.05">
              <Sparkles size={13} />
              <span>Tauri v2 · Rust 原生驱动 · {release.tag} 现已发布</span>
            </div>

            <h1 className="hero-title parallax-layer" data-parallax="-0.02">
              多音频外设切换，
              <br />
              <span className="hero-gradient">本该无感而优雅。</span>
            </h1>

            <p className="hero-sub parallax-layer" data-parallax="0.02">
              告别慢如蜗牛的脚本与繁琐的 Windows 声音设置。直连系统 Core Audio 与硬件
              VID/PID，智能仲裁游戏、会议与音箱耳机，托盘后台仅占 4 MB 私有内存。
            </p>

            <div className="hero-cta">
              <a href={release.setupUrl} className="pill-btn primary large">
                <Download size={17} />
                下载 Windows 安装版 ({release.tag})
              </a>
              <a
                href={REPO_URL}
                target="_blank"
                rel="noreferrer"
                className="pill-btn large"
              >
                <Github size={17} />
                查看开源源码
              </a>
            </div>

            <div className="hero-metrics parallax-layer" data-parallax="0.04">
              <div className="metric-chip">
                <div className="metric-val">4.08 MB</div>
                <div className="metric-label">托盘后台私有内存</div>
              </div>
              <div className="metric-chip">
                <div className="metric-val">0.00%</div>
                <div className="metric-label">纯事件驱动待机 CPU</div>
              </div>
              <div className="metric-chip">
                <div className="metric-val">&lt; 5 ms</div>
                <div className="metric-label">原生 COM 切换响应</div>
              </div>
            </div>
          </div>

          <HeroAppMockup
            releaseTag={release.tag}
            accentMode={effectiveMode}
            activeSpeakerId={activeSpeakerId}
            onSelectSpeaker={handleSelectSimDevice}
            gameActive={gameActive}
            meetingActive={meetingActive}
            onToggleGame={handleToggleGame}
            onToggleMeeting={handleToggleMeeting}
          />
        </header>

        {/* CHAPTER 1: Native Enumeration & Highlight */}
        <section id="devices" className="chapter">
          <div className="split-grid">
            <div className="split-copy reveal">
              <div className="eyebrow">Native Core Audio &amp; PnP</div>
              <h2 className="section-heading">
                当前使用设备永远置顶，
                <br />
                换名字、换插口也不丢。
              </h2>
              <p className="section-desc">
                通过 Windows 原生 <code>IMMDeviceEnumerator</code>、<code>IPolicyConfig</code>{" "}
                与 <code>cfgmgr32.dll</code> 底层解析 USB <code>VID/PID</code> 与精确端点
                ID，按扬声器与麦克风清晰分类。
              </p>
              <div className="bullet-list">
                <div className="bullet-item">
                  <Check size={16} className="bullet-icon" />
                  <span>当前默认扬声器与麦克风自动排在列表第 1 位并高亮展示</span>
                </div>
                <div className="bullet-item">
                  <Check size={16} className="bullet-icon" />
                  <span>系统声音面板外部切走或热插拔外设，UI 与状态栏毫秒级同步</span>
                </div>
                <div className="bullet-item">
                  <Check size={16} className="bullet-icon" />
                  <span>支持设备内联实时调音量、一键静音麦克风与双端点精准消歧</span>
                </div>
              </div>
            </div>

            <div className="glass-panel reveal parallax-layer" data-parallax="-0.08">
              <div className="panel-header">
                <span style={{ fontWeight: 600, fontSize: 13.5 }}>
                  交互试玩：点击切换输出设备（联动声场）
                </span>
                <span className="status-badge">原生接口</span>
              </div>
              <div className="sim-list">
                {sortedSpeakers.map((dev, idx) => {
                  const active = dev.id === activeSpeakerId;
                  return (
                    <button
                      key={dev.id}
                      type="button"
                      className={`sim-row ${active ? "active" : ""}`}
                      onClick={() => handleSelectSimDevice(dev.id)}
                    >
                      <div style={{ minWidth: 0 }}>
                        <div style={{ fontWeight: active ? 600 : 500, fontSize: 13.5 }}>
                          {dev.name}
                        </div>
                        <div style={{ fontSize: 11.5, color: "var(--text-tertiary)" }}>
                          {dev.hwKey}
                        </div>
                      </div>
                      <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                        <input
                          type="range"
                          min={0}
                          max={100}
                          value={dev.vol}
                          onClick={(e) => e.stopPropagation()}
                          onChange={(e) => {
                            const val = Number(e.target.value);
                            setSpeakers((prev) =>
                              prev.map((item) =>
                                item.id === dev.id ? { ...item, vol: val } : item
                              )
                            );
                          }}
                          style={{ width: 64, accentColor: "var(--accent)" }}
                        />
                        <span className="sim-tag">
                          {active && idx === 0 ? "使用中 #1" : "点击切换"}
                        </span>
                      </div>
                    </button>
                  );
                })}
              </div>
            </div>
          </div>
        </section>

        {/* CHAPTER 2: Schemes vs Scenes & Conflict Arbiter */}
        <section id="arbiter" className="chapter">
          <div className="split-grid reverse">
            <div className="split-copy reveal">
              <div className="eyebrow">Deterministic Arbiter</div>
              <h2 className="section-heading">
                方案与场景双轨协同，
                <br />
                多场景并发也不打架。
              </h2>
              <p className="section-desc">
                预置 3 套可编辑方案并支持自由扩展；场景规则默认仅在目标窗口位于前台时生效，退出或离开前台即还原默认方案。
              </p>
              <div className="bullet-list">
                <div className="bullet-item">
                  <Layers size={16} className="bullet-icon" />
                  <span>
                    <strong>多场景并发仲裁</strong>：显式优先级 → 前台窗口 → 最近触发（LIFO），高优场景退出平滑落回次高活跃场景
                  </span>
                </div>
                <div className="bullet-item">
                  <Sliders size={16} className="bullet-icon" />
                  <span>
                    <strong>动态防抢回接管</strong>：场景期间手动切方案则临时接管，点击「切回场景」实时校验进程与前台条件
                  </span>
                </div>
                <div className="bullet-item">
                  <Shield size={16} className="bullet-icon" />
                  <span>
                    <strong>窗口标题过滤 + 延迟还原</strong>：只对浏览器指定标签页生效，切出去回消息也不闪切
                  </span>
                </div>
              </div>
            </div>

            <div className="glass-panel reveal parallax-layer" data-parallax="0.08">
              <div className="panel-header">
                <span style={{ fontWeight: 600, fontSize: 13.5 }}>
                  在线仲裁模拟器（观察 3D 声场随状态变色）
                </span>
                <span className={`status-badge ${effectiveMode}`}>
                  {effectiveMode === "override"
                    ? "方案接管中"
                    : effectiveMode === "scene"
                    ? `场景生效 · ${winningScene}`
                    : "默认方案 · 日常音响"}
                </span>
              </div>

              <div className="sim-list">
                <button
                  type="button"
                  className={`sim-row ${meetingActive ? "active" : ""}`}
                  onClick={handleToggleMeeting}
                >
                  <div>
                    <div style={{ fontWeight: 600 }}>#1 会议场景 (TencentMeeting.exe)</div>
                    <div style={{ fontSize: 11.5, color: "var(--text-tertiary)" }}>
                      最高优先级 · 切到降噪耳机与麦克风
                    </div>
                  </div>
                  <span className="sim-tag">{meetingActive ? "运行中" : "点击模拟启动"}</span>
                </button>

                <button
                  type="button"
                  className={`sim-row ${gameActive ? "active" : ""}`}
                  onClick={handleToggleGame}
                >
                  <div>
                    <div style={{ fontWeight: 600 }}>#2 游戏场景 (CS2.exe)</div>
                    <div style={{ fontSize: 11.5, color: "var(--text-tertiary)" }}>
                      仅前台激活 · 自动切到游戏耳机与 55% 音量
                    </div>
                  </div>
                  <span className="sim-tag">{gameActive ? "前台激活" : "点击模拟启动"}</span>
                </button>

                <div style={{ display: "flex", gap: 8, marginTop: 6 }}>
                  <button
                    type="button"
                    className="pill-btn"
                    style={{ flex: 1 }}
                    onClick={handleManualSchemeOverride}
                  >
                    <Sliders size={13} />
                    手动切到「日常音响」
                  </button>
                  <button
                    type="button"
                    className="pill-btn primary"
                    style={{ flex: 1 }}
                    onClick={handleSwitchBackToScene}
                  >
                    <RotateCcw size={13} />
                    切回场景（实时校验）
                  </button>
                </div>

                {simNotice && (
                  <div
                    style={{
                      marginTop: 6,
                      padding: "8px 12px",
                      borderRadius: 10,
                      fontSize: 12,
                      background: "var(--bg-pill)",
                      color: "var(--text-secondary)",
                    }}
                  >
                    {simNotice}
                  </div>
                )}
              </div>
            </div>
          </div>
        </section>

        {/* CHAPTER 3: Feature Bento */}
        <section id="features" className="chapter">
          <div className="reveal" style={{ textAlign: "center", maxWidth: 680, margin: "0 auto" }}>
            <div className="eyebrow">Built for Real Workflows</div>
            <h2 className="section-heading">为高频外设场景打磨的每一处细节</h2>
          </div>

          <div className="bento-grid">
            <div className="bento-card reveal">
              <div className="bento-icon">
                <Keyboard size={18} />
              </div>
              <h3 className="bento-title">全局快捷键</h3>
              <p className="bento-text">
                设置页直接录制组合键，在全屏游戏或会议中随时循环切方案、切回场景或静音当前麦克风。
              </p>
            </div>

            <div className="bento-card reveal">
              <div className="bento-icon">
                <Volume2 size={18} />
              </div>
              <h3 className="bento-title">分场景音量记忆</h3>
              <p className="bento-text">
                音响 40% 正好、耳机 25% 更护耳？每个方案与场景都能独立设定目标音量，切过去自动调好。
              </p>
            </div>

            <div className="bento-card reveal">
              <div className="bento-icon">
                <Shield size={18} />
              </div>
              <h3 className="bento-title">远程控制防抢占</h3>
              <p className="bento-text">
                自动识别 RDP 与 UU 远程虚拟声卡接管，远程期间暂停自动抢切，确保声音稳定不断连。
              </p>
            </div>

            <div className="bento-card reveal">
              <div className="bento-icon">
                <Headphones size={18} />
              </div>
              <h3 className="bento-title">黑白主题与 Mica 质感</h3>
              <p className="bento-text">
                遵循 Apple 设计语言，无缝跟随系统浅色 / 深色模式自动切换，原生 Mica / Acrylic 通透视觉。
              </p>
            </div>

            <div className="bento-card reveal">
              <div className="bento-icon">
                <Mic size={18} />
              </div>
              <h3 className="bento-title">保护进程与标题过滤</h3>
              <p className="bento-text">
                Toolhelp 兜底识别反作弊保护进程；支持窗口标题关键字，精准区分浏览器里的会议与普通网页。
              </p>
            </div>

            <div className="bento-card reveal">
              <div className="bento-icon">
                <RefreshCw size={18} />
              </div>
              <h3 className="bento-title">应用内一键更新</h3>
              <p className="bento-text">
                启动静默检查 GitHub Releases 并强制校验 <span className="nowrap">SHA-256</span>，自动识别安装版与便携版原地覆盖重启。
              </p>
            </div>

            <div className="bento-card reveal">
              <div className="bento-icon">
                <GripVertical size={18} />
              </div>
              <h3 className="bento-title">自定义导航栏排列</h3>
              <p className="bento-text">
                支持指针拖拽或箭头自由调整右上角「设备 / 方案 / 场景 / 设置」顺序并持久化记忆，打开即达首项。
              </p>
            </div>

            <div className="bento-card reveal">
              <div className="bento-icon">
                <Power size={18} />
              </div>
              <h3 className="bento-title">重启自动还原默认</h3>
              <p className="bento-text">
                可选开机/重启自启时自动切回默认兜底方案；默认关闭以保留上次耳机/音响状态，离线与远程自动跳过。
              </p>
            </div>

            <div className="bento-card reveal">
              <div className="bento-icon">
                <Zap size={18} />
              </div>
              <h3 className="bento-title">跨平台架构就绪</h3>
              <p className="bento-text">
                核心仲裁与前后端完全解耦，平台层由 Rust Trait 抽象，已预留 macOS CoreAudio 扩展接口。
              </p>
            </div>
          </div>
        </section>

        {/* CHAPTER 4: Performance */}
        <section id="performance" className="chapter">
          <div className="reveal" style={{ textAlign: "center", maxWidth: 680, margin: "0 auto" }}>
            <div className="eyebrow">Zero-Overhead Architecture</div>
            <h2 className="section-heading">
              关闭窗口即回收 WebView2，
              <br />
              真正做到“存在感为零”。
            </h2>
            <p className="section-desc">
              所有事件监听、前台钩子与 Core Audio 切换全部运行在纯 Rust 后台。关闭主窗口最小化到托盘后，WebView2 子进程彻底释放，需要设置时左键点托盘秒级重建。
            </p>
          </div>

          <div className="perf-stack">
            <div className="glass-panel reveal parallax-layer" data-parallax="-0.04">
              <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 12 }}>
                <Cpu size={16} color="var(--accent)" />
                <span style={{ fontWeight: 600 }}>后台常驻内存对比（实测私有内存）</span>
              </div>
              <div style={{ fontSize: 13, color: "var(--text-secondary)" }}>
                优化前（隐藏 WebView2）：238.86 MB（7 进程）
              </div>
              <div className="perf-bar-bg">
                <div className="perf-bar-fill" style={{ width: "100%", opacity: 0.35 }} />
              </div>
              <div style={{ fontSize: 13, fontWeight: 600, marginTop: 14 }}>
                优化后（关闭窗口销毁 WebView）：4.08 ~ 6.25 MB（1 进程）
              </div>
              <div className="perf-bar-bg">
                <div className="perf-bar-fill" style={{ width: "3%" }} />
              </div>
            </div>

            <div className="glass-panel reveal parallax-layer" data-parallax="0.04">
              <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 12 }}>
                <Activity size={16} color="var(--green)" />
                <span style={{ fontWeight: 600 }}>设备查询与待机 CPU 对比</span>
              </div>
              <div style={{ fontSize: 13, color: "var(--text-secondary)" }}>
                传统 PowerShell WMI 轮询：~6,300 ms / 次
              </div>
              <div className="perf-bar-bg">
                <div className="perf-bar-fill" style={{ width: "100%", opacity: 0.35 }} />
              </div>
              <div style={{ fontSize: 13, fontWeight: 600, marginTop: 14 }}>
                原生 COM + WinEventHook：&lt; 5 ms，待机 CPU 0.00%
              </div>
              <div className="perf-bar-bg">
                <div className="perf-bar-fill" style={{ width: "1.5%" }} />
              </div>
            </div>
          </div>
        </section>

        {/* CHAPTER 5: Changelog / Release Highlights */}
        <section id="changelog" className="chapter">
          <div className="reveal" style={{ textAlign: "center", maxWidth: 680, margin: "0 auto" }}>
            <div className="eyebrow">Release Highlights</div>
            <h2 className="section-heading">持续演进的版本更新</h2>
            <p className="section-desc">
              每次迭代聚焦真实桌面外设痛点，已安装用户可在应用内「设置 → 软件更新」一键升级。
            </p>
          </div>

          <div className="changelog-list">
            {RELEASE_HIGHLIGHTS.map((item) => (
              <article key={item.version} className="changelog-item reveal">
                <div className="changelog-head">
                  <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                    <span className={`changelog-ver ${item.latest ? "latest" : ""}`}>
                      {item.version}
                    </span>
                    <span className="changelog-summary">{item.summary}</span>
                  </div>
                  <span className="changelog-date">{item.date}</span>
                </div>
                <ul className="changelog-points">
                  {item.points.map((pt) => (
                    <li key={pt}>{pt}</li>
                  ))}
                </ul>
              </article>
            ))}
          </div>
        </section>

        {/* CHAPTER 6: Download CTA */}
        <section id="download" className="chapter">
          <div className="cta-box reveal">
            <div className="eyebrow">Open Source · MIT License</div>
            <h2 className="section-heading" style={{ marginBottom: 12 }}>
              立即下载 Audio Switcher {release.tag}
            </h2>
            <p className="section-desc" style={{ maxWidth: 560, margin: "0 auto 28px" }}>
              由 GitHub Actions 自动构建并附上 SHA-256 校验，提供安装版与单文件绿色便携版，后续支持应用内一键更新。
            </p>
            <div className="hero-cta" style={{ justifyContent: "center" }}>
              <a href={release.setupUrl} className="pill-btn primary large">
                <Download size={17} />
                下载 NSIS 安装包 (.exe)
              </a>
              <a href={release.portableZipUrl} className="pill-btn large">
                <Download size={17} />
                下载便携压缩包 (.zip)
              </a>
              <a
                href={release.htmlUrl}
                target="_blank"
                rel="noreferrer"
                className="pill-btn large"
              >
                <Github size={17} />
                查看更新日志与 Releases
              </a>
            </div>
          </div>
        </section>

        <footer className="footer">
          <span>Audio Switcher · MIT License · Built with Tauri v2, Rust &amp; WebGL</span>
          <div style={{ display: "flex", gap: 18 }}>
            <a href={REPO_URL} target="_blank" rel="noreferrer">
              GitHub 仓库
            </a>
            <a href={RELEASES_URL} target="_blank" rel="noreferrer">
              Releases 下载
            </a>
            <a href={`${REPO_URL}/blob/main/CHANGELOG.md`} target="_blank" rel="noreferrer">
              更新日志
            </a>
          </div>
        </footer>
      </div>
    </>
  );
}

export default App;
