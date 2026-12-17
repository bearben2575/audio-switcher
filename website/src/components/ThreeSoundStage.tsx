import { useEffect, useRef } from "react";
import * as THREE from "three";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";

export type StageAccent = "scheme" | "scene" | "override";

interface ThreeSoundStageProps {
  theme: "dark" | "light";
  accentMode: StageAccent;
  energyPulse: number;
}

function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

interface Keyframe {
  t: number;
  x: number;
  y: number;
  z: number;
  scale: number;
  rotX: number;
  rotZ: number;
}

// Hero puts the sculpture front-and-center on the right (`x: 1.78`) with dedicated open space;
// as the user scrolls, it recedes smoothly into the upper-right periphery without crossing center text,
// while the full-viewport GLSL acoustic wave provides continuous parallax depth across all sections.
const KEYFRAMES: Keyframe[] = [
  { t: 0.0, x: 1.78, y: 0.05, z: 5.4, scale: 1.0, rotX: 0.25, rotZ: 0.12 },
  { t: 0.25, x: 3.9, y: 2.1, z: 10.8, scale: 0.42, rotX: 0.42, rotZ: 0.18 },
  { t: 0.55, x: 4.35, y: 2.38, z: 11.4, scale: 0.36, rotX: 0.52, rotZ: 0.22 },
  { t: 0.8, x: 4.1, y: 2.25, z: 11.2, scale: 0.38, rotX: 0.34, rotZ: 0.12 },
  { t: 1.0, x: 0.0, y: 2.15, z: 9.4, scale: 0.52, rotX: 0.3, rotZ: 0.04 },
];

function sampleKeyframes(progress: number): Keyframe {
  const p = Math.max(0, Math.min(1, progress));
  for (let i = 0; i < KEYFRAMES.length - 1; i++) {
    const a = KEYFRAMES[i];
    const b = KEYFRAMES[i + 1];
    if (p >= a.t && p <= b.t) {
      const local = (p - a.t) / Math.max(0.0001, b.t - a.t);
      const s = local * local * (3 - 2 * local);
      return {
        t: p,
        x: lerp(a.x, b.x, s),
        y: lerp(a.y, b.y, s),
        z: lerp(a.z, b.z, s),
        scale: lerp(a.scale, b.scale, s),
        rotX: lerp(a.rotX, b.rotX, s),
        rotZ: lerp(a.rotZ, b.rotZ, s),
      };
    }
  }
  return KEYFRAMES[KEYFRAMES.length - 1];
}

const WAVE_VERTEX_SHADER = /* glsl */ `
  uniform float uTime;
  uniform float uScroll;
  uniform float uPulse;
  uniform vec2 uPointer;
  varying float vElevation;
  varying vec2 vUv;

  void main() {
    vUv = uv;
    vec3 pos = position;
    float d = length(pos.xy - uPointer * 2.5);
    float wave1 = sin(pos.x * 0.55 + uTime * 1.05 + uScroll * 4.0) * 0.42;
    float wave2 = cos(pos.y * 0.8 - uTime * 0.85 + pos.x * 0.25) * 0.28;
    float ripple = sin(d * 2.2 - uTime * 2.6) * (0.14 + uPulse * 0.28) * exp(-d * 0.22);
    float elev = wave1 + wave2 + ripple;
    pos.z += elev;
    vElevation = elev;
    gl_Position = projectionMatrix * modelViewMatrix * vec4(pos, 1.0);
  }
`;

