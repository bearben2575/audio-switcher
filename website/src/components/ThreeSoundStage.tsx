import { useEffect, useRef } from "react";
import * as THREE from "three";

export type StageAccent = "scheme" | "scene" | "override";

interface ThreeSoundStageProps {
  theme: "dark" | "light";
  accentMode: StageAccent;
  energyPulse: number;
}

function createParticleTexture(): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = 64;
  canvas.height = 64;
  const ctx = canvas.getContext("2d");
  if (ctx) {
    const grad = ctx.createRadialGradient(32, 32, 0, 32, 32, 32);
    grad.addColorStop(0, "rgba(255,255,255,1)");
    grad.addColorStop(0.35, "rgba(255,255,255,0.75)");
    grad.addColorStop(1, "rgba(255,255,255,0)");
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, 64, 64);
  }
  const tex = new THREE.CanvasTexture(canvas);
  tex.needsUpdate = true;
  return tex;
}

function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

interface Keyframe {
  t: number;
  x: number;
  y: number;
  z: number;
  rotX: number;
  rotZ: number;
  spread: number;
}

const KEYFRAMES: Keyframe[] = [
  { t: 0.0, x: 0.0, y: 0.15, z: 6.2, rotX: 0.36, rotZ: 0.08, spread: 1.0 },
  { t: 0.25, x: -1.75, y: 0.05, z: 5.8, rotX: 0.55, rotZ: -0.25, spread: 1.15 },
  { t: 0.52, x: 1.75, y: -0.05, z: 5.7, rotX: 0.72, rotZ: 0.32, spread: 1.25 },
  { t: 0.78, x: 0.0, y: 0.1, z: 7.2, rotX: 0.22, rotZ: -0.1, spread: 0.85 },
  { t: 1.0, x: 0.0, y: -0.1, z: 5.4, rotX: 0.42, rotZ: 0.05, spread: 1.1 },
];

