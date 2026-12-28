(function () {
  const isEn = document.documentElement.lang === "en";
  const toastEl = document.getElementById("copy-toast");
  const overlayGrid = document.getElementById("overlay-grid");
  const toggleOverlaysBtn = document.getElementById("btn-toggle-overlays");
  const searchEl = document.getElementById("hub-search");
  const pluginSearchEl = document.getElementById("plugin-search");
  const mvFrame = document.querySelector(".bay-frame");
  const mvDual = document.getElementById("mv-dual");
  const mvScreen = document.getElementById("mv-screen");
  const mvCaption = document.getElementById("mv-caption");
  const mvTag = document.getElementById("mv-tag");

  let toastTimer = null;
  let relayTimer = null;

  function showToast(msg) {
    if (!toastEl) return;
    toastEl.textContent = msg;
    toastEl.classList.add("show");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => toastEl.classList.remove("show"), 2400);
  }

  function triggerRelayPulse() {
    if (!mvFrame) return;
    mvFrame.classList.remove("switching");
    void mvFrame.offsetWidth;
    mvFrame.classList.add("switching");
    clearTimeout(relayTimer);
    relayTimer = setTimeout(() => mvFrame.classList.remove("switching"), 180);
  }

  function activateHubTab(tabId, { scroll = false, pushHash = false } = {}) {
    const valid = new Set(["hub-templates", "hub-plugins", "hub-locales", "hub-submit"]);
    if (!valid.has(tabId)) return false;

    const targetTab = document.querySelector(`.hub-tab[data-tab="${tabId}"]`);
    if (!targetTab) return false;

    document.querySelectorAll(".hub-tab").forEach((t) => {
      t.setAttribute("aria-selected", t === targetTab ? "true" : "false");
    });
    document.querySelectorAll(".hub-panel").forEach((p) => {
      p.hidden = p.id !== tabId;
    });

    if (pushHash && window.location.hash !== `#${tabId}`) {
      history.replaceState(null, "", `#${tabId}`);
    }
    if (scroll) {
      const hubSection = document.getElementById("hub");
      if (hubSection) {
        hubSection.scrollIntoView({ behavior: "auto", block: "start" });
      }
    }
    return true;
  }

  function syncFromHash() {
    const raw = (window.location.hash || "").replace(/^#/, "");
    if (raw === "hub-templates" || raw === "hub-plugins" || raw === "hub-locales" || raw === "hub-submit") {
      activateHubTab(raw, { scroll: true, pushHash: false });
    }
  }

  function updateOverlayToggleButton(isFiltered) {
    if (!toggleOverlaysBtn || !overlayGrid) return;
    if (isFiltered) {
      toggleOverlaysBtn.hidden = true;
      return;
    }
    const expanded = overlayGrid.classList.contains("is-expanded");
    toggleOverlaysBtn.hidden = false;
    toggleOverlaysBtn.setAttribute("aria-expanded", expanded ? "true" : "false");
    const lblMore = toggleOverlaysBtn.getAttribute("data-label-more") || "Show all";
    const lblLess = toggleOverlaysBtn.getAttribute("data-label-less") || "Show fewer";
    const span = toggleOverlaysBtn.querySelector("span");
    if (span) span.textContent = expanded ? lblLess : lblMore;
  }

  function updateModuleTally() {
    const all = document.querySelectorAll(".mod-key");
    const activeCount = document.querySelectorAll('.mod-key[aria-pressed="true"]').length;
    const label = document.getElementById("module-tally-text") || document.getElementById("module-tally");
    if (!label) return;
    if (activeCount === 0) {
      label.textContent = isEn
        ? `0 / ${all.length} active = 0 B background footprint`
        : `0 / ${all.length} aktif = 0 B beban di latar belakang`;
    } else {
      label.textContent = isEn
        ? `${activeCount} / ${all.length} selected (loaded only when enabled)`
        : `${activeCount} / ${all.length} dipilih (hanya dimuat saat diaktifkan)`;
    }
  }

  function filterTemplates() {
    const q = (searchEl?.value || "").trim().toLowerCase();
    const activeCatBtn = document.querySelector(".cat-pill.active");
    const cat = activeCatBtn ? activeCatBtn.getAttribute("data-cat") : "ALL";
    const isFiltered = cat !== "ALL" || Boolean(q);

    if (overlayGrid) {
      overlayGrid.classList.toggle("is-filtered", isFiltered);
    }

    document.querySelectorAll("#hub-templates .hub-item").forEach((card) => {
      const c = card.getAttribute("data-cat") || "";
      const hay = (card.getAttribute("data-search") || "").toLowerCase();
      const catOk = cat === "ALL" || c === cat;
      const qOk = !q || hay.includes(q);
      card.hidden = !(catOk && qOk);
    });

    updateOverlayToggleButton(isFiltered);
  }

  document.addEventListener("click", (ev) => {
    const copyBtn = ev.target.closest("[data-copy]");
    if (copyBtn) {
      const text = copyBtn.getAttribute("data-copy");
      if (text && navigator.clipboard) {
        navigator.clipboard.writeText(text).then(() => {
          showToast(isEn ? "Copied to clipboard" : "Disalin ke clipboard");
        });
      }
      return;
    }

    const chBtn = ev.target.closest("[data-ch-mode]");
    if (chBtn) {
      const mode = chBtn.getAttribute("data-ch-mode") || "single";
      const src = chBtn.getAttribute("data-ch-src") || "";
      const w = chBtn.getAttribute("data-ch-w");
      const h = chBtn.getAttribute("data-ch-h");
      const capText = chBtn.getAttribute("data-ch-caption") || "";
      const tagText = chBtn.getAttribute("data-ch-tag") || "CH 01";

      document.querySelectorAll("[data-ch-mode]").forEach((b) => b.setAttribute("aria-selected", "false"));
      chBtn.setAttribute("aria-selected", "true");
      triggerRelayPulse();

      if (mode === "dual" && mvDual && mvScreen) {
        mvDual.hidden = false;
        mvScreen.hidden = true;
      } else if (mvDual && mvScreen) {
        mvDual.hidden = true;
        mvScreen.hidden = false;
        if (src) mvScreen.src = src;
        if (w) mvScreen.setAttribute("width", w);
        if (h) mvScreen.setAttribute("height", h);
        mvScreen.alt = capText || "KansoCast GPUI screenshot";
      }

      if (mvCaption) mvCaption.textContent = capText;
      if (mvTag) mvTag.textContent = tagText;
      return;
    }

    const modBtn = ev.target.closest(".mod-key");
    if (modBtn) {
      const pressed = modBtn.getAttribute("aria-pressed") === "true";
      modBtn.setAttribute("aria-pressed", pressed ? "false" : "true");
      updateModuleTally();
      return;
    }

    const tabBtn = ev.target.closest(".hub-tab");
    if (tabBtn) {
      const targetId = tabBtn.getAttribute("data-tab");
      if (targetId) {
        activateHubTab(targetId, { scroll: false, pushHash: true });
      }
      return;
    }

    const catBtn = ev.target.closest(".cat-pill");
    if (catBtn) {
      document.querySelectorAll(".cat-pill").forEach((c) => c.classList.remove("active"));
      catBtn.classList.add("active");
      filterTemplates();
      return;
    }

    if (ev.target.closest("#btn-toggle-overlays") && overlayGrid) {
      overlayGrid.classList.toggle("is-expanded");
      updateOverlayToggleButton(false);
    }
  });

  if (searchEl) {
    searchEl.addEventListener("input", filterTemplates);
  }

  if (pluginSearchEl) {
    pluginSearchEl.addEventListener("input", () => {
      const q = pluginSearchEl.value.trim().toLowerCase();
      document.querySelectorAll("#hub-plugins .hub-item").forEach((card) => {
        const hay = (card.getAttribute("data-search") || "").toLowerCase();
        card.hidden = Boolean(q && !hay.includes(q));
      });
    });
  }

  window.addEventListener("hashchange", syncFromHash);
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", () => {
      syncFromHash();
      filterTemplates();
    });
  } else {
    syncFromHash();
    filterTemplates();
  }
})();
