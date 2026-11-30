(() => {
  const WORKLET_CODE = `
class Pcm16CaptureProcessor extends AudioWorkletProcessor {
  constructor() {
    super();
    this.buf = new Int16Array(960);
    this.off = 0;
    this.readPos = 0;
    this.sumSq = 0;
  }
  process(inputs) {
    const ch = inputs[0] && inputs[0][0];
    if (!ch || !ch.length) return true;
    const ratio = sampleRate / 16000;
    while (this.readPos < ch.length) {
      const start = Math.floor(this.readPos);
      const end = Math.min(ch.length, Math.max(start + 1, Math.floor(this.readPos + ratio)));
      let acc = 0;
      for (let k = start; k < end; k++) acc += ch[k];
      const s = Math.max(-1, Math.min(1, acc / (end - start)));
      this.sumSq += s * s;
      this.buf[this.off++] = s < 0 ? s * 0x8000 : s * 0x7fff;
      if (this.off >= this.buf.length) {
        const rms = Math.sqrt(this.sumSq / this.buf.length);
        const copy = this.buf.slice(0);
        this.port.postMessage({ pcm: copy.buffer, rms }, [copy.buffer]);
        this.off = 0;
        this.sumSq = 0;
      }
      this.readPos += ratio;
    }
    this.readPos -= ch.length;
    return true;
  }
}
registerProcessor("pcm16-capture", Pcm16CaptureProcessor);
`;

  const SILENT_PCM960_B64 = (() => {
    let bin = "";
    for (let i = 0; i < 1920; i++) bin += "\x00";
    return btoa(bin);
  })();

  function bytesToBase64(bytes) {
    let bin = "";
    for (let i = 0; i < bytes.length; i++) {
      bin += String.fromCharCode(bytes[i]);
    }
    return btoa(bin);
  }

  function base64ToInt16(b64) {
    const bin = atob(b64);
    const len = bin.length - (bin.length % 2);
    const bytes = new Uint8Array(len);
    for (let i = 0; i < len; i++) {
      bytes[i] = bin.charCodeAt(i);
    }
    return new Int16Array(bytes.buffer);
  }

  function micConstraints() {
    return {
      audio: {
        echoCancellation: true,
        noiseSuppression: true,
        autoGainControl: false,
        voiceIsolation: true,
        channelCount: 1
      }
    };
  }

  window.__voiceAudioChunksReceived = 0;

  let audioCtx = null;
  let outGain = null;
  let outLimiter = null;
  let mediaStream = null;
  let pendingMicPromise = null;
  let micSourceNode = null;
  let workletNode = null;
  let zeroGainNode = null;
  let workletLoaded = false;
  let wakeLockSentinel = null;

  let currentGain = 1.0;
  let muted = false;
  let micMode = "near";
  let pttTalking = false;
  let captureActive = false;

  let nextPlayTime = 0;
  let aiSpeakingUntilMs = 0;
  let speechNormGain = 1.0;
  let listenDebounceTimer = null;
  const playingSources = new Set();

  let bargeHoldUntil = 0;
  let bargeStreak = 0;
  let pendingBargeFrames = [];
  let noiseFloor = 0.002;
  let speechOpenUntilMs = 0;
  let voiceOnsetStreak = 0;
  let preRollFrames = [];

  function setWaveScale(scaleVal) {
    const wave = document.getElementById("voice-wave");
    if (wave) {
      wave.style.setProperty("--mic-scale", String(scaleVal));
    }
  }

  async function acquireWakeLock() {
    if (!captureActive || wakeLockSentinel || !navigator.wakeLock?.request) return;
    try {
      wakeLockSentinel = await navigator.wakeLock.request("screen");
      wakeLockSentinel.addEventListener("release", () => {
        wakeLockSentinel = null;
      });
    } catch (_) {}
  }

  function releaseWakeLock() {
    if (!wakeLockSentinel) return;
    try { wakeLockSentinel.release(); } catch (_) {}
    wakeLockSentinel = null;
  }

  function ensureUnlockedAudioContext() {
    if (!audioCtx) {
      const Ctx = window.AudioContext || window.webkitAudioContext;
      if (Ctx) {
        try {
          audioCtx = new Ctx({ latencyHint: "interactive", sampleRate: 48000 });
        } catch (_) {
          audioCtx = new Ctx({ latencyHint: "interactive" });
        }
        outGain = audioCtx.createGain();
        outGain.gain.value = currentGain;
        outLimiter = audioCtx.createDynamicsCompressor();
        outLimiter.threshold.value = -10;
        outLimiter.knee.value = 8;
        outLimiter.ratio.value = 12;
        outLimiter.attack.value = 0.002;
        outLimiter.release.value = 0.12;
        outGain.connect(outLimiter);
        outLimiter.connect(audioCtx.destination);
        workletLoaded = false;
      }
    }
    if (audioCtx && audioCtx.state === "suspended") {
      audioCtx.resume().catch(() => {});
    }
    if (audioCtx && outGain) {
      try {
        const silent = audioCtx.createBuffer(1, 1, 24000);
        const s = audioCtx.createBufferSource();
        s.buffer = silent;
        s.connect(outGain);
        s.start(0);
      } catch (_) {}
    }
    return audioCtx;
  }

  function unlockGestureAndRequestMic(gainVal) {
    if (typeof gainVal === "number" && Number.isFinite(gainVal)) {
      currentGain = gainVal;
    }
    window.__voiceAudioChunksReceived = 0;
    noiseFloor = 0.002;
    speechOpenUntilMs = 0;
    voiceOnsetStreak = 0;
    preRollFrames = [];
    bargeHoldUntil = 0;
    bargeStreak = 0;
    pendingBargeFrames = [];
    captureActive = true;
    ensureUnlockedAudioContext();
    if (outGain) outGain.gain.value = currentGain;
    acquireWakeLock();
    pendingMicPromise = navigator.mediaDevices?.getUserMedia
      ? navigator.mediaDevices.getUserMedia(micConstraints()).catch(() => null)
      : Promise.resolve(null);
  }

  function flushPlayback() {
    if (listenDebounceTimer) {
      clearTimeout(listenDebounceTimer);
      listenDebounceTimer = null;
    }
    for (const src of playingSources) {
      try { src.stop(); } catch (_) {}
    }
    playingSources.clear();
    aiSpeakingUntilMs = 0;
    bargeStreak = 0;
    pendingBargeFrames = [];
    if (audioCtx) nextPlayTime = audioCtx.currentTime;
  }

  function enqueuePcm24(b64, onStart, onDrain) {
    window.__voiceAudioChunksReceived = (window.__voiceAudioChunksReceived || 0) + 1;
    const ctx = ensureUnlockedAudioContext();
    if (!ctx || !outGain) return;
    let pcm;
    try {
      pcm = base64ToInt16(b64);
    } catch (_) {
      return;
    }
    if (!pcm.length) return;
    if (listenDebounceTimer) {
      clearTimeout(listenDebounceTimer);
      listenDebounceTimer = null;
    }
    let sumSq = 0;
    for (let i = 0; i < pcm.length; i++) {
      const x = pcm[i] / 32768;
      sumSq += x * x;
    }
    const chunkRms = Math.sqrt(sumSq / pcm.length);
    if (chunkRms > 0.018) {
      const target = Math.max(0.28, Math.min(1.18, 0.115 / chunkRms));
      const alpha = target < speechNormGain ? 0.48 : 0.10;
      speechNormGain = speechNormGain * (1 - alpha) + target * alpha;
    }
    const buf = ctx.createBuffer(1, pcm.length, 24000);
    const ch = buf.getChannelData(0);
    for (let i = 0; i < pcm.length; i++) {
      const scaled = (pcm[i] / 32768) * speechNormGain;
      ch[i] = scaled > 0.65 || scaled < -0.65 ? Math.tanh(scaled) * 0.72 : scaled;
    }
    const src = ctx.createBufferSource();
    src.buffer = buf;
    src.connect(outGain);
    const isFresh = playingSources.size === 0 || nextPlayTime <= ctx.currentTime + 0.005;
    const startAt = isFresh ? ctx.currentTime + 0.09 : nextPlayTime;
    nextPlayTime = startAt + buf.duration;
    const remMs = Math.max(0, (nextPlayTime - ctx.currentTime) * 1000);
    aiSpeakingUntilMs = Math.max(aiSpeakingUntilMs, performance.now() + remMs + 340);
    playingSources.add(src);
    if (typeof onStart === "function") onStart();
    src.onended = () => {
      playingSources.delete(src);
      if (playingSources.size === 0 && captureActive) {
        if (listenDebounceTimer) clearTimeout(listenDebounceTimer);
        listenDebounceTimer = setTimeout(() => {
          listenDebounceTimer = null;
          if (playingSources.size === 0 && captureActive && typeof onDrain === "function") {
            onDrain();
          }
        }, 180);
      }
    };
    try { src.start(startAt); } catch (_) { playingSources.delete(src); }
  }

  async function startCapture(onFrameB64, onWarnKey) {
    if (mediaStream && workletNode) return;
    if (!window.isSecureContext && !navigator.mediaDevices?.getUserMedia) {
      if (captureActive && typeof onWarnKey === "function") onWarnKey("voiceInsecureOriginWarn");
      return;
    }
    const initPromise = pendingMicPromise;
    pendingMicPromise = null;
    const stream = initPromise
      ? await initPromise
      : (navigator.mediaDevices?.getUserMedia
        ? await navigator.mediaDevices.getUserMedia(micConstraints()).catch(() => null)
        : null);
    if (!stream) {
      const key = window.isSecureContext ? "voiceMicDeniedWarn" : "voiceInsecureOriginWarn";
      if (captureActive && typeof onWarnKey === "function") onWarnKey(key);
      return;
    }
    if (!captureActive) {
      stream.getTracks().forEach((tr) => tr.stop());
      return;
    }
    mediaStream = stream;
    const ctx = ensureUnlockedAudioContext();
    if (!ctx || !ctx.audioWorklet) return;
    try {
      if (!workletLoaded) {
        const blob = new Blob([WORKLET_CODE], { type: "application/javascript" });
        const modUrl = URL.createObjectURL(blob);
        try {
          await ctx.audioWorklet.addModule(modUrl);
          workletLoaded = true;
        } finally {
          URL.revokeObjectURL(modUrl);
        }
      }
      if (!captureActive) return;
      if (ctx.state === "suspended") {
        await ctx.resume().catch(() => {});
      }
      micSourceNode = ctx.createMediaStreamSource(mediaStream);
      workletNode = new AudioWorkletNode(ctx, "pcm16-capture", {
        numberOfInputs: 1,
        numberOfOutputs: 1,
        outputChannelCount: [1]
      });
      zeroGainNode = ctx.createGain();
      zeroGainNode.gain.value = 0;

      workletNode.port.onmessage = (ev) => {
        if (!captureActive || typeof onFrameB64 !== "function") return;
        const { pcm, rms } = ev.data || {};
        if (!pcm) return;
        const valRms = rms || 0;
        const nowMs = performance.now();
        const b64 = bytesToBase64(new Uint8Array(pcm));

        if (micMode === "ptt") {
          if (pttTalking) {
            setWaveScale((1 + Math.min(0.26, valRms * 2.8)).toFixed(3));
            onFrameB64(b64);
          } else {
            onFrameB64(SILENT_PCM960_B64);
          }
          return;
        }

        if (muted) return;

        const inSpeakerWindow = playingSources.size > 0 || nowMs < aiSpeakingUntilMs;
        if (inSpeakerWindow) {
          const bargeRms = micMode === "strict" ? 0.085 : 0.065;
          if (nowMs <= bargeHoldUntil) {
            if (valRms >= bargeRms) bargeHoldUntil = nowMs + 1400;
            onFrameB64(b64);
            return;
          }
          if (valRms >= bargeRms) {
            bargeStreak += 1;
            pendingBargeFrames.push(b64);
            if (bargeStreak >= 3) {
              bargeHoldUntil = nowMs + 1400;
              bargeStreak = 0;
              for (const pf of pendingBargeFrames) onFrameB64(pf);
              pendingBargeFrames = [];
              return;
            }
          } else {
            bargeStreak = 0;
            pendingBargeFrames = [];
          }
          onFrameB64(SILENT_PCM960_B64);
          return;
        }
        bargeStreak = 0;
        pendingBargeFrames = [];

        const minGateRms = micMode === "strict" ? 0.030 : 0.013;
        const snrMult = micMode === "strict" ? 3.2 : 2.6;
        const gateThr = Math.max(minGateRms, noiseFloor * snrMult);
        const holdMs = micMode === "strict" ? 650 : 780;

        if (nowMs <= speechOpenUntilMs) {
          if (valRms >= gateThr * 0.72) speechOpenUntilMs = nowMs + holdMs;
          setWaveScale((1 + Math.min(0.26, valRms * 2.8)).toFixed(3));
          onFrameB64(b64);
          return;
        }

        if (valRms >= gateThr) {
          voiceOnsetStreak += 1;
          if (voiceOnsetStreak >= 2) {
            speechOpenUntilMs = nowMs + holdMs;
            voiceOnsetStreak = 0;
            for (const pre of preRollFrames) onFrameB64(pre);
            preRollFrames = [];
            setWaveScale((1 + Math.min(0.26, valRms * 2.8)).toFixed(3));
            onFrameB64(b64);
            return;
          }
        } else {
          voiceOnsetStreak = 0;
          if (valRms < 0.035) {
            noiseFloor = valRms < noiseFloor
              ? noiseFloor * 0.85 + valRms * 0.15
              : Math.min(0.018, noiseFloor * 0.985 + valRms * 0.015);
          }
        }

        preRollFrames.push(b64);
        if (preRollFrames.length > 2) preRollFrames.shift();
        setWaveScale("1");
        onFrameB64(SILENT_PCM960_B64);
      };

      micSourceNode.connect(workletNode);
      workletNode.connect(zeroGainNode);
      zeroGainNode.connect(ctx.destination);
    } catch (_) {}
  }

  function stopHardware() {
    captureActive = false;
    flushPlayback();
    releaseWakeLock();
    if (pendingMicPromise) {
      pendingMicPromise.then((s) => s?.getTracks().forEach((tr) => tr.stop()));
      pendingMicPromise = null;
    }
    if (micSourceNode) {
      try { micSourceNode.disconnect(); } catch (_) {}
      micSourceNode = null;
    }
    if (workletNode) {
      try { workletNode.disconnect(); } catch (_) {}
      workletNode = null;
    }
    if (zeroGainNode) {
      try { zeroGainNode.disconnect(); } catch (_) {}
      zeroGainNode = null;
    }
    if (mediaStream) {
      mediaStream.getTracks().forEach((tr) => tr.stop());
      mediaStream = null;
    }
    setWaveScale("1");
  }

  document.addEventListener("visibilitychange", () => {
    if (captureActive && document.visibilityState === "visible") {
      acquireWakeLock();
      if (audioCtx && audioCtx.state === "suspended") {
        audioCtx.resume().catch(() => {});
      }
    }
  });

  window.__tunerAudioBridge = {
    unlockGestureAndRequestMic,
    startCapture,
    enqueuePcm24,
    flushPlayback,
    isPlaying: () => playingSources.size > 0,
    setGain: (g) => {
      currentGain = Number(g) || 1.0;
      if (outGain) outGain.gain.value = currentGain;
    },
    setCaptureState: (m, mode, ptt) => {
      muted = Boolean(m);
      micMode = mode || "near";
      pttTalking = Boolean(ptt);
      speechOpenUntilMs = 0;
      voiceOnsetStreak = 0;
      if (muted || (micMode === "ptt" && !pttTalking)) setWaveScale("1");
    },
    stopHardware
  };
})();
