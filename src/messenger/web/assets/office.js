import { escapeHtml } from "/dashboard/assets/markdown.js";
import { t, onLangChange } from "/dashboard/assets/i18n.js";

function shortModel(model) {
  if (!model) return "";
  return String(model).replace(/^antigravity-/, "");
}

function slugifyProfileId(raw) {
  return String(raw || "")
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 24);
}

export function createOfficeController({
  apiFetch,
  onOpenSessionInChat,
  onStartDraftWithPart,
  onProfileSwitched,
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
    switcherWrap: document.getElementById("profile-switcher"),
    btnSwitcher: document.getElementById("btn-profile-switcher"),
    switcherLabel: document.getElementById("profile-switcher-label"),
    switcherMenu: document.getElementById("profile-switcher-menu")
  };

  let state = {
    open: false,
    menuOpen: false,
    creatingProfile: false,
    createError: "",
    desks: [],
    links: [],
    rooms: {},
    selectedBotFilter: "default",
    confirmRetireId: null
  };

  function getBots() {
    return state.desks.map((d) => d.bot);
  }

  function findBot(botId) {
    return state.desks.find((d) => d.bot.id === botId)?.bot || null;
  }

  function setSelectedBotFilter(botId) {
    state.selectedBotFilter = botId || "default";
    renderProfileSwitcher();
  }

  function getActiveProfileForInspector(activeSessionKey, sessions) {
    if (state.selectedBotFilter && state.selectedBotFilter !== "all") {
      return state.selectedBotFilter;
    }
    if (activeSessionKey && Array.isArray(sessions)) {
      const s = sessions.find((x) => x.session_key === activeSessionKey);
      if (s?.owner_bot_id) return s.owner_bot_id;
    }
    return "default";
  }

  async function refreshState() {
    try {
      const r = await apiFetch("/dashboard/api/office/state");
      if (!r.ok) return;
      const d = await r.json();
      state.desks = d.desks || [];
      state.links = d.links || [];
      state.rooms = d.rooms || {};
      if (
        state.selectedBotFilter !== "all" &&
        state.desks.length > 0 &&
        !state.desks.some((x) => x.bot.id === state.selectedBotFilter)
      ) {
        state.selectedBotFilter = "default";
      }
      renderHeaderBadge();
      renderProfileSwitcher();
      if (state.open) {
        renderBoard();
      }
    } catch (_) {}
  }

  function collectUniqueActiveTopics() {
    const byKey = new Map();
    for (const d of state.desks) {
      const b = d.bot;
      for (const s of d.seats || []) {
        const existing = byKey.get(s.session_key);
        if (!existing) {
          byKey.set(s.session_key, {
            ...s,
            primaryBot: b,
            profiles: [b]
          });
        } else {
          if (!existing.profiles.some((p) => p.id === b.id)) {
            existing.profiles.push(b);
          }
          if (s.needs_attention) existing.needs_attention = true;
          if (!existing.preview && s.preview) existing.preview = s.preview;
        }
      }
    }
    return Array.from(byKey.values());
  }

  function renderHeaderBadge() {
    const activeTopics = collectUniqueActiveTopics();
    const totalTopics = activeTopics.length;
    const attnCnt = activeTopics.filter((x) => x.needs_attention).length;
    if (els.btnOfficeBadge) {
      if (attnCnt > 0) {
        els.btnOfficeBadge.textContent = `!${attnCnt}`;
        els.btnOfficeBadge.className = "office-hdr-badge attn";
      } else if (totalTopics > 0) {
        els.btnOfficeBadge.textContent = `${totalTopics}`;
        els.btnOfficeBadge.className = "office-hdr-badge active";
      } else {
        els.btnOfficeBadge.textContent = "0";
        els.btnOfficeBadge.className = "office-hdr-badge";
      }
    }
    if (els.summaryPill) {
      els.summaryPill.textContent = t("officeSummaryStatus", {
        parts: state.desks.length,
        topics: totalTopics
      });
    }
  }

  function closeSwitcherMenu() {
    if (!state.menuOpen) return;
    state.menuOpen = false;
    state.creatingProfile = false;
    state.createError = "";
    state.confirmRetireId = null;
    els.switcherMenu?.classList.add("hidden");
    els.btnSwitcher?.setAttribute("aria-expanded", "false");
  }

  function selectProfileFromMenu(nextId) {
    state.selectedBotFilter = nextId;
    closeSwitcherMenu();
    renderProfileSwitcher();
    onProfileSwitched?.(nextId);
  }

  function renderProfileSwitcher() {
    if (!els.switcherLabel || !els.switcherMenu) return;
    if (state.selectedBotFilter === "all") {
      els.switcherLabel.innerHTML = `<span>🌐</span><span class="profile-lbl-name">${escapeHtml(t("botFilterAll"))}</span><span class="profile-lbl-sub mono">(${state.desks.length})</span>`;
    } else {
      const cur = findBot(state.selectedBotFilter) || state.desks[0]?.bot || { id: "default", name: "우튜너", avatar: "🤖" };
      els.switcherLabel.innerHTML = `<span>${escapeHtml(cur.avatar || "🗂️")}</span><span class="profile-lbl-name">${escapeHtml(cur.name)}</span><span class="profile-lbl-sub mono">@${escapeHtml(cur.id)}</span>`;
    }
    if (!state.menuOpen) return;
    renderSwitcherMenuContents();
  }

  function renderSwitcherMenuContents() {
    if (!els.switcherMenu) return;
    els.switcherMenu.innerHTML = "";

    const allRow = document.createElement("button");
    allRow.type = "button";
    allRow.className = `profile-menu-item${state.selectedBotFilter === "all" ? " active" : ""}`;
    allRow.dataset.profileSelect = "all";
    allRow.innerHTML = `<span class="profile-menu-main"><span>🌐</span><span>${escapeHtml(t("botFilterAll"))}</span></span><span class="muted mono">${state.desks.length}</span>`;
    allRow.addEventListener("click", () => selectProfileFromMenu("all"));
    els.switcherMenu.appendChild(allRow);

    const div1 = document.createElement("div");
    div1.className = "profile-menu-divider";
    els.switcherMenu.appendChild(div1);

    for (const d of state.desks) {
      const b = d.bot;
      const row = document.createElement("div");
      row.className = `profile-menu-row${state.selectedBotFilter === b.id ? " active" : ""}`;

      const pickBtn = document.createElement("button");
      pickBtn.type = "button";
      pickBtn.className = "profile-menu-pick";
      pickBtn.dataset.profileSelect = b.id;
      const liveDot = d.needs_attention
        ? `<span class="bot-chip-attn">!</span>`
        : (d.seated ? `<span class="pulse-dot"></span>` : "");
      pickBtn.innerHTML = `
        <span class="profile-menu-main">
          <span>${escapeHtml(b.avatar || "🗂️")}</span>
          <span class="profile-menu-text">
            <strong>${escapeHtml(b.name)}</strong>
            <span class="muted mono">@${escapeHtml(b.id)}</span>
          </span>
        </span>
        ${liveDot}
      `;
      pickBtn.addEventListener("click", () => selectProfileFromMenu(b.id));
      row.appendChild(pickBtn);

      if (!b.is_secretary && b.id !== "default") {
        const delBtn = document.createElement("button");
        delBtn.type = "button";
        const isConf = state.confirmRetireId === b.id;
        delBtn.className = `part-retire-btn${isConf ? " confirm" : ""}`;
        delBtn.dataset.retireProfile = b.id;
        delBtn.title = t("officeRetirePartTitle");
        delBtn.textContent = isConf ? t("officeRetireConfirmBtn") : "×";
        delBtn.addEventListener("click", async (ev) => {
          ev.stopPropagation();
          if (state.confirmRetireId !== b.id) {
            state.confirmRetireId = b.id;
            renderSwitcherMenuContents();
            return;
          }
          state.confirmRetireId = null;
          const r = await apiFetch(`/dashboard/api/office/bots/${encodeURIComponent(b.id)}`, { method: "DELETE" });
          if (r.ok) {
            if (state.selectedBotFilter === b.id) state.selectedBotFilter = "default";
            await refreshState();
            onProfileSwitched?.(state.selectedBotFilter);
          }
        });
        row.appendChild(delBtn);
      }
      els.switcherMenu.appendChild(row);
    }

    const div2 = document.createElement("div");
    div2.className = "profile-menu-divider";
    els.switcherMenu.appendChild(div2);

    if (!state.creatingProfile) {
      const addBtn = document.createElement("button");
      addBtn.type = "button";
      addBtn.id = "btn-profile-new-open";
      addBtn.className = "profile-menu-item profile-menu-add";
      addBtn.textContent = t("profileAddBtn");
      addBtn.addEventListener("click", (ev) => {
        ev.stopPropagation();
        state.creatingProfile = true;
        state.createError = "";
        renderSwitcherMenuContents();
        setTimeout(() => document.getElementById("inp-new-profile-name")?.focus(), 0);
      });
      els.switcherMenu.appendChild(addBtn);
    } else {
      const form = document.createElement("form");
      form.className = "profile-create-inline";
      form.innerHTML = `
        <input id="inp-new-profile-name" type="text" maxlength="36" placeholder="${escapeHtml(t("profileNamePh"))}" required>
        <div class="profile-create-row">
          <input id="inp-new-profile-id" class="mono" type="text" maxlength="24" placeholder="${escapeHtml(t("profileIdPh"))}" required>
          <button id="btn-profile-create-submit" class="btn btn-primary btn-sm" type="submit">${escapeHtml(t("create"))}</button>
        </div>
        ${state.createError ? `<div class="profile-create-err">${escapeHtml(state.createError)}</div>` : ""}
      `;
      const nameInp = form.querySelector("#inp-new-profile-name");
      const idInp = form.querySelector("#inp-new-profile-id");
      let idTouched = false;
      idInp?.addEventListener("input", () => { idTouched = true; });
      nameInp?.addEventListener("input", () => {
        if (!idTouched && idInp) {
          const auto = slugifyProfileId(nameInp.value);
          if (auto) idInp.value = auto;
        }
      });
      form.addEventListener("submit", async (ev) => {
        ev.preventDefault();
        ev.stopPropagation();
        const name = nameInp?.value.trim() || "";
        const id = slugifyProfileId(idInp?.value || "");
        if (!name || !id) return;
        const r = await apiFetch("/dashboard/api/office/bots", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ id, name, avatar: "🗂️" })
        });
        if (!r.ok) {
          const err = await r.json().catch(() => ({}));
          state.createError = err.error || `Error (${r.status})`;
          renderSwitcherMenuContents();
          return;
        }
        await refreshState();
        selectProfileFromMenu(id);
      });
      els.switcherMenu.appendChild(form);
    }
  }

  function buildProfileRosterBar() {
    const bar = document.createElement("section");
    bar.className = "office-roster-bar";

    const chips = document.createElement("div");
    chips.className = "office-roster-chips";
    for (const d of state.desks) {
      const b = d.bot;
      const pill = document.createElement("button");
      pill.type = "button";
      pill.className = `office-profile-pill${d.seated ? " working" : ""}${d.needs_attention ? " attn" : ""}`;
      pill.dataset.partZone = b.id;
      pill.dataset.newChatPart = b.id;
      pill.title = t("officeNewChatPartTitle", { name: b.name });
      const stTxt = d.needs_attention
        ? `❗ ${d.attention_keys?.length || 1}`
        : (d.seated ? `● ${d.active_count}` : "");
      pill.innerHTML = `
        <span>${escapeHtml(b.avatar || "🗂️")}</span>
        <strong>${escapeHtml(b.name)}</strong>
        <span class="muted mono">@${escapeHtml(b.id)}</span>
        ${stTxt ? `<span class="office-profile-cnt">${escapeHtml(stTxt)}</span>` : ""}
      `;
      pill.addEventListener("click", () => {
        toggleStage(false);
        onStartDraftWithPart?.(b.id);
      });
      chips.appendChild(pill);
    }
    bar.appendChild(chips);

    const hint = document.createElement("div");
    hint.className = "office-roster-hint muted";
    hint.textContent = t("officeCollabHint");
    bar.appendChild(hint);
    return bar;
  }

  function buildCollabFlowSection() {
    if (!state.links.length) return null;
    const sec = document.createElement("section");
    sec.className = "office-board-section";
    sec.innerHTML = `<div class="office-sec-title">${escapeHtml(t("officeCollabSectionTitle"))}</div>`;

    const row = document.createElement("div");
    row.className = "office-collab-flow-row";
    for (const lnk of state.links) {
      if (lnk.from_actor === "owner" || lnk.from_actor === lnk.to_bot) continue;
      const fromLabel = `@${lnk.from_actor}`;
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `office-comm-pill flow${lnk.in_flight ? " live" : ""}`;
      btn.dataset.sessionKey = lnk.session_key;
      const titleTxt = lnk.topic_name || lnk.preview || "";
      btn.innerHTML = `
        <span class="mono">${escapeHtml(fromLabel)} ↔ @${escapeHtml(lnk.to_bot)}</span>
        ${titleTxt ? `<span class="muted">· ${escapeHtml(titleTxt)}</span>` : ""}
      `;
      btn.addEventListener("click", () => {
        toggleStage(false);
        onOpenSessionInChat?.(lnk.session_key);
      });
      row.appendChild(btn);
    }
    if (!row.children.length) return null;
    sec.appendChild(row);
    return sec;
  }

  function buildLiveTopicCard(item) {
    const card = document.createElement("article");
    const primary = item.primaryBot;
    card.className = `live-topic-card seat-pod working${item.needs_attention ? " has-attn" : ""}`;
    card.dataset.seatAnchor = `${primary.id}:${item.session_key}`;
    card.dataset.sessionKey = item.session_key;

    const profBadges = item.profiles
      .map((p) => `<span class="live-topic-prof">${escapeHtml(p.avatar || "🗂️")} ${escapeHtml(p.name)} <span class="mono">@${escapeHtml(p.id)}</span></span>`)
      .join(`<span class="muted">×</span>`);

    const statePill = item.needs_attention
      ? `<span class="pill pill-warn">❗ ${escapeHtml(t("officeNeedsOwnerBadge"))}</span>`
      : (item.bot_only
        ? `<span class="pill">${escapeHtml(t("botOnlyRoomTag"))}</span>`
        : `<span class="pill pill-ok">● ${escapeHtml(t("voiceRunningBadge"))}</span>`);

    const trLabel = item.transport === "tg" ? "✈️ Telegram" : "🌐 Web";
    const engineLabel = `${item.provider || "antigravity"} · ${shortModel(item.model)}`;
    const previewTxt = item.preview && item.preview !== item.title ? item.preview : "";

    card.innerHTML = `
      <div class="live-topic-top">
        <div class="live-topic-profs">${profBadges}</div>
        ${statePill}
      </div>
      <div class="live-topic-title">${escapeHtml(item.title)}</div>
      ${previewTxt ? `<div class="live-topic-preview muted">${escapeHtml(previewTxt)}</div>` : ""}
      <div class="live-topic-meta">
        <span>${escapeHtml(trLabel)}</span>
        <span class="live-topic-engine mono">${escapeHtml(engineLabel)}</span>
      </div>
    `;
    card.addEventListener("click", () => {
      toggleStage(false);
      onOpenSessionInChat?.(item.session_key);
    });
    return card;
  }

  function renderBoard() {
    if (!els.desksGrid) return;
    els.desksGrid.innerHTML = "";
    if (els.commSvg) els.commSvg.innerHTML = "";
    if (els.linkPills) els.linkPills.innerHTML = "";

    els.desksGrid.appendChild(buildProfileRosterBar());

    const collabSec = buildCollabFlowSection();
    if (collabSec) {
      els.desksGrid.appendChild(collabSec);
    }

    const activeTopics = collectUniqueActiveTopics();
    activeTopics.sort((a, b) => Number(b.needs_attention) - Number(a.needs_attention));

    if (activeTopics.length === 0) {
      const empty = document.createElement("div");
      empty.className = "office-calm-empty";
      empty.innerHTML = `
        <div class="office-calm-title">${escapeHtml(t("officeEmptyBoardTitle"))}</div>
        <div class="muted">${escapeHtml(t("officeEmptyBoardSub"))}</div>
      `;
      els.desksGrid.appendChild(empty);
      return;
    }

    const sec = document.createElement("section");
    sec.className = "office-board-section";
    sec.innerHTML = `<div class="office-sec-title">${escapeHtml(t("officeActiveSectionTitle", { count: activeTopics.length }))}</div>`;

    const grid = document.createElement("div");
    grid.className = "live-topics-grid";
    for (const item of activeTopics) {
      grid.appendChild(buildLiveTopicCard(item));
    }
    sec.appendChild(grid);
    els.desksGrid.appendChild(sec);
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
      renderBoard();
    }
  }

  function handleWsEvent(ev) {
    if (ev.type === "office_updated" || ev.type === "session_updated") {
      refreshState();
    }
  }

  els.btnOffice?.addEventListener("click", () => toggleStage());
  els.btnBackChat?.addEventListener("click", () => toggleStage(false));

  els.btnSwitcher?.addEventListener("click", (ev) => {
    ev.stopPropagation();
    state.menuOpen = !state.menuOpen;
    els.switcherMenu?.classList.toggle("hidden", !state.menuOpen);
    els.btnSwitcher?.setAttribute("aria-expanded", state.menuOpen ? "true" : "false");
    if (state.menuOpen) {
      renderSwitcherMenuContents();
    }
  });

  document.addEventListener("click", (ev) => {
    if (state.menuOpen && els.switcherWrap && !els.switcherWrap.contains(ev.target)) {
      closeSwitcherMenu();
    }
  });

  onLangChange(() => {
    renderHeaderBadge();
    renderProfileSwitcher();
    if (state.open) {
      renderBoard();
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
    setSelectedBotFilter,
    getActiveProfileForInspector
  };
}
