(() => {
  "use strict";

  const I18N = {
    ko: {
      addFrameMemo: "+ 프레임 메모",
      frameNoteBanner: "│ f{f} 메모 표시 중 (라인 이동 시 숨김)",
      framePopTitle: "│ Frame #{f}",
      framePopBoxTitle: "│ Frame #{f} 선택 영역",
      framePopPlaceholder: "이 프레임에 대한 메모를 편하게 입력하세요...",
      framePopHint: "수정·질문 구분 없이 자연어로 작성 → 자동 저장",
      tlHint: "미리보기 드래그: 구간 선택 · 클릭/←→: 세로 라인(│) 1프레임 이동 · 영상 드래그: 영역 박스",
      rangeLaneTitle: "구간 메모 트랙 (각 구간 아래에 항상 표시)",
      rangeEmpty: "미리보기 필름스트립을 드래그하거나 [I] / [O]로 구간을 잡으면 여기에 표시됩니다",
      rangeIdleHint: "구간 바를 클릭하거나 필름스트립을 드래그하면 여기서 구간 메모를 바로 입력·수정합니다",
      rangePlaceholder: "이 구간에 대한 메모를 입력하세요...",
      rangeCount: "구간 {n}개",
      newRangeDefault: "",
    },
    en: {
      addFrameMemo: "+ Frame Note",
      frameNoteBanner: "│ f{f} note visible (hides on scrub)",
      framePopTitle: "│ Frame #{f}",
      framePopBoxTitle: "│ Frame #{f} Selected Region",
      framePopPlaceholder: "Write a note for this frame...",
      framePopHint: "Write naturally (question or edit) — saved automatically",
      tlHint: "Drag strip: select range · Click/←→: 1-frame scrub · Drag video: draw region box",
      rangeLaneTitle: "Range Notes Track (always visible under each range)",
      rangeEmpty: "Drag across the preview filmstrip or press [I] / [O] to add a range note",
      rangeIdleHint: "Click any range bar or drag across the preview strip to edit its note here",
      rangePlaceholder: "Write a note for this range...",
      rangeCount: "{n} ranges",
      newRangeDefault: "",
    },
  };

  const state = {
    lang: "ko",
    artifactPath: "",
    filename: "",
    rawUrl: "",
    metaUrl: "",
    stripUrl: "",
    fps: 24,
    duration: 0,
    totalFrames: 0,
    currentFrame: 0,
    zoom: 1,
    markInFrame: null,
    memos: [],
    activeMemoId: "",
    popoverDismissedFrame: null,
    drawingBox: null,
    scrubbing: null,
    trimDrag: null,
    nextSeq: 1,
    stripBlobUrl: null,
    headScrubbing: false,
  };

  const el = {
    video: document.getElementById("studio-video"),
    vpStage: document.getElementById("vp-stage"),
    stage: document.getElementById("video-box-stage"),
    overlay: document.getElementById("box-overlay"),
    vpBadge: document.getElementById("vp-frame-note-badge"),
    vpTc: document.getElementById("vp-timecode"),
    btnAddFrame: document.getElementById("btn-add-frame-memo"),
    fp: document.getElementById("frame-popover"),
    fpTitle: document.getElementById("fp-title"),
    fpInput: document.getElementById("fp-input"),
    fpHint: document.getElementById("fp-hint"),
    fpClose: document.getElementById("fp-close"),
    fpDelete: document.getElementById("fp-delete"),
    btnPlay: document.getElementById("btn-play"),
    btnPrev1: document.getElementById("btn-prev-1f"),
    btnNext1: document.getElementById("btn-next-1f"),
    btnPrev10: document.getElementById("btn-prev-10f"),
    btnNext10: document.getElementById("btn-next-10f"),
    btnIn: document.getElementById("btn-mark-in"),
    btnOut: document.getElementById("btn-mark-out"),
    btnZoomIn: document.getElementById("btn-zoom-in"),
    btnZoomOut: document.getElementById("btn-zoom-out"),
    zoomLabel: document.getElementById("zoom-label"),
    tlHint: document.getElementById("tl-hint"),
    tlScroll: document.getElementById("tl-scroll"),
    tlCanvas: document.getElementById("tl-canvas"),
    tickRuler: document.getElementById("tick-ruler"),
    filmstripStage: document.getElementById("filmstrip-stage"),
    filmstripImg: document.getElementById("filmstrip-img"),
    filmstripFallback: document.getElementById("filmstrip-fallback"),
    trimLayer: document.getElementById("trim-layer"),
    draftTrim: document.getElementById("draft-trim-box"),
    markersLayer: document.getElementById("frame-markers-layer"),
    playheadLine: document.getElementById("playhead-line"),
    playheadHead: document.getElementById("playhead-head"),
    rangeLaneTitle: document.getElementById("range-lane-title"),
    rangeLaneCount: document.getElementById("range-lane-count"),
    rangeLane: document.getElementById("range-lane"),
    rangeEditor: document.getElementById("range-editor"),
    reIdleHint: document.getElementById("re-idle-hint"),
    reBadge: document.getElementById("re-badge"),
    reInput: document.getElementById("re-input"),
    reDelete: document.getElementById("re-delete"),
  };

  function tr(key, vars) {
    const dict = I18N[state.lang] || I18N.ko;
    let out = dict[key] || I18N.en[key] || key;
    if (vars) {
      for (const [k, v] of Object.entries(vars)) {
        out = out.replace(`{${k}}`, String(v));
      }
    }
    return out;
  }

  function applyStaticLabels() {
    el.btnAddFrame.textContent = tr("addFrameMemo");
    el.fpInput.placeholder = tr("framePopPlaceholder");
    el.fpHint.textContent = tr("framePopHint");
    el.tlHint.textContent = tr("tlHint");
    el.rangeLaneTitle.textContent = tr("rangeLaneTitle");
    el.reInput.placeholder = tr("rangePlaceholder");
    el.reIdleHint.textContent = tr("rangeIdleHint");
  }

  function clampFrame(f) {
    const maxF = Math.max(0, state.totalFrames > 0 ? state.totalFrames - 1 : 0);
    return Math.max(0, Math.min(maxF, Math.round(f)));
  }

  function frameToTime(f) {
    return state.fps > 0 ? f / state.fps : 0;
  }

  function timeToFrame(t) {
    return clampFrame(Math.round(t * state.fps));
  }

  function formatTimecode(frame) {
    const fps = Math.max(1, Math.round(state.fps));
    const totalSec = Math.floor(frame / fps);
    const ff = frame % fps;
    const mm = Math.floor(totalSec / 60);
    const ss = totalSec % 60;
    const pad = (n) => String(n).padStart(2, "0");
    return `${pad(mm)}:${pad(ss)}:${pad(ff)}`;
  }

  function frameToPct(frame) {
    const denom = Math.max(1, state.totalFrames > 1 ? state.totalFrames - 1 : 1);
    return (clampFrame(frame) / denom) * 100;
  }

  function clientXToFrame(clientX) {
    const rect = el.filmstripStage.getBoundingClientRect();
    if (rect.width <= 0) return 0;
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    const maxF = Math.max(0, state.totalFrames > 1 ? state.totalFrames - 1 : 0);
    return clampFrame(Math.round(ratio * maxF));
  }

  function seekToFrame(frame, clearDismiss = true) {
    const target = clampFrame(frame);
    if (clearDismiss && target !== state.currentFrame) {
      state.popoverDismissedFrame = null;
    }
    state.currentFrame = target;
    if (el.video.readyState >= 1) {
      const t = frameToTime(target) + 0.001 / Math.max(1, state.fps);
      if (Number.isFinite(t)) {
        el.video.currentTime = Math.min(state.duration || t, Math.max(0, t));
      }
    }
    renderAll();
  }

  function syncOverlaySize() {
    const availW = Math.max(60, (el.vpStage.clientWidth || 320) - 20);
    const availH = Math.max(60, (el.vpStage.clientHeight || 200) - 16);
    const vw = el.video.videoWidth || 16;
    const vh = el.video.videoHeight || 9;
    const scale = Math.min(availW / vw, availH / vh);
    const fitW = Math.max(60, Math.floor(vw * scale));
    const fitH = Math.max(60, Math.floor(vh * scale));
    el.stage.style.width = `${fitW}px`;
    el.stage.style.height = `${fitH}px`;
    if (el.overlay.width !== fitW || el.overlay.height !== fitH) {
      el.overlay.width = fitW;
      el.overlay.height = fitH;
    }
  }

  function captureAnnotatedCrop(bbox) {
    try {
      const vw = el.video.videoWidth || 0;
      const vh = el.video.videoHeight || 0;
      if (vw <= 0 || vh <= 0) return null;
      const scale = Math.min(1, 720 / Math.max(vw, vh));
      const cw = Math.max(1, Math.round(vw * scale));
      const ch = Math.max(1, Math.round(vh * scale));
      const c = document.createElement("canvas");
      c.width = cw;
      c.height = ch;
      const ctx = c.getContext("2d");
      if (!ctx) return null;
      ctx.drawImage(el.video, 0, 0, cw, ch);
      if (bbox && bbox.length === 4) {
        const [x, y, w, h] = bbox;
        ctx.strokeStyle = "#ef4444";
        ctx.lineWidth = Math.max(2, Math.round(cw * 0.006));
        ctx.setLineDash([8, 5]);
        ctx.strokeRect(x * cw, y * ch, w * cw, h * ch);
        ctx.fillStyle = "rgba(239, 68, 68, 0.14)";
        ctx.fillRect(x * cw, y * ch, w * cw, h * ch);
      }
      return c.toDataURL("image/png");
    } catch (_) {
      return null;
    }
  }

  function emitMemosChanged() {
    if (!window.parent || window.parent === window) return;
    const payload = {
      type: "tuner_studio_memos_changed",
      artifact_path: state.artifactPath,
      active_memo_id: state.activeMemoId,
      memos: state.memos
        .filter((m) => (m.text || "").trim().length > 0)
        .map((m) => ({
          id: m.id,
          artifact_path: state.artifactPath,
          artifact_name: state.filename,
          plugin_kind: "video",
          kind: m.kind,
          loc_label: m.loc_label,
          text: m.text,
          frame: m.frame ?? null,
          start_frame: m.start_frame ?? null,
          end_frame: m.end_frame ?? null,
          fps: state.fps,
          start_tc: m.start_tc ?? null,
          end_tc: m.end_tc ?? null,
          bbox: m.bbox ?? null,
          crop_data_url: m.crop_data_url ?? null,
        })),
    };
    window.parent.postMessage(payload, window.location.origin);
  }

  function findFrameMemo(frame) {
    return state.memos.find((m) => m.kind === "frame" && m.frame === frame) || null;
  }

  function upsertFrameMemo(frame, bbox) {
    let m = findFrameMemo(frame);
    const tc = formatTimecode(frame);
    const crop = bbox ? captureAnnotatedCrop(bbox) : null;
    if (!m) {
      m = {
        id: `vf_${Date.now()}_${state.nextSeq++}`,
        kind: "frame",
        frame,
        start_tc: tc,
        loc_label: `│ f${frame}`,
        text: "",
        bbox: bbox || null,
        crop_data_url: crop,
      };
      state.memos.push(m);
    } else if (bbox) {
      m.bbox = bbox;
      m.crop_data_url = crop;
    }
    state.activeMemoId = m.id;
    state.popoverDismissedFrame = null;
    renderAll();
    el.fpInput.focus();
  }

  function createRangeMemo(startF, endF) {
    const sf = Math.min(clampFrame(startF), clampFrame(endF));
    const ef = Math.max(clampFrame(startF), clampFrame(endF));
    const m = {
      id: `vr_${Date.now()}_${state.nextSeq++}`,
      kind: "range",
      start_frame: sf,
      end_frame: ef,
      start_tc: formatTimecode(sf),
      end_tc: formatTimecode(ef),
      loc_label: `f${sf}–${ef}`,
      text: "",
    };
    state.memos.push(m);
    state.activeMemoId = m.id;
    renderAll();
    el.reInput.focus();
  }

  function deleteMemoById(id) {
    state.memos = state.memos.filter((m) => m.id !== id);
    if (state.activeMemoId === id) {
      state.activeMemoId = "";
    }
    renderAll();
    emitMemosChanged();
  }

  function renderOverlayCanvas() {
    syncOverlaySize();
    const ctx = el.overlay.getContext("2d");
    if (!ctx) return;
    const w = el.overlay.width;
    const h = el.overlay.height;
    ctx.clearRect(0, 0, w, h);

    const activeFrameMemo = findFrameMemo(state.currentFrame);
    const box = state.drawingBox || (activeFrameMemo && activeFrameMemo.bbox);
    if (!box) return;
    const [bx, by, bw, bh] = box;
    ctx.save();
    ctx.strokeStyle = "#ef4444";
    ctx.lineWidth = 2.5;
    ctx.setLineDash([7, 5]);
    ctx.fillStyle = "rgba(239, 68, 68, 0.14)";
    ctx.fillRect(bx * w, by * h, bw * w, bh * h);
    ctx.strokeRect(bx * w, by * h, bw * w, bh * h);
    ctx.restore();
  }

  function renderFramePopover() {
    const m = findFrameMemo(state.currentFrame);
    if (!m || state.popoverDismissedFrame === state.currentFrame) {
      el.fp.classList.add("hidden");
      el.vpBadge.classList.add("hidden");
      return;
    }
    el.vpBadge.textContent = tr("frameNoteBanner", { f: state.currentFrame });
    el.vpBadge.classList.remove("hidden");
    el.fp.classList.remove("hidden");
    el.fpTitle.textContent = m.bbox
      ? tr("framePopBoxTitle", { f: m.frame })
      : tr("framePopTitle", { f: m.frame });
    if (document.activeElement !== el.fpInput) {
      el.fpInput.value = m.text || "";
    }
    const sw = el.video.clientWidth || 320;
    const sh = el.video.clientHeight || 200;
    const popW = Math.min(290, sw - 16);
    if (m.bbox) {
      const [bx, by, bw] = m.bbox;
      let leftPx = (bx + bw) * sw + 12;
      if (leftPx + popW > sw - 6) {
        leftPx = Math.max(6, bx * sw - popW - 12);
      }
      const topPx = Math.max(6, Math.min(sh - 118, by * sh));
      el.fp.style.left = `${leftPx}px`;
      el.fp.style.top = `${topPx}px`;
      el.fp.style.right = "auto";
    } else {
      el.fp.style.left = "auto";
      el.fp.style.right = "10px";
      el.fp.style.top = "10px";
    }
  }

  function renderTickRuler() {
    el.tlCanvas.style.width = `${Math.round(state.zoom * 100)}%`;
    el.zoomLabel.textContent = `${state.zoom}x`;
    el.tickRuler.innerHTML = "";
    const stops = Math.max(4, Math.min(16, Math.round(6 * state.zoom)));
    const maxF = Math.max(0, state.totalFrames > 1 ? state.totalFrames - 1 : 0);
    for (let i = 0; i <= stops; i++) {
      const pct = (i / stops) * 100;
      const f = Math.round((i / stops) * maxF);
      const span = document.createElement("span");
      span.className = "tick-lbl" + (i === 0 ? " first" : i === stops ? " last" : "");
      span.style.left = `${pct}%`;
      span.textContent = `f${f}`;
      el.tickRuler.appendChild(span);
    }
  }

  function renderPlayheadAndMarkers() {
    const pct = frameToPct(state.currentFrame);
    el.playheadLine.style.left = `${pct}%`;
    el.playheadHead.textContent = `│ f${state.currentFrame}`;
    el.vpTc.textContent = `${formatTimecode(state.currentFrame)} · f${state.currentFrame} / ${state.totalFrames}`;
    el.btnPlay.textContent = el.video.paused ? "▶" : "⏸";

    el.markersLayer.innerHTML = "";
    for (const m of state.memos) {
      if (m.kind !== "frame") continue;
      const line = document.createElement("div");
      line.className = "frame-marker-line";
      line.style.left = `${frameToPct(m.frame)}%`;
      line.title = `f${m.frame}: ${m.text || ""}`;
      line.addEventListener("pointerdown", (ev) => {
        ev.stopPropagation();
        state.activeMemoId = m.id;
        state.popoverDismissedFrame = null;
        el.video.pause();
        seekToFrame(m.frame, false);
        el.fpInput.focus();
      });
      el.markersLayer.appendChild(line);
    }
  }

  function renderRanges() {
    const ranges = state.memos.filter((m) => m.kind === "range");
    el.rangeLaneCount.textContent = tr("rangeCount", { n: ranges.length });
    el.trimLayer.innerHTML = "";
    el.rangeLane.innerHTML = "";

    if (ranges.length === 0) {
      const empty = document.createElement("div");
      empty.className = "range-empty";
      empty.textContent = tr("rangeEmpty");
      el.rangeLane.appendChild(empty);
      el.rangeLane.style.height = "44px";
    } else {
      const rowsEnd = [];
      const rowHeight = 36;
      ranges.forEach((m, idx) => {
        const leftPct = frameToPct(m.start_frame);
        const rightPct = frameToPct(m.end_frame);
        const widthPct = Math.max(2.5, rightPct - leftPct);
        const alt = idx % 2 === 1;
        const isActive = state.activeMemoId === m.id;

        // Trim bracket on filmstrip
        const tb = document.createElement("div");
        tb.className = `trim-box${alt ? " alt" : ""}${isActive ? " active" : ""}`;
        tb.style.left = `${leftPct}%`;
        tb.style.width = `${widthPct}%`;
        tb.dataset.memoId = m.id;
        tb.addEventListener("pointerdown", (ev) => {
          if (ev.target.classList.contains("trim-handle")) return;
          ev.stopPropagation();
          state.activeMemoId = m.id;
          el.video.pause();
          seekToFrame(m.start_frame);
          el.reInput.focus();
        });

        for (const side of ["left", "right"]) {
          const h = document.createElement("div");
          h.className = `trim-handle ${side}`;
          h.addEventListener("pointerdown", (ev) => {
            ev.stopPropagation();
            el.video.pause();
            state.activeMemoId = m.id;
            state.trimDrag = { memoId: m.id, side };
            h.setPointerCapture(ev.pointerId);
          });
          tb.appendChild(h);
        }
        el.trimLayer.appendChild(tb);

        // Non-overlapping lane row
        let rowIdx = rowsEnd.findIndex((endP) => leftPct >= endP + 0.5);
        if (rowIdx === -1) {
          rowIdx = rowsEnd.length;
          rowsEnd.push(leftPct + widthPct);
        } else {
          rowsEnd[rowIdx] = leftPct + widthPct;
        }

        const bar = document.createElement("div");
        bar.className = `range-bar${alt ? " alt" : ""}${isActive ? " active" : ""}`;
        bar.style.left = `${leftPct}%`;
        bar.style.width = `${widthPct}%`;
        bar.style.top = `${5 + rowIdx * rowHeight}px`;
        bar.dataset.memoId = m.id;
        bar.innerHTML = `<span class="rb-tc mono">f${m.start_frame}–${m.end_frame}</span><span class="rb-txt"></span>`;
        bar.querySelector(".rb-txt").textContent = m.text || tr("rangePlaceholder");
        bar.addEventListener("click", () => {
          state.activeMemoId = m.id;
          el.video.pause();
          seekToFrame(m.start_frame);
          el.reInput.focus();
        });
        el.rangeLane.appendChild(bar);
      });
      el.rangeLane.style.height = `${Math.max(44, 8 + rowsEnd.length * rowHeight)}px`;
    }

    const activeRange = ranges.find((m) => m.id === state.activeMemoId) || null;
    if (activeRange) {
      el.rangeEditor.classList.remove("idle");
      const durF = Math.max(1, activeRange.end_frame - activeRange.start_frame + 1);
      el.reBadge.textContent = `f${activeRange.start_frame} ~ f${activeRange.end_frame} (${durF}f)`;
      if (document.activeElement !== el.reInput) {
        el.reInput.value = activeRange.text || "";
      }
    } else {
      el.rangeEditor.classList.add("idle");
    }
  }

  function renderAll() {
    renderTickRuler();
    renderPlayheadAndMarkers();
    renderRanges();
    renderOverlayCanvas();
    renderFramePopover();
    el.btnIn.classList.toggle("marked", state.markInFrame !== null);
  }

  async function buildFallbackClientFilmstrip() {
    const c = el.filmstripFallback;
    const cols = 12;
    c.width = cols * 120;
    c.height = 68;
    const ctx = c.getContext("2d");
    if (!ctx) return;
    ctx.fillStyle = "#0d1016";
    ctx.fillRect(0, 0, c.width, c.height);
    if (!state.rawUrl || !state.duration) return;

    const probeVid = document.createElement("video");
    probeVid.src = state.rawUrl;
    probeVid.muted = true;
    probeVid.preload = "auto";
    await new Promise((res) => {
      probeVid.onloadeddata = () => res();
      probeVid.onerror = () => res();
    });
    for (let i = 0; i < cols; i++) {
      const t = ((i + 0.5) / cols) * state.duration;
      await new Promise((res) => {
        const done = () => res();
        probeVid.onseeked = done;
        probeVid.onerror = done;
        try {
          probeVid.currentTime = t;
        } catch (_) {
          done();
        }
      });
      try {
        ctx.drawImage(probeVid, i * 120, 0, 120, 68);
      } catch (_) {}
    }
  }

  async function loadArtifact(initMsg) {
    state.lang = initMsg.lang === "en" ? "en" : "ko";
    applyStaticLabels();

    const pathChanged = state.artifactPath !== initMsg.artifact_path;
    state.artifactPath = initMsg.artifact_path || "";
    state.filename = initMsg.filename || "";
    state.rawUrl = initMsg.raw_url || "";
    state.metaUrl = initMsg.meta_url || "";
    state.stripUrl = initMsg.strip_url || "";
    state.memos = Array.isArray(initMsg.memos) ? initMsg.memos.map((m) => ({ ...m })) : [];
    state.activeMemoId = initMsg.active_memo_id || "";
    state.markInFrame = null;

    if (!pathChanged) {
      renderAll();
      return;
    }

    state.currentFrame = 0;
    state.popoverDismissedFrame = null;
    state.zoom = 1;
    el.video.src = state.rawUrl;
    el.filmstripImg.classList.add("hidden");
    el.filmstripFallback.classList.remove("hidden");

    if (state.metaUrl) {
      try {
        const r = await fetch(state.metaUrl, { credentials: "same-origin" });
        if (r.ok) {
          const meta = await r.json();
          if (meta.fps && meta.fps > 0) state.fps = meta.fps;
          if (meta.duration_secs && meta.duration_secs > 0) state.duration = meta.duration_secs;
          if (meta.total_frames && meta.total_frames > 0) state.totalFrames = meta.total_frames;
        }
      } catch (_) {}
    }

    if (state.stripUrl) {
      try {
        const sr = await fetch(state.stripUrl, { credentials: "same-origin" });
        if (sr.status === 200) {
          const blob = await sr.blob();
          if (state.stripBlobUrl) URL.revokeObjectURL(state.stripBlobUrl);
          state.stripBlobUrl = URL.createObjectURL(blob);
          el.filmstripImg.src = state.stripBlobUrl;
          el.filmstripImg.classList.remove("hidden");
          el.filmstripFallback.classList.add("hidden");
        } else {
          buildFallbackClientFilmstrip();
        }
      } catch (_) {
        buildFallbackClientFilmstrip();
      }
    }
    renderAll();
  }

  function focusMemoById(memoId) {
    const m = state.memos.find((x) => x.id === memoId);
    if (!m) return;
    state.activeMemoId = m.id;
    state.popoverDismissedFrame = null;
    el.video.pause();
    if (m.kind === "frame" && typeof m.frame === "number") {
      seekToFrame(m.frame, false);
      el.fpInput.focus();
    } else if (m.kind === "range" && typeof m.start_frame === "number") {
      seekToFrame(m.start_frame, false);
      el.reInput.focus();
    }
  }

  // Video events
  el.video.addEventListener("loadedmetadata", () => {
    if (Number.isFinite(el.video.duration) && el.video.duration > 0) {
      state.duration = el.video.duration;
      if (state.totalFrames <= 0) {
        state.totalFrames = Math.max(1, Math.round(state.duration * state.fps));
      }
    }
    syncOverlaySize();
    renderAll();
  });

  el.video.addEventListener("timeupdate", () => {
    if (!el.video.paused) {
      state.currentFrame = timeToFrame(el.video.currentTime);
      renderPlayheadAndMarkers();
      renderOverlayCanvas();
      renderFramePopover();
    }
  });
  el.video.addEventListener("play", () => { el.btnPlay.textContent = "⏸"; });
  el.video.addEventListener("pause", () => {
    state.currentFrame = timeToFrame(el.video.currentTime);
    renderAll();
  });
  window.addEventListener("resize", () => renderAll());

  // Box drawing on video overlay
  let boxOrigin = null;
  el.overlay.addEventListener("pointerdown", (ev) => {
    const rect = el.overlay.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    el.video.pause();
    el.overlay.setPointerCapture(ev.pointerId);
    boxOrigin = {
      x: Math.max(0, Math.min(1, (ev.clientX - rect.left) / rect.width)),
      y: Math.max(0, Math.min(1, (ev.clientY - rect.top) / rect.height)),
    };
    state.drawingBox = [boxOrigin.x, boxOrigin.y, 0, 0];
  });

  el.overlay.addEventListener("pointermove", (ev) => {
    if (!boxOrigin) return;
    const rect = el.overlay.getBoundingClientRect();
    const cx = Math.max(0, Math.min(1, (ev.clientX - rect.left) / rect.width));
    const cy = Math.max(0, Math.min(1, (ev.clientY - rect.top) / rect.height));
    state.drawingBox = [
      Math.min(boxOrigin.x, cx),
      Math.min(boxOrigin.y, cy),
      Math.abs(cx - boxOrigin.x),
      Math.abs(cy - boxOrigin.y),
    ];
    renderOverlayCanvas();
  });

  el.overlay.addEventListener("pointerup", () => {
    if (!boxOrigin) return;
    const box = state.drawingBox;
    boxOrigin = null;
    state.drawingBox = null;
    if (box && box[2] >= 0.03 && box[3] >= 0.03) {
      upsertFrameMemo(state.currentFrame, box);
    } else {
      renderOverlayCanvas();
    }
  });

  // Pure vertical-line scrubbing on the red playhead handle
  el.playheadHead.addEventListener("pointerdown", (ev) => {
    ev.stopPropagation();
    el.video.pause();
    state.headScrubbing = true;
    el.playheadHead.setPointerCapture(ev.pointerId);
  });
  el.playheadHead.addEventListener("pointermove", (ev) => {
    if (!state.headScrubbing) return;
    ev.stopPropagation();
    seekToFrame(clientXToFrame(ev.clientX));
  });

  // Filmstrip drag (scrub OR range creation) & trim handle resizing
  el.filmstripStage.addEventListener("pointerdown", (ev) => {
    el.video.pause();
    const startX = ev.clientX;
    const startF = clientXToFrame(startX);
    state.scrubbing = { startX, startF, curF: startF, isRange: false };
    el.filmstripStage.setPointerCapture(ev.pointerId);
    seekToFrame(startF);
  });

  el.filmstripStage.addEventListener("pointermove", (ev) => {
    if (state.headScrubbing) {
      seekToFrame(clientXToFrame(ev.clientX));
      return;
    }
    if (state.trimDrag) {
      const m = state.memos.find((x) => x.id === state.trimDrag.memoId);
      if (!m) return;
      const f = clientXToFrame(ev.clientX);
      if (state.trimDrag.side === "left") {
        m.start_frame = Math.min(f, m.end_frame);
      } else {
        m.end_frame = Math.max(f, m.start_frame);
      }
      m.start_tc = formatTimecode(m.start_frame);
      m.end_tc = formatTimecode(m.end_frame);
      m.loc_label = `f${m.start_frame}–${m.end_frame}`;
      seekToFrame(f);
      emitMemosChanged();
      return;
    }
    if (!state.scrubbing) return;
    const curF = clientXToFrame(ev.clientX);
    state.scrubbing.curF = curF;
    if (Math.abs(ev.clientX - state.scrubbing.startX) >= 8) {
      state.scrubbing.isRange = true;
      const sf = Math.min(state.scrubbing.startF, curF);
      const ef = Math.max(state.scrubbing.startF, curF);
      el.draftTrim.classList.remove("hidden");
      el.draftTrim.style.left = `${frameToPct(sf)}%`;
      el.draftTrim.style.width = `${Math.max(1.5, frameToPct(ef) - frameToPct(sf))}%`;
    }
    seekToFrame(curF);
  });

  window.addEventListener("pointerup", () => {
    state.headScrubbing = false;
    if (state.trimDrag) {
      state.trimDrag = null;
      emitMemosChanged();
    }
    if (state.scrubbing) {
      const s = state.scrubbing;
      state.scrubbing = null;
      el.draftTrim.classList.add("hidden");
      if (s.isRange && s.startF !== s.curF) {
        createRangeMemo(s.startF, s.curF);
      }
    }
  });

  // Buttons & Inputs
  el.btnAddFrame.addEventListener("click", () => {
    el.video.pause();
    upsertFrameMemo(state.currentFrame, null);
  });
  el.fpInput.addEventListener("input", () => {
    const m = findFrameMemo(state.currentFrame);
    if (!m) return;
    m.text = el.fpInput.value;
    emitMemosChanged();
  });
  el.fpClose.addEventListener("click", () => {
    const m = findFrameMemo(state.currentFrame);
    if (m && !(m.text || "").trim()) {
      deleteMemoById(m.id);
    } else {
      state.popoverDismissedFrame = state.currentFrame;
      renderFramePopover();
    }
  });
  el.fpDelete.addEventListener("click", () => {
    const m = findFrameMemo(state.currentFrame);
    if (m) deleteMemoById(m.id);
  });

  el.reInput.addEventListener("input", () => {
    const m = state.memos.find((x) => x.id === state.activeMemoId && x.kind === "range");
    if (!m) return;
    m.text = el.reInput.value;
    renderRanges();
    emitMemosChanged();
  });
  el.reDelete.addEventListener("click", () => {
    if (state.activeMemoId) deleteMemoById(state.activeMemoId);
  });

  el.btnPlay.addEventListener("click", () => {
    if (el.video.paused) el.video.play();
    else el.video.pause();
  });
  el.btnPrev1.addEventListener("click", () => { el.video.pause(); seekToFrame(state.currentFrame - 1); });
  el.btnNext1.addEventListener("click", () => { el.video.pause(); seekToFrame(state.currentFrame + 1); });
  el.btnPrev10.addEventListener("click", () => { el.video.pause(); seekToFrame(state.currentFrame - 10); });
  el.btnNext10.addEventListener("click", () => { el.video.pause(); seekToFrame(state.currentFrame + 10); });
  el.btnIn.addEventListener("click", () => {
    state.markInFrame = state.currentFrame;
    renderAll();
  });
  el.btnOut.addEventListener("click", () => {
    const startF = state.markInFrame !== null ? state.markInFrame : Math.max(0, state.currentFrame - 12);
    state.markInFrame = null;
    createRangeMemo(startF, state.currentFrame);
  });
  el.btnZoomIn.addEventListener("click", () => {
    state.zoom = Math.min(8, state.zoom * 2);
    renderAll();
  });
  el.btnZoomOut.addEventListener("click", () => {
    state.zoom = Math.max(1, state.zoom / 2);
    renderAll();
  });

  window.addEventListener("keydown", (ev) => {
    const tag = (document.activeElement && document.activeElement.tagName) || "";
    if (tag === "TEXTAREA" || tag === "INPUT") return;
    if (ev.key === "ArrowLeft") {
      ev.preventDefault();
      el.video.pause();
      seekToFrame(state.currentFrame - (ev.shiftKey ? 10 : 1));
    } else if (ev.key === "ArrowRight") {
      ev.preventDefault();
      el.video.pause();
      seekToFrame(state.currentFrame + (ev.shiftKey ? 10 : 1));
    } else if (ev.key === " ") {
      ev.preventDefault();
      if (el.video.paused) el.video.play();
      else el.video.pause();
    } else if (ev.key === "i" || ev.key === "I") {
      state.markInFrame = state.currentFrame;
      renderAll();
    } else if (ev.key === "o" || ev.key === "O") {
      const startF = state.markInFrame !== null ? state.markInFrame : Math.max(0, state.currentFrame - 12);
      state.markInFrame = null;
      createRangeMemo(startF, state.currentFrame);
    }
  });

  // Host <-> Plugin message bus
  window.addEventListener("message", (ev) => {
    if (ev.origin !== window.location.origin) return;
    const msg = ev.data;
    if (!msg || typeof msg !== "object") return;
    if (msg.type === "tuner_studio_init") {
      loadArtifact(msg);
    } else if (msg.type === "tuner_studio_focus" && msg.memo_id) {
      focusMemoById(msg.memo_id);
    } else if (msg.type === "tuner_studio_sync_memos" && Array.isArray(msg.memos)) {
      state.memos = msg.memos.map((m) => ({ ...m }));
      if (!state.memos.some((m) => m.id === state.activeMemoId)) {
        state.activeMemoId = "";
      }
      renderAll();
    }
  });

  applyStaticLabels();
  if (window.parent && window.parent !== window) {
    window.parent.postMessage({ type: "tuner_studio_ready" }, window.location.origin);
  }
})();