function sampleKeyframes(progress: number): Keyframe {
  const p = Math.max(0, Math.min(1, progress));
  for (let i = 0; i < KEYFRAMES.length - 1; i++) {
    const a = KEYFRAMES[i];
    const b = KEYFRAMES[i + 1];
    if (p >= a.t && p <= b.t) {
      const local = (p - a.t) / Math.max(0.0001, b.t - a.t);
      // Smoothstep easing for cinematic camera choreography.
      const s = local * local * (3 - 2 * local);
      return {
        t: p,
        x: lerp(a.x, b.x, s),
        y: lerp(a.y, b.y, s),
        z: lerp(a.z, b.z, s),
        rotX: lerp(a.rotX, b.rotX, s),
        rotZ: lerp(a.rotZ, b.rotZ, s),
        spread: lerp(a.spread, b.spread, s),
      };
    }
  }
  return KEYFRAMES[KEYFRAMES.length - 1];
}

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
    renderer.toneMappingExposure = 1.15;
    container.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(
      45,
      container.clientWidth / Math.max(1, container.clientHeight),
      0.1,
      60
    );
    camera.position.set(0, 0, 6.2);

    // Lighting
    const ambient = new THREE.AmbientLight(0xffffff, 0.85);
    scene.add(ambient);

    const keyLight = new THREE.PointLight(0x0a84ff, 18, 25);
    keyLight.position.set(3.2, 3.4, 4.2);
    scene.add(keyLight);

    const rimLight = new THREE.PointLight(0x5e5ce6, 14, 25);
    rimLight.position.set(-4.0, -2.5, 2.5);
    scene.add(rimLight);

    const topSpot = new THREE.DirectionalLight(0xffffff, 1.3);
    topSpot.position.set(0, 5, 4);
    scene.add(topSpot);

    // Center 3D Audio Stage Rig
    const rig = new THREE.Group();
    scene.add(rig);

    // Inner acoustic orb + wireframe shell
    const orbGeo = new THREE.IcosahedronGeometry(0.72, 3);
    const orbMat = new THREE.MeshPhysicalMaterial({
      color: 0x0a84ff,
      emissive: 0x0040a0,
      emissiveIntensity: 0.45,
      roughness: 0.14,
      metalness: 0.65,
      clearcoat: 1.0,
      clearcoatRoughness: 0.1,
      transparent: true,
      opacity: 0.92,
    });
    const orb = new THREE.Mesh(orbGeo, orbMat);
    rig.add(orb);

    const shellGeo = new THREE.IcosahedronGeometry(0.95, 2);
    const shellMat = new THREE.MeshBasicMaterial({
      color: 0x64d2ff,
      wireframe: true,
      transparent: true,
      opacity: 0.22,
    });
    const shell = new THREE.Mesh(shellGeo, shellMat);
    rig.add(shell);

    // Precision concentric gimbal rings
    const ringMat1 = new THREE.MeshStandardMaterial({
      color: 0xd0e4ff,
      emissive: 0x0a84ff,
      emissiveIntensity: 0.3,
      metalness: 0.88,
      roughness: 0.18,
    });
    const ring1 = new THREE.Mesh(new THREE.TorusGeometry(1.38, 0.022, 20, 120), ringMat1);
    ring1.rotation.x = Math.PI * 0.42;
    rig.add(ring1);

    const ringMat2 = new THREE.MeshStandardMaterial({
      color: 0xa8c8ff,
      emissive: 0x5e5ce6,
      emissiveIntensity: 0.25,
      metalness: 0.82,
      roughness: 0.24,
    });
    const ring2 = new THREE.Mesh(new THREE.TorusGeometry(1.76, 0.016, 16, 120), ringMat2);
    ring2.rotation.y = Math.PI * 0.28;
    ring2.rotation.x = -Math.PI * 0.3;
    rig.add(ring2);

    const ringMat3 = new THREE.MeshBasicMaterial({
      color: 0x0a84ff,
      transparent: true,
      opacity: 0.28,
    });
    const ring3 = new THREE.Mesh(new THREE.TorusGeometry(2.15, 0.008, 12, 120), ringMat3);
    ring3.rotation.x = Math.PI * 0.5;
    rig.add(ring3);

    // Two orbiting endpoint nodes (Speaker + Headset metaphor)
    const nodeGeo = new THREE.SphereGeometry(0.085, 24, 24);
    const nodeMatA = new THREE.MeshStandardMaterial({
      color: 0x30d158,
      emissive: 0x30d158,
      emissiveIntensity: 0.85,
      roughness: 0.2,
    });
    const nodeA = new THREE.Mesh(nodeGeo, nodeMatA);
    rig.add(nodeA);

    const nodeMatB = new THREE.MeshStandardMaterial({
      color: 0x64d2ff,
      emissive: 0x0a84ff,
      emissiveIntensity: 0.75,
      roughness: 0.2,
    });
    const nodeB = new THREE.Mesh(nodeGeo, nodeMatB);
    rig.add(nodeB);

    // 48 Radial 3D Sound Spectrum Bars in a single InstancedMesh draw call
    const BAR_COUNT = 48;
    const barGeo = new THREE.BoxGeometry(0.042, 0.34, 0.042);
    const barMat = new THREE.MeshStandardMaterial({
      color: 0x5ac8fa,
      emissive: 0x0a84ff,
      emissiveIntensity: 0.55,
      metalness: 0.5,
      roughness: 0.25,
      transparent: true,
      opacity: 0.88,
    });
    const spectrum = new THREE.InstancedMesh(barGeo, barMat, BAR_COUNT);
    rig.add(spectrum);
    const dummy = new THREE.Object3D();

    // 1,200 Spatial Sound Particles
    const PARTICLE_COUNT = 1200;
    const positions = new Float32Array(PARTICLE_COUNT * 3);
    const basePositions = new Float32Array(PARTICLE_COUNT * 3);
    for (let i = 0; i < PARTICLE_COUNT; i++) {
      const angle = (i / PARTICLE_COUNT) * Math.PI * 16;
      const radius = 2.2 + (i % 7) * 0.48 + Math.sin(i * 0.3) * 0.35;
      const x = Math.cos(angle) * radius;
      const y = ((i / PARTICLE_COUNT) - 0.5) * 7.5;
      const z = Math.sin(angle) * radius * 0.65 - 0.6;
      positions[i * 3] = x;
      positions[i * 3 + 1] = y;
      positions[i * 3 + 2] = z;
      basePositions[i * 3] = x;
      basePositions[i * 3 + 1] = y;
      basePositions[i * 3 + 2] = z;
    }
    const particleGeo = new THREE.BufferGeometry();
    particleGeo.setAttribute("position", new THREE.BufferAttribute(positions, 3));
    const particleTex = createParticleTexture();
    const particleMat = new THREE.PointsMaterial({
      size: 0.075,
      map: particleTex,
      color: 0x64d2ff,
      transparent: true,
      opacity: 0.65,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
    });
    const particles = new THREE.Points(particleGeo, particleMat);
    scene.add(particles);

    // Interactive state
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
      pulseBoost = lerp(pulseBoost, 0, 0.06);

      if (curMode === "scene") {
        targetAccent.setHex(curTheme === "dark" ? 0x30d158 : 0x28a745);
      } else if (curMode === "override") {
        targetAccent.setHex(curTheme === "dark" ? 0xff9f0a : 0xe08200);
      } else {
        targetAccent.setHex(curTheme === "dark" ? 0x0a84ff : 0x0066e0);
      }
      accentColor.lerp(targetAccent, 0.08);

      // Update theme-aware intensities and materials
      const isDark = curTheme === "dark";
      keyLight.color.copy(accentColor);
      orbMat.color.copy(accentColor);
      orbMat.emissive.copy(accentColor);
      orbMat.emissiveIntensity = isDark ? 0.5 + pulseBoost * 0.6 : 0.25 + pulseBoost * 0.4;
      barMat.emissive.copy(accentColor);
      barMat.color.copy(accentColor).lerp(new THREE.Color(0xffffff), isDark ? 0.35 : 0.15);
      ringMat1.emissive.copy(accentColor);
      ringMat3.color.copy(accentColor);
      particleMat.color.copy(accentColor).lerp(new THREE.Color(0xffffff), isDark ? 0.3 : 0.05);
      particleMat.opacity = isDark ? 0.68 : 0.42;
      particleMat.blending = isDark ? THREE.AdditiveBlending : THREE.NormalBlending;
      shellMat.opacity = isDark ? 0.22 : 0.18;

      smoothScroll = lerp(smoothScroll, targetScroll, 0.075);
      smoothPointerX = lerp(smoothPointerX, pointerX, 0.06);
      smoothPointerY = lerp(smoothPointerY, pointerY, 0.06);

      const kf = sampleKeyframes(smoothScroll);

      // Responsive offset clamping for narrower screens
      const mobileScale = window.innerWidth < 900 ? 0.35 : 1.0;
      rig.position.x = kf.x * mobileScale + smoothPointerX * 0.25;
      rig.position.y = kf.y - smoothPointerY * 0.18 + Math.sin(elapsed * 1.1) * 0.05;
      camera.position.z = kf.z;
      camera.position.x = smoothPointerX * 0.22;
      camera.position.y = -smoothPointerY * 0.14;
      camera.lookAt(rig.position.x * 0.25, rig.position.y * 0.25, 0);

      rig.rotation.x = kf.rotX + smoothPointerY * 0.16;
      rig.rotation.z = kf.rotZ - smoothPointerX * 0.14;
      rig.rotation.y = elapsed * 0.18 + smoothScroll * Math.PI * 1.4;

      const orbPulse = 1 + Math.sin(elapsed * 2.4) * 0.035 + pulseBoost * 0.14;
      orb.scale.setScalar(orbPulse);
      shell.rotation.y = -elapsed * 0.24;
      shell.rotation.x = elapsed * 0.15;

      ring1.rotation.z = elapsed * 0.35;
      ring2.rotation.z = -elapsed * 0.28;
      ring3.scale.setScalar(kf.spread * (1 + pulseBoost * 0.08));

      // Orbiting speaker & headset satellites
      const a1 = elapsed * 0.9;
      nodeA.position.set(Math.cos(a1) * 1.76, Math.sin(a1) * 0.72, Math.sin(a1) * 1.55);
      const a2 = -elapsed * 0.65 + Math.PI;
      nodeB.position.set(Math.cos(a2) * 1.38, Math.sin(a2) * 1.1, Math.sin(a2) * 0.8);

      // Update 48 radial frequency bars cleanly with zero allocations
      const quietFactor = smoothScroll > 0.65 && smoothScroll < 0.88 ? 0.45 : 1.0;
      for (let i = 0; i < BAR_COUNT; i++) {
        const theta = (i / BAR_COUNT) * Math.PI * 2;
        const r = 1.98 * kf.spread;
        const wave =
          Math.abs(Math.sin(elapsed * 3.1 + i * 0.45)) * 0.8 +
          Math.abs(Math.cos(elapsed * 1.9 - i * 0.28)) * 0.55 +
          pulseBoost * 1.35;
        const h = (0.32 + wave * 1.35) * quietFactor;
        dummy.position.set(Math.cos(theta) * r, 0, Math.sin(theta) * r);
        dummy.rotation.set(0, -theta, 0);
        dummy.scale.set(1, h, 1);
        dummy.updateMatrix();
        spectrum.setMatrixAt(i, dummy.matrix);
      }
      spectrum.instanceMatrix.needsUpdate = true;

      // Drift wave particles with scroll
      const posAttr = particleGeo.getAttribute("position") as THREE.BufferAttribute;
      const arr = posAttr.array as Float32Array;
      for (let i = 0; i < PARTICLE_COUNT; i++) {
        const idx = i * 3;
        const bx = basePositions[idx];
        const by = basePositions[idx + 1];
        const bz = basePositions[idx + 2];
        arr[idx] = bx + Math.sin(elapsed * 0.45 + by) * 0.14;
        arr[idx + 1] = ((by + smoothScroll * 3.6 + 3.75) % 7.5) - 3.75;
        arr[idx + 2] = bz + Math.cos(elapsed * 0.35 + bx) * 0.14;
      }
      posAttr.needsUpdate = true;
      particles.rotation.y = smoothScroll * 0.9 + elapsed * 0.04;

      renderer.render(scene, camera);
    };

    animate();

    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener("scroll", updateScrollTarget);
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("resize", onResize);
      particleTex.dispose();
      orbGeo.dispose();
      orbMat.dispose();
      shellGeo.dispose();
      shellMat.dispose();
      barGeo.dispose();
      barMat.dispose();
      particleGeo.dispose();
      particleMat.dispose();
      renderer.dispose();
      if (renderer.domElement.parentNode === container) {
        container.removeChild(renderer.domElement);
      }
    };
  }, []);

  return <div ref={containerRef} className="webgl-backdrop" aria-hidden="true" />;
}
