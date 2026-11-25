import { escapeHtml, renderMarkdown } from "/dashboard/assets/markdown.js";
import { t, onLangChange } from "/dashboard/assets/i18n.js";

const AVATAR_PRESETS = ["🤖", "💼", "🔌", "🛠️", "📈", "🎨", "🧪", "📊", "🚀", "🧠"];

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
    btnHireTop: document.getElementById("btn-office-hire"),
    btnCollabTop: document.getElementById("btn-office-collab"),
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
    botModal: document.getElementById("office-bot-modal"),
    botForm: document.getElementById("office-bot-form"),
    botModalTitle: document.getElementById("office-bot-modal-title"),
    botIdInput: document.getElementById("bot-form-id"),
    botNameInput: document.getElementById("bot-form-name"),
    botRoleInput: document.getElementById("bot-form-role"),
    botAvatarRow: document.getElementById("bot-form-avatars"),
    botProvSelect: document.getElementById("bot-form-provider"),
    botModelInput: document.getElementById("bot-form-model"),
    botAliasesInput: document.getElementById("bot-form-aliases"),
    botPersonaInput: document.getElementById("bot-form-persona"),
    botFormErr: document.getElementById("bot-form-err"),
    botDeleteBtn: document.getElementById("btn-bot-delete"),
    botCancelBtn: document.getElementById("btn-bot-cancel"),
    collabModal: document.getElementById("office-collab-modal"),
    collabForm: document.getElementById("office-collab-form"),
    collabTitleInput: document.getElementById("collab-form-title"),
    collabBotsWrap: document.getElementById("collab-form-bots"),
    collabBotOnlyToggle: document.getElementById("collab-form-bot-only"),
    collabMsgInput: document.getElementById("collab-form-msg"),
    collabFormErr: document.getElementById("collab-form-err"),
    collabCancelBtn: document.getElementById("btn-collab-cancel"),
    sidebarStrip: document.getElementById("sidebar-bot-strip")
  };

  let state = {
    open: false,
    desks: [],
    links: [],
    rooms: {},
    selectedBotFilter: "all",
    editingBotId: null,
    chosenAvatar: "💼",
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

  async function refreshState() {
    try {
      const r = await apiFetch("/dashboard/api/office/state");
      if (!r.ok) return;
      const d = await r.json();
      state.desks = d.desks || [];
      state.links = d.links || [];
      state.rooms = d.rooms || {};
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
    const seatedCnt = state.desks.filter((d) => d.seated).length;
    const attnCnt = state.desks.filter((d) => d.needs_attention).length;
    if (els.btnOfficeBadge) {
      if (attnCnt > 0) {
        els.btnOfficeBadge.textContent = `!${attnCnt}`;
        els.btnOfficeBadge.className = "office-hdr-badge attn";
      } else if (seatedCnt > 0) {
        els.btnOfficeBadge.textContent = `${seatedCnt}`;
        els.btnOfficeBadge.className = "office-hdr-badge active";
      } else {
        els.btnOfficeBadge.textContent = `${state.desks.length}`;
        els.btnOfficeBadge.className = "office-hdr-badge";
      }
    }
    if (els.summaryPill) {
      els.summaryPill.textContent = t("officeSummaryStatus", {
        seated: seatedCnt,
        total: state.desks.length,
        attn: attnCnt
      });
    }
  }

  function renderSidebarStrip() {
    if (!els.sidebarStrip) return;
    els.sidebarStrip.innerHTML = "";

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
      const dot = d.needs_attention
        ? `<span class="bot-chip-attn">!</span>`
        : (d.seated ? `<span class="pulse-dot"></span>` : "");
      chip.innerHTML = `<span>${escapeHtml(b.avatar)}</span><span>${escapeHtml(b.name)}</span>${dot}`;
      chip.addEventListener("click", () => {
        state.selectedBotFilter = b.id;
        renderSidebarStrip();
        onRefreshSessions?.();
      });
      els.sidebarStrip.appendChild(chip);
    }

    if (state.desks.length > 1 || Object.values(state.rooms || {}).some((r) => r.bot_only)) {
      const boChip = document.createElement("button");
      boChip.type = "button";
      boChip.className = `bot-strip-chip${state.selectedBotFilter === "bot_only" ? " active" : ""}`;
      boChip.dataset.botFilter = "bot_only";
      boChip.textContent = t("botFilterBotOnly");
      boChip.addEventListener("click", () => {
        state.selectedBotFilter = "bot_only";
        renderSidebarStrip();
        onRefreshSessions?.();
      });
      els.sidebarStrip.appendChild(boChip);
    }

    const addBtn = document.createElement("button");
    addBtn.type = "button";
    addBtn.id = "btn-sidebar-hire-bot";
    addBtn.className = "bot-strip-chip bot-strip-add";
    addBtn.title = t("officeHireBotBtn");
    addBtn.textContent = "+";
    addBtn.addEventListener("click", () => openBotModal(null));
    els.sidebarStrip.appendChild(addBtn);
  }

  function renderFloor() {
    if (!els.desksGrid) return;
    els.desksGrid.innerHTML = "";

    for (const d of state.desks) {
      const b = d.bot;
      const card = document.createElement("div");
      card.className = `office-desk-card${d.seated ? " is-seated" : " is-empty"}${d.needs_attention ? " has-attn" : ""}${b.is_secretary ? " is-executive" : ""}`;
      card.dataset.botId = b.id;
      card.dataset.deskId = b.id;
      card.dataset.seated = d.seated ? "true" : "false";
      card.dataset.attention = d.needs_attention ? "true" : "false";

      const execTag = b.is_secretary
        ? `<span class="desk-exec-tag">${escapeHtml(t("officeExecHubTag"))}</span>`
        : `<span class="desk-role-tag">@${escapeHtml(b.id)}</span>`;

      const attnBanner = d.needs_attention
        ? `<div class="desk-attn-beacon" data-bot-attn="${escapeHtml(b.id)}"><span>!</span> ${escapeHtml(t("officeNeedsOwnerBadge"))}</div>`
        : "";

      const bubbleHtml = d.seated && d.latest_preview
        ? `<div class="desk-speech-bubble">${escapeHtml(d.latest_preview)}</div>`
        : "";

      const stateText = d.seated
        ? t("officeDeskSeated", { count: d.active_count })
        : t("officeDeskEmpty");

      card.innerHTML = `
        ${attnBanner}
        ${bubbleHtml}
        <div class="desk-top-bar">
          <div class="desk-identity">
            <span class="desk-name">${escapeHtml(b.name)}</span>
            ${execTag}
          </div>
          <button type="button" class="desk-edit-btn" data-edit-bot="${escapeHtml(b.id)}" title="${escapeHtml(t("officeEditBotTitle"))}">⚙</button>
        </div>
        <div class="desk-role-sub">${escapeHtml(b.role)}</div>

        <div class="desk-scene" data-anchor-bot="${escapeHtml(b.id)}">
          <div class="desk-table-surface">
            <div class="desk-monitor ${d.seated ? "monitor-on" : "monitor-off"}">
              <div class="monitor-screen-lines">
                <span></span><span></span><span></span>
              </div>
            </div>
            <div class="desk-lamp ${d.seated ? "lamp-on" : ""}"></div>
          </div>
          <div class="desk-seat-zone">
            <div class="desk-chair ${d.seated ? "occupied" : "vacant"}">
              ${d.seated
                ? `<div class="desk-seated-avatar" title="${escapeHtml(b.name)}">${escapeHtml(b.avatar)}</div>`
                : `<div class="desk-empty-chair-back"></div>`}
            </div>
          </div>
        </div>

        <div class="desk-footer">
          <span class="desk-status-pill ${d.seated ? "seated" : "vacant"}">
            ${d.seated ? "●" : "○"} ${escapeHtml(stateText)}
          </span>
          ${!d.seated
            ? `<span class="desk-standby-avatar" title="${escapeHtml(t("officeStandbyHint"))}">${escapeHtml(b.avatar)}</span>`
            : `<span class="desk-model-chip mono">${escapeHtml(b.model.replace(/^gemini-/, ""))}</span>`}
        </div>
      `;

      card.querySelector(".desk-edit-btn")?.addEventListener("click", (ev) => {
        ev.stopPropagation();
        openBotModal(b);
      });

      card.addEventListener("click", () => {
        openDeskDrawer(b.id, d.attention_keys?.[0] || d.active_session_keys?.[0] || null);
      });

      els.desksGrid.appendChild(card);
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

    const anchorCenter = (actorId) => {
      const targetId = actorId === "owner" ? "default" : actorId;
      const el = els.desksGrid.querySelector(`[data-anchor-bot="${CSS.escape(targetId)}"]`);
      if (!el) return null;
      const r = el.getBoundingClientRect();
      return {
        x: r.left - wrapRect.left + r.width / 2,
        y: r.top - wrapRect.top + r.height / 2
      };
    };

    state.links.forEach((lnk, idx) => {
      if (lnk.from_actor === "owner" && lnk.to_bot === "default") return;
      const p1 = anchorCenter(lnk.from_actor);
      const p2 = anchorCenter(lnk.to_bot);
      if (!p1 || !p2 || (Math.abs(p1.x - p2.x) < 4 && Math.abs(p1.y - p2.y) < 4)) return;

      const isHorizontal = Math.abs(p2.x - p1.x) >= Math.abs(p2.y - p1.y);
      const midX = isHorizontal
        ? (p1.x + p2.x) / 2
        : Math.min(wrapRect.width - 36, Math.max(p1.x, p2.x) + 44 + (idx % 2) * 14);
      const curveLift = Math.min(72, Math.max(32, Math.hypot(p2.x - p1.x, p2.y - p1.y) * 0.16));
      const midY = isHorizontal
        ? Math.max(16, Math.min(p1.y, p2.y) - curveLift - 48 - (idx % 2) * 16)
        : (p1.y + p2.y) / 2;
      const dPath = `M ${p1.x.toFixed(1)} ${p1.y.toFixed(1)} Q ${midX.toFixed(1)} ${midY.toFixed(1)} ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
      const pillX = 0.25 * p1.x + 0.5 * midX + 0.25 * p2.x;
      const pillY = 0.25 * p1.y + 0.5 * midY + 0.25 * p2.y;

      const glowPath = document.createElementNS("http://www.w3.org/2000/svg", "path");
      glowPath.setAttribute("d", dPath);
      glowPath.setAttribute("class", `office-comm-glow${lnk.in_flight ? " live" : " recent"}`);
      els.commSvg.appendChild(glowPath);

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
      pill.textContent = `${fromLabel} → @${lnk.to_bot}`;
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
      if (s.transport !== "web") return botId === "default";
      const parts = Array.isArray(s.participants) ? s.participants : [];
      return s.owner_bot_id === botId || parts.includes(botId);
    });
  }

  async function openDeskDrawer(botId, preferredSk = null) {
    state.inspectedBotId = botId;
    const rooms = roomsForBot(botId);
    state.inspectedSessionKey = preferredSk || rooms[0]?.session_key || null;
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
      const prefix = r.needs_owner_attention ? "❗ " : (r.busy ? "● " : (r.bot_only ? "🤝 " : ""));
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
      const bot = findBot(state.inspectedBotId);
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
      const _ = bot;
      return;
    }
    await apiFetch("/dashboard/api/sessions/send", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ session_key: sk, text: txt })
    });
  }

  function renderAvatarChoices() {
    if (!els.botAvatarRow) return;
    els.botAvatarRow.innerHTML = "";
    for (const av of AVATAR_PRESETS) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `avatar-pick-btn${state.chosenAvatar === av ? " active" : ""}`;
      btn.textContent = av;
      btn.addEventListener("click", () => {
        state.chosenAvatar = av;
        renderAvatarChoices();
      });
      els.botAvatarRow.appendChild(btn);
    }
  }

  function openBotModal(bot = null) {
    state.editingBotId = bot ? bot.id : null;
    state.chosenAvatar = bot?.avatar || "💼";
    renderAvatarChoices();
    els.botFormErr?.classList.add("hidden");
    els.botModalTitle.textContent = bot ? t("officeEditBotModalTitle") : t("officeHireBotModalTitle");
    els.botIdInput.value = bot ? bot.id : "";
    els.botIdInput.disabled = Boolean(bot);
    els.botNameInput.value = bot ? bot.name : "";
    els.botRoleInput.value = bot ? bot.role : "";
    els.botProvSelect.value = bot ? bot.provider : "antigravity";
    els.botModelInput.value = bot ? bot.model : "gemini-4-hydrogen";
    els.botAliasesInput.value = bot && Array.isArray(bot.aliases) ? bot.aliases.join(", ") : "";
    els.botPersonaInput.value = bot ? (bot.persona_prompt || "") : "";
    els.botDeleteBtn?.classList.toggle("hidden", !bot || bot.id === "default");
    els.botModal?.classList.remove("hidden");
    (bot ? els.botNameInput : els.botIdInput)?.focus();
  }

  function closeBotModal() {
    els.botModal?.classList.add("hidden");
  }

  function openCollabModal() {
    els.collabFormErr?.classList.add("hidden");
    els.collabTitleInput.value = "";
    els.collabMsgInput.value = "";
    els.collabBotOnlyToggle.checked = true;
    els.collabBotsWrap.innerHTML = "";
    for (const d of state.desks) {
      const b = d.bot;
      const lbl = document.createElement("label");
      lbl.className = "ask-check";
      const cb = document.createElement("input");
      cb.type = "checkbox";
      cb.value = b.id;
      cb.checked = true;
      lbl.appendChild(cb);
      lbl.appendChild(document.createTextNode(`${b.avatar} ${b.name} (@${b.id})`));
      els.collabBotsWrap.appendChild(lbl);
    }
    els.collabModal?.classList.remove("hidden");
    els.collabTitleInput?.focus();
  }

  function closeCollabModal() {
    els.collabModal?.classList.add("hidden");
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
  els.btnHireTop?.addEventListener("click", () => openBotModal(null));
  els.btnCollabTop?.addEventListener("click", openCollabModal);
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

  els.botCancelBtn?.addEventListener("click", closeBotModal);
  els.botDeleteBtn?.addEventListener("click", async () => {
    if (!state.editingBotId || state.editingBotId === "default") return;
    const r = await apiFetch(`/dashboard/api/office/bots/${encodeURIComponent(state.editingBotId)}`, {
      method: "DELETE"
    });
    if (r.ok) {
      if (state.selectedBotFilter === state.editingBotId) state.selectedBotFilter = "all";
      closeBotModal();
      await refreshState();
      onRefreshSessions?.();
    }
  });

  els.botForm?.addEventListener("submit", async (e) => {
    e.preventDefault();
    els.botFormErr?.classList.add("hidden");
    const aliases = (els.botAliasesInput.value || "")
      .split(",")
      .map((s) => s.trim().replace(/^@/, ""))
      .filter(Boolean);
    const body = {
      id: els.botIdInput.value.trim(),
      name: els.botNameInput.value.trim(),
      role: els.botRoleInput.value.trim(),
      avatar: state.chosenAvatar,
      provider: els.botProvSelect.value,
      model: els.botModelInput.value.trim(),
      aliases,
      persona_prompt: els.botPersonaInput.value.trim()
    };
    const isEdit = Boolean(state.editingBotId);
    const url = isEdit
      ? `/dashboard/api/office/bots/${encodeURIComponent(state.editingBotId)}`
      : "/dashboard/api/office/bots";
    const r = await apiFetch(url, {
      method: isEdit ? "PATCH" : "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body)
    });
    const d = await r.json().catch(() => ({}));
    if (!r.ok) {
      if (els.botFormErr) {
        els.botFormErr.textContent = d.error || `HTTP ${r.status}`;
        els.botFormErr.classList.remove("hidden");
      }
      return;
    }
    closeBotModal();
    await refreshState();
  });

  els.collabCancelBtn?.addEventListener("click", closeCollabModal);
  els.collabForm?.addEventListener("submit", async (e) => {
    e.preventDefault();
    els.collabFormErr?.classList.add("hidden");
    const checked = Array.from(els.collabBotsWrap.querySelectorAll("input[type=checkbox]:checked")).map((c) => c.value);
    const msg = els.collabMsgInput.value.trim();
    if (checked.length < 1 || !msg) {
      if (els.collabFormErr) {
        els.collabFormErr.textContent = t("officeCollabValidationErr");
        els.collabFormErr.classList.remove("hidden");
      }
      return;
    }
    const botOnly = Boolean(els.collabBotOnlyToggle.checked);
    const r = await apiFetch("/dashboard/api/office/rooms", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        topic_name: els.collabTitleInput.value.trim() || null,
        owner_bot_id: checked[0],
        bot_ids: checked,
        include_owner: !botOnly,
        initial_message: msg
      })
    });
    const d = await r.json().catch(() => ({}));
    if (!r.ok) {
      if (els.collabFormErr) {
        els.collabFormErr.textContent = d.error || `HTTP ${r.status}`;
        els.collabFormErr.classList.remove("hidden");
      }
      return;
    }
    closeCollabModal();
    await onRefreshSessions?.();
    await refreshState();
    if (state.open) {
      openDeskDrawer(checked[0], d.session_key);
    } else {
      onOpenSessionInChat?.(d.session_key);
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
    getSelectedBotFilter: () => state.selectedBotFilter,
    openBotModal,
    openCollabModal
  };
}
