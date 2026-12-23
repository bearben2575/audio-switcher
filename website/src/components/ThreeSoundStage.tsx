import { useEffect, useRef } from "react";
import * as THREE from "three";

export type StageAccent = "scheme" | "scene" | "override";

interface ThreeSoundStageProps {
  theme: "dark" | "light";
  accentMode: StageAccent;
  energyPulse: number;
}

function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

const VERTEX_SHADER = /* glsl */ `
  varying vec2 vUv;
  void main() {
    vUv = uv;
    gl_Position = vec4(position.xy, 0.0, 1.0);
  }
`;

// Domain-warped acoustic aurora ribbons + ultra-fine harmonic wave lines + film grain dither.
// Zero solid meshes, zero clipping, zero occlusion across every section and viewport aspect ratio.
const FRAGMENT_SHADER = /* glsl */ `
  precision highp float;

  uniform float uTime;
  uniform float uScroll;
  uniform float uPulse;
  uniform float uRippleTime;
  uniform vec2 uResolution;
  uniform vec2 uPointer;
  uniform vec2 uRippleOrigin;
  uniform vec3 uBgBase;
  uniform vec3 uColorA;
  uniform vec3 uColorB;
  uniform vec3 uColorC;
  uniform float uIsDark;

  varying vec2 vUv;

  float hash21(vec2 p) {
    p = fract(p * vec2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return fract(p.x * p.y);
  }

  float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    vec2 u = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + vec2(1.0, 0.0));
    float c = hash21(i + vec2(0.0, 1.0));
    float d = hash21(i + vec2(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
  }

  float fbm(vec2 p) {
    float v = 0.0;
    float amp = 0.5;
    mat2 rot = mat2(0.80, -0.60, 0.60, 0.80);
    for (int i = 0; i < 4; i++) {
      v += amp * noise(p);
      p = rot * p * 2.02 + vec2(1.7, 9.2);
      amp *= 0.5;
    }
    return v;
  }

  void main() {
    float aspect = uResolution.x / max(1.0, uResolution.y);
    vec2 uv = vUv;
    vec2 p = (uv - 0.5) * vec2(aspect, 1.0);
    vec2 ptr = (uPointer - 0.5) * vec2(aspect, 1.0);

    float t = uTime * 0.16;
    float scrollShift = uScroll * 1.45;

    // Gentle cursor field drift
    vec2 q = p * 1.15 + vec2(t * 0.35, -scrollShift * 0.55);
    q += ptr * 0.14;

    float n1 = fbm(q + vec2(0.0, t * 0.4));
    float n2 = fbm(q * 1.35 + vec2(n1 * 1.6, -t * 0.32));

    // Soft aurora light ribbons (Apple / Linear atmospheric glow)
    float heroBias = smoothstep(0.95, 0.0, uScroll);
    vec2 centerA = vec2(mix(0.42, -0.35, uScroll) * aspect * 0.55, 0.12 + sin(t * 1.4) * 0.08);
    vec2 centerB = vec2(mix(-0.28, 0.42, uScroll) * aspect * 0.55, -0.22 + cos(t * 1.1) * 0.07);
    vec2 centerC = ptr * 0.65;

    float glowA = exp(-dot(p - centerA, p - centerA) * 1.9);
    float glowB = exp(-dot(p - centerB, p - centerB) * 1.6);
    float glowC = exp(-dot(p - centerC, p - centerC) * 3.8);

    // Flowing silk wave band modulated by noise
    float band1 = exp(-pow((uv.y - (0.52 + 0.14 * sin(p.x * 1.7 + t * 2.2 - scrollShift * 1.8) + (n1 - 0.5) * 0.28)) * 3.4, 2.0));
    float band2 = exp(-pow((uv.y - (0.38 + 0.12 * cos(p.x * 1.3 - t * 1.6 + scrollShift * 1.2) + (n2 - 0.5) * 0.26)) * 4.0, 2.0));

    vec3 col = uBgBase;
    if (uIsDark > 0.5) {
      col += uColorA * (glowA * 0.32 + band1 * 0.16);
      col += uColorB * (glowB * 0.24 + band2 * 0.13);
      col += uColorC * (glowC * 0.16 + n2 * band1 * 0.10);
    } else {
      col = mix(col, uColorA, clamp(glowA * 0.14 + band1 * 0.08, 0.0, 0.22));
      col = mix(col, uColorB, clamp(glowB * 0.11 + band2 * 0.06, 0.0, 0.18));
      col = mix(col, uColorC, clamp(glowC * 0.09, 0.0, 0.12));
    }

    // Ultra-refined harmonic acoustic hairline waves (subtle & crisp, never retro wireframe)
    float waveMask = smoothstep(-0.08, 0.45, uv.y) * smoothstep(1.05, 0.42, uv.y);
    float lines = 0.0;
    for (int i = 0; i < 6; i++) {
      float fi = float(i);
      float freq = 1.55 + fi * 0.28;
      float speed = 0.65 + fi * 0.11;
      float amp = (0.042 + fi * 0.008) * (1.0 + uPulse * 0.65);
      float baseLine = 0.26 + fi * 0.075 - scrollShift * 0.06;
      float wy = baseLine
        + sin(p.x * freq + uTime * speed + fi * 0.85) * amp
        + cos(p.x * (freq * 0.55) - uTime * (speed * 0.6) + fi) * amp * 0.45;
      float dist = abs(uv.y - wy);
      float line = smoothstep(0.0042, 0.0, dist);
      float halo = smoothstep(0.028, 0.0, dist) * 0.16;
      lines += (line * 0.55 + halo) * (1.0 - fi * 0.10);
    }

    vec3 lineCol = mix(uColorA, uColorC, clamp(n1 * 1.1, 0.0, 1.0));
    float lineStrength = uIsDark > 0.5 ? (0.34 + heroBias * 0.18) : (0.19 + heroBias * 0.10);
    col = mix(col, lineCol, clamp(lines * waveMask * lineStrength, 0.0, 0.65));

    // Interactive radial acoustic pulse on device / scene / scheme clicks
    vec2 rOrigin = (uRippleOrigin - 0.5) * vec2(aspect, 1.0);
    float rDist = length(p - rOrigin);
    float ringRadius = uRippleTime * 1.35;
    float ringWidth = 0.045 + uRippleTime * 0.035;
    float ring = exp(-pow((rDist - ringRadius) / max(0.001, ringWidth), 2.0));
    ring *= uPulse * smoothstep(1.6, 0.0, uRippleTime);
    col += mix(uColorC, vec3(1.0), 0.35) * ring * (uIsDark > 0.5 ? 0.38 : 0.22);

    // Subtle edge vignette for depth & legibility
    float vig = smoothstep(1.48, 0.35, length(p * vec2(0.82, 1.05)));
    if (uIsDark > 0.5) {
      col *= mix(0.68, 1.0, vig);
    } else {
      col = mix(vec3(0.955, 0.962, 0.980), col, mix(0.65, 1.0, vig));
    }

    // Fine static film-grain dither eliminates 8-bit gradient banding
    float grain = (hash21(gl_FragCoord.xy + fract(uTime * 0.17) * 50.0) - 0.5) * (uIsDark > 0.5 ? 0.022 : 0.012);
    col += grain;

    gl_FragColor = vec4(clamp(col, 0.0, 1.0), 1.0);
  }
`;

