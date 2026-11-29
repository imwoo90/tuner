import { escapeHtml, renderMarkdown } from "/dashboard/assets/markdown.js";
import { t, onLangChange } from "/dashboard/assets/i18n.js";

const PROVIDERS = ["antigravity", "claude", "codex"];

export function createOfficeController({
  apiFetch,
  getSessions,
  onOpenSessionInChat,
  onRefreshSessions,
  onExitVoiceIfActive
}) {
  const els = {
    btnOffice: document.getElementById("btn-office"),
    btnOfficeBadge: document.getElementById("office-active-badge"),
    stage: document.getElementById("office-stage"),
    summaryPill: document.getElementById("office-summary-pill"),
    btnBackChat: document.getElementById("btn-office-close"),
    floorWrap: document.getElementById("office-floor-wrap"),
    commSvg: document.getElementById("office-comm-svg"),
    linkPills: document.getElementById("office-link-pills"),
    desksGrid: document.getElementById("office-desks-grid"),
    drawer: document.getElementById("office-desk-drawer"),
    drawerTitle: document.getElementById("office-drawer-title"),
    drawerSub: document.getElementById("office-drawer-sub"),
    drawerRooms: document.getElementById("office-drawer-rooms"),
    drawerFeed: document.getElementById("office-drawer-feed"),
    drawerInput: document.getElementById("office-quick-input"),
    drawerSend: document.getElementById("btn-office-quick-send"),
    drawerOpenFull: document.getElementById("btn-office-open-chat"),
    drawerClose: document.getElementById("btn-office-drawer-close"),
    sidebarStrip: document.getElementById("sidebar-bot-strip")
  };

  const modelCatalogCache = new Map();
  let state = {
    open: false,
    desks: [],
    links: [],
    rooms: {},
    selectedBotFilter: "all",
    confirmRetireId: null,
    inspectedBotId: null,
    inspectedSessionKey: null,
    inspectedMessages: [],
    inspectedStreams: new Map()
  };

  function getBots() {
    return state.desks.map((d) => d.bot);
  }

  function findBot(botId) {
    return state.desks.find((d) => d.bot.id === botId)?.bot || null;
  }

  async function ensureProviderModels(prov) {
    if (modelCatalogCache.has(prov)) return modelCatalogCache.get(prov);
    try {
      const r = await apiFetch(`/dashboard/api/models?provider=${encodeURIComponent(prov)}`);
      if (!r.ok) return [];
      const d = await r.json();
      const list = Array.isArray(d.models) ? d.models : [];
      modelCatalogCache.set(prov, list);
      return list;
    } catch (_) {
      return [];
    }
  }

  async function refreshState() {
    try {
      const r = await apiFetch("/dashboard/api/office/state");
      if (!r.ok) return;
      const d = await r.json();
      state.desks = d.desks || [];
      state.links = d.links || [];
      state.rooms = d.rooms || {};
      const neededProvs = new Set(state.desks.map((x) => x.bot.provider || "antigravity"));
      await Promise.all(Array.from(neededProvs).map((p) => ensureProviderModels(p)));
      renderHeaderBadge();
      renderSidebarStrip();
      if (state.open) {
        renderFloor();
        if (state.inspectedBotId || state.inspectedSessionKey) {
          renderDrawerHeaderAndRooms();
        }
      }
    } catch (_) {}
  }

  function renderHeaderBadge() {
    const totalTopics = state.desks.reduce((acc, d) => acc + (d.active_count || 0), 0);
    const attnCnt = state.desks.reduce((acc, d) => acc + (d.attention_keys?.length || 0), 0);
    if (els.btnOfficeBadge) {
      if (attnCnt > 0) {
        els.btnOfficeBadge.textContent = `!${attnCnt}`;
        els.btnOfficeBadge.className = "office-hdr-badge attn";
      } else if (totalTopics > 0) {
        els.btnOfficeBadge.textContent = `${totalTopics}`;
        els.btnOfficeBadge.className = "office-hdr-badge active";
      } else {
        els.btnOfficeBadge.textContent = `${state.desks.length}`;
        els.btnOfficeBadge.className = "office-hdr-badge";
      }
    }
    if (els.summaryPill) {
      els.summaryPill.textContent = t("officeSummaryStatus", {
        parts: state.desks.length,
        topics: totalTopics,
        attn: attnCnt
      });
    }
  }

  function renderSidebarStrip() {
    if (!els.sidebarStrip) return;
    els.sidebarStrip.innerHTML = "";
    if (state.desks.length <= 1) {
      els.sidebarStrip.classList.add("hidden");
      return;
    }
    els.sidebarStrip.classList.remove("hidden");

    const allBtn = document.createElement("button");
    allBtn.type = "button";
    allBtn.className = `bot-strip-chip${state.selectedBotFilter === "all" ? " active" : ""}`;
    allBtn.dataset.botFilter = "all";
    allBtn.textContent = t("botFilterAll");
    allBtn.addEventListener("click", () => {
      state.selectedBotFilter = "all";
      renderSidebarStrip();
      onRefreshSessions?.();
    });
    els.sidebarStrip.appendChild(allBtn);

    for (const d of state.desks) {
      const b = d.bot;
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = `bot-strip-chip${state.selectedBotFilter === b.id ? " active" : ""}${d.seated ? " working" : ""}`;
      chip.dataset.botFilter = b.id;
      chip.title = `${b.name} (@${b.id}) — ${b.role}`;
      const cntTxt = d.active_count > 0 ? ` (${d.active_count})` : "";
      const dot = d.needs_attention
        ? `<span class="bot-chip-attn">!</span>`
        : (d.seated ? `<span class="pulse-dot"></span>` : "");
      chip.innerHTML = `<span>${escapeHtml(b.avatar)}</span><span>${escapeHtml(b.name)}${escapeHtml(cntTxt)}</span>${dot}`;
      chip.addEventListener("click", () => {
        state.selectedBotFilter = b.id;
        renderSidebarStrip();
        onRefreshSessions?.();
      });
      els.sidebarStrip.appendChild(chip);
    }
  }

  async function patchPartModel(botId, patchBody) {
    const r = await apiFetch(`/dashboard/api/office/bots/${encodeURIComponent(botId)}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(patchBody)
    });
    if (r.ok) {
      await refreshState();
    }
  }

  function buildPartModelSelects(bot) {
    const wrap = document.createElement("div");
    wrap.className = "part-model-controls";
    wrap.addEventListener("click", (ev) => ev.stopPropagation());

    const provSel = document.createElement("select");
    provSel.className = "chip-select part-prov-select mono";
    provSel.dataset.partProv = bot.id;
    for (const p of PROVIDERS) {
      const opt = document.createElement("option");
      opt.value = p;
      opt.textContent = p;
      opt.selected = p === bot.provider;
      provSel.appendChild(opt);
    }

    const modSel = document.createElement("select");
    modSel.className = "chip-select part-model-select mono";
    modSel.dataset.partModel = bot.id;
    const entries = modelCatalogCache.get(bot.provider) || [];
    const names = entries.map((e) => e.model);
    if (bot.model && !names.includes(bot.model)) {
      names.unshift(bot.model);
    }
    for (const m of names) {
      const opt = document.createElement("option");
      opt.value = m;
      opt.textContent = m.replace(/^antigravity-/, "");
      opt.selected = m === bot.model;
      modSel.appendChild(opt);
    }

    provSel.addEventListener("change", async () => {
      const nextProv = provSel.value;
      const list = await ensureProviderModels(nextProv);
      const firstModel = list[0]?.model || "";
      await patchPartModel(bot.id, {
        provider: nextProv,
        model: firstModel || undefined
      });
    });

    modSel.addEventListener("change", async () => {
      await patchPartModel(bot.id, { model: modSel.value });
    });

    wrap.appendChild(provSel);
    wrap.appendChild(modSel);
    return wrap;
  }

  function buildRetireButton(bot) {
    const btn = document.createElement("button");
    btn.type = "button";
    const isConfirm = state.confirmRetireId === bot.id;
    btn.className = `part-retire-btn${isConfirm ? " confirm" : ""}`;
    btn.dataset.retirePart = bot.id;
    btn.title = t("officeRetirePartTitle");
    btn.textContent = isConfirm ? t("officeRetireConfirmBtn") : "×";
    btn.addEventListener("click", async (ev) => {
      ev.stopPropagation();
      if (state.confirmRetireId !== bot.id) {
        state.confirmRetireId = bot.id;
        renderFloor();
        setTimeout(() => {
          if (state.confirmRetireId === bot.id) {
            state.confirmRetireId = null;
            if (state.open) renderFloor();
          }
        }, 3200);
        return;
      }
      state.confirmRetireId = null;
      const r = await apiFetch(`/dashboard/api/office/bots/${encodeURIComponent(bot.id)}`, {
        method: "DELETE"
      });
      if (r.ok) {
        if (state.selectedBotFilter === bot.id) state.selectedBotFilter = "all";
        if (state.inspectedBotId === bot.id) closeDeskDrawer();
        await refreshState();
        onRefreshSessions?.();
      }
    });
    return btn;
  }

  function buildWorkingSeatPod(bot, seat) {
    const pod = document.createElement("div");
    const isExec = Boolean(bot.is_secretary);
    pod.className = `seat-pod ${isExec ? "working-exec" : "working"}${seat.needs_attention ? " has-attn" : ""}`;
    pod.dataset.seatAnchor = `${bot.id}:${seat.session_key}`;
    pod.dataset.sessionKey = seat.session_key;

    const prefix = seat.needs_attention ? "❗ " : (seat.transport === "tg" ? "✈️ " : "● ");
    const subLabel = seat.needs_attention
      ? t("officeNeedsOwnerBadge")
      : (seat.preview && seat.preview !== seat.title ? seat.preview : (seat.transport === "tg" ? "Telegram" : "Web"));

    pod.innerHTML = `
      <div class="seat-topic-bubble${isExec ? " exec" : ""}${seat.needs_attention ? " attn" : ""}" title="${escapeHtml(seat.title)}">
        ${escapeHtml(prefix + seat.title)}
      </div>
      <div class="seat-mini-desk">
        <div class="seat-mini-mon"></div>
        <div class="seat-mini-kbd"></div>
      </div>
      <div class="seat-worker-avatar">${escapeHtml(bot.avatar)}</div>
      <div class="seat-sub-chip" title="${escapeHtml(subLabel)}">${escapeHtml(subLabel)}</div>
    `;
    pod.addEventListener("click", (ev) => {
      ev.stopPropagation();
      openDeskDrawer(bot.id, seat.session_key);
    });
    return pod;
  }

  function buildEmptySeatPod(bot) {
    const pod = document.createElement("div");
    pod.className = "seat-pod empty";
    pod.innerHTML = `
      <div class="seat-topic-bubble idle">${escapeHtml(t("officeEmptySeatLabel"))}</div>
      <div class="seat-mini-desk"><div class="seat-mini-mon"></div></div>
      <div class="seat-empty-chair"></div>
      <div class="seat-sub-chip">${escapeHtml(t("officeEmptySeatSub"))}</div>
    `;
    pod.addEventListener("click", (ev) => {
      ev.stopPropagation();
      openDeskDrawer(bot.id, null);
    });
    return pod;
  }

  function buildPartZoneEl(d) {
    const b = d.bot;
    const seats = Array.isArray(d.seats) ? d.seats : [];
    const isExec = Boolean(b.is_secretary);
    const zone = document.createElement("section");
    zone.className = `part-zone ${d.seated ? (isExec ? "active-exec" : "active-team") : "idle-team"}${d.needs_attention ? " has-attn" : ""}`;
    zone.dataset.botId = b.id;
    zone.dataset.deskId = b.id;
    zone.dataset.partZone = b.id;
    zone.dataset.seated = d.seated ? "true" : "false";

    const hdr = document.createElement("header");
    hdr.className = "part-hdr";

    const left = document.createElement("div");
    left.className = "part-title-grp";
    const memTag = isExec ? t("officeExecSharedTag") : t("officePartSharedTag");
    left.innerHTML = `
      <span class="part-icon">${escapeHtml(b.avatar)}</span>
      <div class="part-name-wrap">
        <span class="part-name">${escapeHtml(b.name)}</span>
        <span class="part-handle mono">@${escapeHtml(b.id)}</span>
      </div>
      <span class="shared-mem-tag">${escapeHtml(memTag)}</span>
    `;

    const right = document.createElement("div");
    right.className = "part-meta-right";
    const cntSpan = document.createElement("span");
    cntSpan.className = `seat-count ${d.seated ? (isExec ? "exec" : "") : "zero"}`;
    cntSpan.textContent = d.seated
      ? t("officePartSeatedCount", { count: seats.length })
      : t("officePartIdleCount");
    right.appendChild(cntSpan);
    right.appendChild(buildPartModelSelects(b));
    if (!isExec) {
      right.appendChild(buildRetireButton(b));
    }

    hdr.appendChild(left);
    hdr.appendChild(right);
    hdr.addEventListener("click", () => {
      openDeskDrawer(b.id, d.attention_keys?.[0] || d.active_session_keys?.[0] || null);
    });
    zone.appendChild(hdr);

    const row = document.createElement("div");
    row.className = "part-seats-row";
    for (const s of seats) {
      row.appendChild(buildWorkingSeatPod(b, s));
    }
    const emptyCount = seats.length === 0 ? 2 : 1;
    for (let i = 0; i < emptyCount; i += 1) {
      row.appendChild(buildEmptySeatPod(b));
    }
    zone.appendChild(row);
    return zone;
  }

  function renderFloor() {
    if (!els.desksGrid) return;
    els.desksGrid.innerHTML = "";

    const execDesk = state.desks.find((d) => d.bot.is_secretary) || state.desks[0];
    const teamDesks = state.desks.filter((d) => d !== execDesk);

    if (execDesk) {
      els.desksGrid.appendChild(buildPartZoneEl(execDesk));
    }

    if (teamDesks.length > 0) {
      const subGrid = document.createElement("div");
      subGrid.className = "part-specialists-grid";
      for (const td of teamDesks) {
        subGrid.appendChild(buildPartZoneEl(td));
      }
      els.desksGrid.appendChild(subGrid);
    } else {
      const note = document.createElement("div");
      note.className = "office-solo-hint muted";
      note.textContent = t("officeAutoSpinOffHint");
      els.desksGrid.appendChild(note);
    }

    requestAnimationFrame(() => renderCommLinks());
  }

  function renderCommLinks() {
    if (!els.commSvg || !els.floorWrap || !els.linkPills) return;
    els.commSvg.innerHTML = "";
    els.linkPills.innerHTML = "";
    if (!state.open || !state.links.length) return;

    const wrapRect = els.floorWrap.getBoundingClientRect();
    if (wrapRect.width < 20 || wrapRect.height < 20) return;
    els.commSvg.setAttribute("viewBox", `0 0 ${wrapRect.width} ${wrapRect.height}`);

    const resolveAnchor = (actorId, sk, preferBottom) => {
      const bid = actorId === "owner" ? "default" : actorId;
      const seatEl = els.desksGrid.querySelector(`[data-seat-anchor="${CSS.escape(`${bid}:${sk}`)}"]`);
      const zoneEl = els.desksGrid.querySelector(`[data-part-zone="${CSS.escape(bid)}"]`);
      const target = seatEl || zoneEl;
      if (!target) return null;
      const r = target.getBoundingClientRect();
      const zRect = (zoneEl || target).getBoundingClientRect();
      return {
        x: r.left - wrapRect.left + r.width / 2,
        y: preferBottom ? (r.bottom - wrapRect.top) : (r.top - wrapRect.top),
        zoneTop: zRect.top - wrapRect.top,
        zoneBottom: zRect.bottom - wrapRect.top
      };
    };

    state.links.forEach((lnk, idx) => {
      const fromId = lnk.from_actor === "owner" ? "default" : lnk.from_actor;
      if (fromId === lnk.to_bot) return;
      const a1 = resolveAnchor(fromId, lnk.session_key, true);
      const a2 = resolveAnchor(lnk.to_bot, lnk.session_key, false);
      if (!a1 || !a2) return;

      const downward = a1.zoneBottom <= a2.zoneTop + 8;
      const upward = a2.zoneBottom <= a1.zoneTop + 8;
      let dPath = "";
      let pillX = (a1.x + a2.x) / 2;
      let pillY = (a1.y + a2.y) / 2;

      if (downward || upward) {
        const yStart = downward ? a1.y : a1.zoneTop;
        const yEnd = downward ? a2.y : a2.zoneBottom;
        const corridorY = downward
          ? (a1.zoneBottom + a2.zoneTop) / 2 + (idx % 2) * 8 - 4
          : (a2.zoneBottom + a1.zoneTop) / 2 + (idx % 2) * 8 - 4;
        dPath = `M ${a1.x.toFixed(1)} ${yStart.toFixed(1)} L ${a1.x.toFixed(1)} ${corridorY.toFixed(1)} L ${a2.x.toFixed(1)} ${corridorY.toFixed(1)} L ${a2.x.toFixed(1)} ${yEnd.toFixed(1)}`;
        pillY = corridorY;
      } else {
        const corridorY = Math.max(14, Math.min(a1.zoneTop, a2.zoneTop) - 18 - (idx % 2) * 12);
        dPath = `M ${a1.x.toFixed(1)} ${a1.zoneTop.toFixed(1)} L ${a1.x.toFixed(1)} ${corridorY.toFixed(1)} L ${a2.x.toFixed(1)} ${corridorY.toFixed(1)} L ${a2.x.toFixed(1)} ${a2.zoneTop.toFixed(1)}`;
        pillY = corridorY;
      }

      const pulsePath = document.createElementNS("http://www.w3.org/2000/svg", "path");
      pulsePath.setAttribute("d", dPath);
      pulsePath.setAttribute("class", `office-comm-arc${lnk.in_flight ? " live" : " recent"}`);
      pulsePath.dataset.fromActor = lnk.from_actor;
      pulsePath.dataset.toBot = lnk.to_bot;
      pulsePath.dataset.sessionKey = lnk.session_key;
      els.commSvg.appendChild(pulsePath);

      const pill = document.createElement("button");
      pill.type = "button";
      pill.className = `office-comm-pill${lnk.in_flight ? " live" : ""}`;
      pill.style.left = `${pillX.toFixed(0)}px`;
      pill.style.top = `${pillY.toFixed(0)}px`;
      pill.dataset.sessionKey = lnk.session_key;
      const fromLabel = lnk.from_actor === "owner" ? "Owner" : `@${lnk.from_actor}`;
      pill.textContent = `${fromLabel} ↔ @${lnk.to_bot}`;
      pill.title = lnk.topic_name || lnk.preview || lnk.session_key;
      pill.addEventListener("click", (ev) => {
        ev.stopPropagation();
        openDeskDrawer(lnk.to_bot, lnk.session_key);
      });
      els.linkPills.appendChild(pill);
    });
  }

  function roomsForBot(botId) {
    const all = typeof getSessions === "function" ? getSessions() : [];
    return all.filter((s) => {
      if (s.archived && !s.busy && !s.needs_owner_attention) return false;
      if (s.transport !== "web") return botId === "default";
      const parts = Array.isArray(s.participants) ? s.participants : [];
      return s.owner_bot_id === botId || parts.includes(botId);
    });
  }

  async function openDeskDrawer(botId, preferredSk = null) {
    state.inspectedBotId = botId;
    const rooms = roomsForBot(botId);
    state.inspectedSessionKey = preferredSk !== null ? preferredSk : (rooms[0]?.session_key || null);
    state.inspectedMessages = [];
    state.inspectedStreams.clear();
    els.drawer?.classList.remove("hidden");
    renderDrawerHeaderAndRooms();
    if (state.inspectedSessionKey) {
      await loadInspectedHistory(state.inspectedSessionKey);
    } else {
      renderDrawerFeed();
    }
    els.drawerInput?.focus();
  }

  function closeDeskDrawer() {
    state.inspectedBotId = null;
    state.inspectedSessionKey = null;
    state.inspectedStreams.clear();
    els.drawer?.classList.add("hidden");
  }

  function renderDrawerHeaderAndRooms() {
    if (!state.inspectedBotId || !els.drawer) return;
    const bot = findBot(state.inspectedBotId);
    if (bot) {
      els.drawerTitle.textContent = `${bot.avatar} ${bot.name} (@${bot.id})`;
      els.drawerSub.textContent = bot.role;
    }
    const rooms = roomsForBot(state.inspectedBotId);
    els.drawerRooms.innerHTML = "";

    const newChip = document.createElement("button");
    newChip.type = "button";
    newChip.className = `drawer-room-chip${!state.inspectedSessionKey ? " active" : ""}`;
    newChip.textContent = t("officeNewTaskChip");
    newChip.addEventListener("click", () => {
      state.inspectedSessionKey = null;
      state.inspectedMessages = [];
      state.inspectedStreams.clear();
      renderDrawerHeaderAndRooms();
      renderDrawerFeed();
      els.drawerInput?.focus();
    });
    els.drawerRooms.appendChild(newChip);

    for (const r of rooms.slice(0, 12)) {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = `drawer-room-chip${state.inspectedSessionKey === r.session_key ? " active" : ""}`;
      chip.dataset.sessionKey = r.session_key;
      const prefix = r.needs_owner_attention ? "❗ " : (r.busy ? "● " : "");
      chip.textContent = `${prefix}${r.topic_name || r.session_key}`;
      chip.addEventListener("click", async () => {
        state.inspectedSessionKey = r.session_key;
        renderDrawerHeaderAndRooms();
        await loadInspectedHistory(r.session_key);
      });
      els.drawerRooms.appendChild(chip);
    }
    els.drawerOpenFull?.classList.toggle("hidden", !state.inspectedSessionKey);
  }

  async function loadInspectedHistory(sk) {
    const r = await apiFetch(`/dashboard/api/sessions/history?session_key=${encodeURIComponent(sk)}`);
    if (!r.ok) return;
    const d = await r.json();
    if (state.inspectedSessionKey !== sk) return;
    state.inspectedMessages = d.messages || [];
    renderDrawerFeed();
  }

  function renderDrawerFeed() {
    if (!els.drawerFeed) return;
    els.drawerFeed.innerHTML = "";
    if (!state.inspectedSessionKey) {
      const bot = findBot(state.inspectedBotId);
      els.drawerFeed.innerHTML = `<div class="muted" style="padding:14px 4px;">${escapeHtml(
        t("officeDirectAssignHint", { name: bot ? bot.name : "" })
      )}</div>`;
      return;
    }
    if (!state.inspectedMessages.length && !state.inspectedStreams.size) {
      els.drawerFeed.innerHTML = `<div class="muted" style="padding:14px 4px;">${escapeHtml(t("voicePeekEmpty"))}</div>`;
      return;
    }
    for (const m of state.inspectedMessages) {
      const row = document.createElement("div");
      const isUser = m.sender === "user";
      row.className = `msg-bubble ${isUser ? "msg-user" : "msg-bot"}`;
      if (isUser) {
        row.innerHTML = `<div class="msg-body">${renderMarkdown(m.text || "")}</div>`;
      } else {
        const who = m.bot_name ? `${m.bot_avatar || "🤖"} ${m.bot_name}` : "Tuner";
        const handle = m.bot_id ? ` <span class="mono muted">@${escapeHtml(m.bot_id)}</span>` : "";
        row.innerHTML = `<div class="msg-meta"><span>${escapeHtml(who)}${handle}</span></div><div class="msg-body">${renderMarkdown(m.text || "")}</div>`;
      }
      els.drawerFeed.appendChild(row);
    }
    for (const [, st] of state.inspectedStreams.entries()) {
      const row = document.createElement("div");
      row.className = "msg-bubble msg-bot live-stream";
      row.innerHTML = `<div class="msg-meta"><span>${escapeHtml(st.avatar)} ${escapeHtml(st.name)} · ${escapeHtml(t("streaming"))}</span></div><div class="msg-body">${renderMarkdown(st.text || "")}</div>`;
      els.drawerFeed.appendChild(row);
    }
    els.drawerFeed.scrollTop = els.drawerFeed.scrollHeight;
  }

  async function sendFromDrawer() {
    const txt = (els.drawerInput?.value || "").trim();
    if (!txt || !state.inspectedBotId) return;
    els.drawerInput.value = "";
    let sk = state.inspectedSessionKey;
    if (!sk) {
      const title = txt.split(/\r?\n/)[0].slice(0, 36);
      const res = await apiFetch("/dashboard/api/office/rooms", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          topic_name: title,
          owner_bot_id: state.inspectedBotId,
          bot_ids: [state.inspectedBotId],
          include_owner: true,
          initial_message: txt
        })
      });
      if (res.ok) {
        const created = await res.json();
        sk = created.session_key;
        state.inspectedSessionKey = sk;
        await onRefreshSessions?.();
        await refreshState();
        await loadInspectedHistory(sk);
      }
      return;
    }
    await apiFetch("/dashboard/api/sessions/send", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ session_key: sk, text: txt })
    });
  }

  function toggleStage(forceVal = null) {
    const next = typeof forceVal === "boolean" ? forceVal : !state.open;
    if (next) onExitVoiceIfActive?.();
    state.open = next;
    els.stage?.classList.toggle("hidden", !next);
    els.btnOffice?.classList.toggle("active", next);
    document.getElementById("chat-pane")?.classList.toggle("office-mode-open", next);
    if (next) {
      refreshState();
      renderFloor();
    } else {
      closeDeskDrawer();
    }
  }

  function handleWsEvent(ev) {
    if (ev.type === "office_updated" || ev.type === "session_updated") {
      refreshState();
    }
    if (!state.inspectedSessionKey || ev.session_key !== state.inspectedSessionKey) return;
    if (ev.type === "user_message") {
      state.inspectedMessages.push({ sender: "user", text: ev.text, timestamp: ev.timestamp });
      renderDrawerFeed();
    } else if (ev.type === "office_bot_delta") {
      state.inspectedStreams.set(ev.bot_id, {
        name: ev.bot_name,
        avatar: ev.bot_avatar || "🤖",
        text: ev.text
      });
      renderDrawerFeed();
    } else if (ev.type === "office_bot_result" || ev.type === "turn_result") {
      if (ev.bot_id) state.inspectedStreams.delete(ev.bot_id);
      else state.inspectedStreams.clear();
      if (ev.text) {
        state.inspectedMessages.push({
          sender: "bot",
          bot_id: ev.bot_id,
          bot_name: ev.bot_name,
          bot_avatar: ev.bot_avatar,
          text: ev.text,
          timestamp: ev.timestamp
        });
      }
      renderDrawerFeed();
    }
  }

  els.btnOffice?.addEventListener("click", () => toggleStage());
  els.btnBackChat?.addEventListener("click", () => toggleStage(false));
  els.drawerClose?.addEventListener("click", closeDeskDrawer);
  els.drawerSend?.addEventListener("click", sendFromDrawer);
  els.drawerInput?.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.isComposing) {
      e.preventDefault();
      sendFromDrawer();
    }
  });
  els.drawerOpenFull?.addEventListener("click", () => {
    const sk = state.inspectedSessionKey;
    if (sk) {
      toggleStage(false);
      onOpenSessionInChat?.(sk);
    }
  });

  if (typeof ResizeObserver !== "undefined" && els.floorWrap) {
    new ResizeObserver(() => {
      if (state.open) renderCommLinks();
    }).observe(els.floorWrap);
  }
  window.addEventListener("resize", () => {
    if (state.open) renderCommLinks();
  });

  onLangChange(() => {
    renderHeaderBadge();
    renderSidebarStrip();
    if (state.open) {
      renderFloor();
      renderDrawerHeaderAndRooms();
    }
  });

  return {
    refreshState,
    handleWsEvent,
    toggleStage,
    isOpen: () => state.open,
    getBots,
    findBot,
    getSelectedBotFilter: () => state.selectedBotFilter
  };
}