const WAVE_FRAGMENT_SHADER = /* glsl */ `
  uniform vec3 uColorA;
  uniform vec3 uColorB;
  uniform float uOpacity;
  varying float vElevation;
  varying vec2 vUv;

  void main() {
    // Soft contour lines along elevation for a refined Apple-style acoustic mesh look
    float contour = abs(fract(vElevation * 4.5) - 0.5);
    float line = smoothstep(0.08, 0.0, contour) * 0.55;
    float edgeFadeX = smoothstep(0.0, 0.22, vUv.x) * smoothstep(1.0, 0.78, vUv.x);
    float edgeFadeY = smoothstep(0.0, 0.28, vUv.y) * smoothstep(1.0, 0.72, vUv.y);
    float mask = edgeFadeX * edgeFadeY;
    vec3 col = mix(uColorA, uColorB, clamp(vElevation * 0.75 + 0.5, 0.0, 1.0));
    float alpha = (0.14 + line * 0.65) * mask * uOpacity;
    gl_FragColor = vec4(col, alpha);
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
        antialias: true,
        alpha: true,
        powerPreference: "high-performance",
      });
    } catch {
      return;
    }

    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(container.clientWidth, container.clientHeight);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.08;
    container.appendChild(renderer.domElement);

    const scene = new THREE.Scene();

    // Real studio softbox reflections via PMREM + RoomEnvironment (eliminates flat plastic look)
    const pmrem = new THREE.PMREMGenerator(renderer);
    const roomEnv = new RoomEnvironment();
    const envTarget = pmrem.fromScene(roomEnv, 0.04);
    scene.environment = envTarget.texture;
    roomEnv.dispose();

    const camera = new THREE.PerspectiveCamera(
      42,
      container.clientWidth / Math.max(1, container.clientHeight),
      0.1,
      60
    );
    camera.position.set(0, 0, 5.5);

    const keyLight = new THREE.DirectionalLight(0xffffff, 1.4);
    keyLight.position.set(4, 5, 5);
    scene.add(keyLight);

    const accentLight = new THREE.PointLight(0x0a84ff, 12, 22);
    accentLight.position.set(2.5, 1.8, 3.2);
    scene.add(accentLight);

    const rimLight = new THREE.PointLight(0x5e5ce6, 9, 22);
    rimLight.position.set(-3.5, -2.0, 2.5);
    scene.add(rimLight);

    // 1. Deep Background GLSL Acoustic Silk Wave Surface
    const waveGeo = new THREE.PlaneGeometry(22, 11, 140, 64);
    const waveUniforms = {
      uTime: { value: 0 },
      uScroll: { value: 0 },
      uPulse: { value: 0 },
      uPointer: { value: new THREE.Vector2(0, 0) },
      uColorA: { value: new THREE.Color(0x0a84ff) },
      uColorB: { value: new THREE.Color(0x5e5ce6) },
      uOpacity: { value: 0.75 },
    };
    const waveMat = new THREE.ShaderMaterial({
      vertexShader: WAVE_VERTEX_SHADER,
      fragmentShader: WAVE_FRAGMENT_SHADER,
      uniforms: waveUniforms,
      transparent: true,
      depthWrite: false,
      side: THREE.DoubleSide,
    });
    const waveMesh = new THREE.Mesh(waveGeo, waveMat);
    waveMesh.position.set(0, -1.7, -3.0);
    waveMesh.rotation.x = -1.12;
    scene.add(waveMesh);

    // 2. Studio Acoustic Sculpture Rig
    const rig = new THREE.Group();
    scene.add(rig);

    // Sculpted harmonic Möbius-like continuous TorusKnot (ultra-smooth 240x48 segments)
    const knotGeo = new THREE.TorusKnotGeometry(0.84, 0.21, 240, 48, 2, 3);
    const knotMat = new THREE.MeshPhysicalMaterial({
      color: 0xe6ecf5,
      metalness: 0.85,
      roughness: 0.14,
      clearcoat: 1.0,
      clearcoatRoughness: 0.08,
      envMapIntensity: 1.35,
    });
    const knot = new THREE.Mesh(knotGeo, knotMat);
    rig.add(knot);

    // Translucent frosted glass core inside the knot
    const coreGeo = new THREE.SphereGeometry(0.46, 48, 48);
    const coreMat = new THREE.MeshPhysicalMaterial({
      color: 0x0a84ff,
      emissive: 0x0a84ff,
      emissiveIntensity: 0.35,
      metalness: 0.15,
      roughness: 0.08,
      clearcoat: 1.0,
      transparent: true,
      opacity: 0.82,
    });
    const core = new THREE.Mesh(coreGeo, coreMat);
    rig.add(core);

    // Sleek brushed titanium orbital rings
    const ringMat = new THREE.MeshStandardMaterial({
      color: 0xcbd5e1,
      metalness: 0.92,
      roughness: 0.16,
      envMapIntensity: 1.2,
    });
    const ring1 = new THREE.Mesh(new THREE.TorusGeometry(1.52, 0.014, 24, 160), ringMat);
    ring1.rotation.x = Math.PI * 0.44;
    rig.add(ring1);

    const ring2 = new THREE.Mesh(new THREE.TorusGeometry(1.78, 0.009, 24, 160), ringMat);
    ring2.rotation.y = Math.PI * 0.32;
    ring2.rotation.x = -Math.PI * 0.28;
    rig.add(ring2);

    // 28 smooth rounded sound capsules (Apple pill geometry, not sharp rectangular sticks)
    const CAPSULE_COUNT = 28;
    const capGeo = new THREE.CapsuleGeometry(0.022, 0.15, 8, 16);
    const capMat = new THREE.MeshPhysicalMaterial({
      color: 0x64d2ff,
      emissive: 0x0a84ff,
      emissiveIntensity: 0.35,
      metalness: 0.4,
      roughness: 0.18,
      clearcoat: 0.9,
      transparent: true,
      opacity: 0.9,
    });
    const capsules = new THREE.InstancedMesh(capGeo, capMat, CAPSULE_COUNT);
    rig.add(capsules);
    const dummy = new THREE.Object3D();

    let targetScroll = 0;
    let smoothScroll = 0;
    let pointerX = 0;
    let pointerY = 0;
    let smoothPointerX = 0;
    let smoothPointerY = 0;
    let pulseBoost = 0;
    let lastPulseProp = propsRef.current.energyPulse;

    const updateScrollTarget = () => {
      const maxScroll = Math.max(
        1,
        document.documentElement.scrollHeight - window.innerHeight
      );
      targetScroll = Math.min(1, Math.max(0, window.scrollY / maxScroll));
    };
    updateScrollTarget();

    const onPointerMove = (e: PointerEvent) => {
      pointerX = (e.clientX / Math.max(1, window.innerWidth) - 0.5) * 2;
      pointerY = (e.clientY / Math.max(1, window.innerHeight) - 0.5) * 2;
    };

    const onResize = () => {
      if (!container) return;
      const w = container.clientWidth;
      const h = Math.max(1, container.clientHeight);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      renderer.setSize(w, h);
    };

    window.addEventListener("scroll", updateScrollTarget, { passive: true });
    window.addEventListener("pointermove", onPointerMove, { passive: true });
    window.addEventListener("resize", onResize);

    const accentColor = new THREE.Color(0x0a84ff);
    const targetAccent = new THREE.Color(0x0a84ff);
    const secondaryColor = new THREE.Color(0x5e5ce6);
    const clock = new THREE.Clock();
    let rafId = 0;

    const animate = () => {
      rafId = requestAnimationFrame(animate);
      const elapsed = clock.getElapsedTime();

      const { theme: curTheme, accentMode: curMode, energyPulse: curPulse } = propsRef.current;
      if (curPulse !== lastPulseProp) {
        lastPulseProp = curPulse;
        pulseBoost = 1.0;
      }
      pulseBoost = lerp(pulseBoost, 0, 0.055);

      const isDark = curTheme === "dark";
      if (curMode === "scene") {
        targetAccent.setHex(isDark ? 0x30d158 : 0x248a3d);
        secondaryColor.setHex(0x64d2ff);
      } else if (curMode === "override") {
        targetAccent.setHex(isDark ? 0xff9f0a : 0xd97706);
        secondaryColor.setHex(0xff375f);
      } else {
        targetAccent.setHex(isDark ? 0x0a84ff : 0x0071e3);
        secondaryColor.setHex(0x5e5ce6);
      }
      accentColor.lerp(targetAccent, 0.08);

      // Adapt sculpture material cleanly between Light (Pearl Titanium) and Dark (Space Titanium)
      knotMat.color.setHex(isDark ? 0x2c3242 : 0xe4e9f2);
      knotMat.envMapIntensity = isDark ? 1.45 : 1.15;
      ringMat.color.setHex(isDark ? 0x8e9bb0 : 0xbcc7d8);

      coreMat.color.copy(accentColor);
      coreMat.emissive.copy(accentColor);
      coreMat.emissiveIntensity = (isDark ? 0.55 : 0.25) + pulseBoost * 0.65;

      capMat.color.copy(accentColor).lerp(new THREE.Color(0xffffff), isDark ? 0.35 : 0.45);
      capMat.emissive.copy(accentColor);
      capMat.emissiveIntensity = (isDark ? 0.45 : 0.22) + pulseBoost * 0.55;

      accentLight.color.copy(accentColor);
      waveUniforms.uTime.value = elapsed;
      waveUniforms.uScroll.value = smoothScroll;
      waveUniforms.uPulse.value = pulseBoost;
      waveUniforms.uPointer.value.set(smoothPointerX, -smoothPointerY);
      waveUniforms.uColorA.value.copy(accentColor);
      waveUniforms.uColorB.value.copy(secondaryColor);
      waveUniforms.uOpacity.value = isDark ? 0.72 : 0.48;

      smoothScroll = lerp(smoothScroll, targetScroll, 0.075);
      smoothPointerX = lerp(smoothPointerX, pointerX, 0.06);
      smoothPointerY = lerp(smoothPointerY, pointerY, 0.06);

      const kf = sampleKeyframes(smoothScroll);
      const isNarrow = window.innerWidth < 960;

      // On narrow mobile screens, tuck the sculpture softly down/back behind hero spacing.
      const targetX = isNarrow ? 0 : kf.x;
      const targetY = isNarrow ? -0.95 : kf.y;
      const targetScale = isNarrow ? kf.scale * 0.68 : kf.scale;

      rig.position.x = targetX + smoothPointerX * 0.18;
      rig.position.y = targetY - smoothPointerY * 0.14 + Math.sin(elapsed * 1.1) * 0.05;
      rig.scale.setScalar(targetScale);

      camera.position.z = kf.z;
      camera.position.x = smoothPointerX * 0.15;
      camera.position.y = -smoothPointerY * 0.1;

      rig.rotation.x = kf.rotX + smoothPointerY * 0.14;
      rig.rotation.z = kf.rotZ - smoothPointerX * 0.12;
      rig.rotation.y = elapsed * 0.2 + smoothScroll * Math.PI * 1.25;

      knot.rotation.z = Math.sin(elapsed * 0.4) * 0.12;
      core.scale.setScalar(1 + Math.sin(elapsed * 2.2) * 0.04 + pulseBoost * 0.16);
      ring1.rotation.z = elapsed * 0.28;
      ring2.rotation.z = -elapsed * 0.22;

      const calm = smoothScroll > 0.65 && smoothScroll < 0.88 ? 0.55 : 1.0;
      for (let i = 0; i < CAPSULE_COUNT; i++) {
        const theta = (i / CAPSULE_COUNT) * Math.PI * 2;
        const r = 1.66;
        const wave =
          Math.abs(Math.sin(elapsed * 2.6 + i * 0.55)) * 0.75 +
          Math.abs(Math.cos(elapsed * 1.8 - i * 0.35)) * 0.45 +
          pulseBoost * 1.25;
        const scaleY = (0.55 + wave * 1.15) * calm;
        dummy.position.set(
          Math.cos(theta) * r,
          Math.sin(elapsed * 1.6 + i * 0.4) * 0.08,
          Math.sin(theta) * r
        );
        dummy.rotation.set(0, -theta, 0);
        dummy.scale.set(1, scaleY, 1);
        dummy.updateMatrix();
        capsules.setMatrixAt(i, dummy.matrix);
      }
      capsules.instanceMatrix.needsUpdate = true;

      renderer.render(scene, camera);
    };

    animate();

    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener("scroll", updateScrollTarget);
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("resize", onResize);
      envTarget.dispose();
      pmrem.dispose();
      waveGeo.dispose();
      waveMat.dispose();
      knotGeo.dispose();
      knotMat.dispose();
      coreGeo.dispose();
      coreMat.dispose();
      ringMat.dispose();
      capGeo.dispose();
      capMat.dispose();
      renderer.dispose();
      if (renderer.domElement.parentNode === container) {
        container.removeChild(renderer.domElement);
      }
    };
  }, []);

  return <div ref={containerRef} className="webgl-backdrop" aria-hidden="true" />;
}