export function ThreeSoundStage({ theme, accentMode, energyPulse }: ThreeSoundStageProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const propsRef = useRef({ theme, accentMode, energyPulse });
  propsRef.current = { theme, accentMode, energyPulse };

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({
        antialias: false,
        alpha: false,
        powerPreference: "high-performance",
      });
    } catch {
      return;
    }

    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(container.clientWidth, container.clientHeight);
    container.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);

    const uniforms = {
      uTime: { value: 0 },
      uScroll: { value: 0 },
      uPulse: { value: 0 },
      uRippleTime: { value: 10 },
      uResolution: { value: new THREE.Vector2(container.clientWidth, Math.max(1, container.clientHeight)) },
      uPointer: { value: new THREE.Vector2(0.5, 0.5) },
      uRippleOrigin: { value: new THREE.Vector2(0.68, 0.52) },
      uBgBase: { value: new THREE.Color(0x05060b) },
      uColorA: { value: new THREE.Color(0x0a84ff) },
      uColorB: { value: new THREE.Color(0x5e5ce6) },
      uColorC: { value: new THREE.Color(0x64d2ff) },
      uIsDark: { value: 1.0 },
    };

    const geo = new THREE.PlaneGeometry(2, 2);
    const mat = new THREE.ShaderMaterial({
      vertexShader: VERTEX_SHADER,
      fragmentShader: FRAGMENT_SHADER,
      uniforms,
      depthTest: false,
      depthWrite: false,
    });
    scene.add(new THREE.Mesh(geo, mat));

    let targetScroll = 0;
    let smoothScroll = 0;
    let pointerX = 0.5;
    let pointerY = 0.5;
    let smoothPointerX = 0.5;
    let smoothPointerY = 0.5;
    let lastRawPointerX = 0.68;
    let lastRawPointerY = 0.52;
    let pulseBoost = 0;
    let rippleTime = 10;
    let lastPulseProp = propsRef.current.energyPulse;

    const updateScrollTarget = () => {
      const maxScroll = Math.max(1, document.documentElement.scrollHeight - window.innerHeight);
      targetScroll = Math.min(1, Math.max(0, window.scrollY / maxScroll));
    };
    updateScrollTarget();

    const onPointerMove = (e: PointerEvent) => {
      const nx = e.clientX / Math.max(1, window.innerWidth);
      const ny = 1.0 - e.clientY / Math.max(1, window.innerHeight);
      pointerX = nx;
      pointerY = ny;
      lastRawPointerX = nx;
      lastRawPointerY = ny;
    };

    const onResize = () => {
      if (!container) return;
      const w = container.clientWidth;
      const h = Math.max(1, container.clientHeight);
      renderer.setSize(w, h);
      uniforms.uResolution.value.set(w, h);
    };

    window.addEventListener("scroll", updateScrollTarget, { passive: true });
    window.addEventListener("pointermove", onPointerMove, { passive: true });
    window.addEventListener("resize", onResize);

    const targetBg = new THREE.Color(0x05060b);
    const targetA = new THREE.Color(0x0a84ff);
    const targetB = new THREE.Color(0x5e5ce6);
    const targetC = new THREE.Color(0x64d2ff);
    let smoothIsDark = propsRef.current.theme === "dark" ? 1.0 : 0.0;

    const clock = new THREE.Clock();
    let prevElapsed = 0;
    let rafId = 0;

    const animate = () => {
      rafId = requestAnimationFrame(animate);
      const elapsed = clock.getElapsedTime();
      const dt = Math.min(0.1, elapsed - prevElapsed);
      prevElapsed = elapsed;

      const { theme: curTheme, accentMode: curMode, energyPulse: curPulse } = propsRef.current;
      if (curPulse !== lastPulseProp) {
        lastPulseProp = curPulse;
        pulseBoost = 1.0;
        rippleTime = 0.0;
        uniforms.uRippleOrigin.value.set(lastRawPointerX, lastRawPointerY);
      }

      pulseBoost = lerp(pulseBoost, 0, Math.min(1, dt * 1.8));
      rippleTime = Math.min(10, rippleTime + dt * 1.15);

      const isDark = curTheme === "dark";
      smoothIsDark = lerp(smoothIsDark, isDark ? 1.0 : 0.0, 0.08);
      targetBg.setHex(isDark ? 0x05060b : 0xf4f6fb);

      if (curMode === "scene") {
        targetA.setHex(isDark ? 0x16a34a : 0x248a3d);
        targetB.setHex(isDark ? 0x0284c7 : 0x0ea5e9);
        targetC.setHex(isDark ? 0x4ade80 : 0x34c759);
      } else if (curMode === "override") {
        targetA.setHex(isDark ? 0xd97706 : 0xea580c);
        targetB.setHex(isDark ? 0xe11d48 : 0xf43f5e);
        targetC.setHex(isDark ? 0xfbbf24 : 0xff9f0a);
      } else {
        targetA.setHex(isDark ? 0x0a84ff : 0x0071e3);
        targetB.setHex(isDark ? 0x5e5ce6 : 0x6366f1);
        targetC.setHex(isDark ? 0x38bdf8 : 0x60a5fa);
      }

      uniforms.uBgBase.value.lerp(targetBg, 0.08);
      uniforms.uColorA.value.lerp(targetA, 0.06);
      uniforms.uColorB.value.lerp(targetB, 0.06);
      uniforms.uColorC.value.lerp(targetC, 0.06);
      uniforms.uIsDark.value = smoothIsDark;

      smoothScroll = lerp(smoothScroll, targetScroll, 0.07);
      smoothPointerX = lerp(smoothPointerX, pointerX, 0.055);
      smoothPointerY = lerp(smoothPointerY, pointerY, 0.055);

      uniforms.uTime.value = elapsed;
      uniforms.uScroll.value = smoothScroll;
      uniforms.uPulse.value = pulseBoost;
      uniforms.uRippleTime.value = rippleTime;
      uniforms.uPointer.value.set(smoothPointerX, smoothPointerY);

      renderer.render(scene, camera);
    };

    animate();

    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener("scroll", updateScrollTarget);
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("resize", onResize);
      geo.dispose();
      mat.dispose();
      renderer.dispose();
      if (renderer.domElement.parentNode === container) {
        container.removeChild(renderer.domElement);
      }
    };
  }, []);

  return <div ref={containerRef} className="webgl-backdrop" aria-hidden="true" />;
}
