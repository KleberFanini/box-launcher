// PokeBox 4 UI Controller — Custom Titlebar + Grid Desktop Zoom + Baixo Consumo de RAM
(function() {
  'use strict';

  const VOTE_STORAGE_KEY = 'pokebox_topidle_cooldowns_v1';
  const VOTE_COOLDOWN_MS = 12 * 60 * 60 * 1000; // 12 horas por conta
  const GRID_ZOOM_STORAGE_KEY = 'pokebox_grid_zoom_v1';

  const isMac = (typeof navigator !== 'undefined') &&
    (navigator.platform?.toUpperCase().includes('MAC') ||
     navigator.userAgent?.toUpperCase().includes('MAC'));

  if (isMac) {
    document.body.classList.add('is-mac');
  }

  // DOM Elements — Sidebar
  const accountButtons = document.querySelectorAll('.account-btn');
  const btnCollapse = document.getElementById('btn-collapse');
  const btnGrid = document.getElementById('btn-grid');
  const btnReload = document.getElementById('btn-reload');
  const btnTwitch = document.getElementById('btn-twitch');
  const btnMute = document.getElementById('btn-mute');
  const iconVolumeHigh = btnMute.querySelector('.icon-volume-high');
  const iconVolumeX = btnMute.querySelector('.icon-volume-x');

  // DOM Elements — Custom Titlebar
  const tbTitle = document.getElementById('tb-title');
  const tbTabs = document.querySelectorAll('.tb-tab[data-account]');
  const btnNewInstance = document.getElementById('btn-new-instance');
  const titlebarDrag = document.getElementById('titlebar-drag');
  const gridZoomCtrl = document.getElementById('grid-zoom-ctrl');
  const btnZoomOut = document.getElementById('btn-zoom-out');
  const btnZoomReset = document.getElementById('btn-zoom-reset');
  const btnZoomIn = document.getElementById('btn-zoom-in');
  const btnVote = document.getElementById('btn-vote');
  const tbVoteText = document.getElementById('tb-vote-text');
  const btnTitleLives = document.getElementById('btn-title-lives');
  const tbLivesCount = document.getElementById('tb-lives-count');
  const btnPopout = document.getElementById('btn-popout');
  const btnPin = document.getElementById('btn-pin');
  const btnTitleReload = document.getElementById('btn-title-reload');
  const btnWinMin = document.getElementById('btn-win-min');
  const btnWinMax = document.getElementById('btn-win-max');
  const btnWinClose = document.getElementById('btn-win-close');
  const iconMax = btnWinMax ? btnWinMax.querySelector('.icon-max') : null;
  const iconRestore = btnWinMax ? btnWinMax.querySelector('.icon-restore') : null;

  if (isMac) {
    document.querySelectorAll('[title]').forEach(el => {
      el.title = el.title.replace(/Ctrl\+/g, 'Cmd+');
    });
  }

  // Registro de recursos para limpeza no beforeunload (evita vazamento de timers/listeners)
  const cleanupCallbacks = [];
  const activeIntervals = [];

  // Local State
  let state = {
    active_account: 1,
    is_grid: false,
    is_muted: false,
    is_twitch: false,
    sidebar_collapsed: false,
    always_on_top: false,
    twitch_live_count: 0,
    grid_zoom: 0.65,
    grid_zoom_auto: true,
    effective_grid_zoom: 0.65,
    loaded_accounts: [1, 2, 3, 4]
  };

  async function invokeTauri(cmd, args = {}) {
    if (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke) {
      try {
        return await window.__TAURI__.core.invoke(cmd, args);
      } catch (err) {
        console.error(`[Tauri] Error executing ${cmd}:`, err);
      }
    }
  }

  // =========================================================
  // PERSISTÊNCIA DE ZOOM DO MODO GRADE 2x2 (DESKTOP FORÇADO)
  // =========================================================
  function loadSavedGridZoom() {
    try {
      const raw = localStorage.getItem(GRID_ZOOM_STORAGE_KEY);
      if (!raw) return { auto: true, zoom: 0.65 };
      const parsed = JSON.parse(raw);
      return {
        auto: parsed.auto !== false,
        zoom: typeof parsed.zoom === 'number' ? Math.max(0.5, Math.min(1.0, parsed.zoom)) : 0.65
      };
    } catch {
      return { auto: true, zoom: 0.65 };
    }
  }

  function saveGridZoom(auto, zoom) {
    try {
      localStorage.setItem(GRID_ZOOM_STORAGE_KEY, JSON.stringify({ auto, zoom }));
    } catch {}
  }

  function applyGridZoom(zoom, auto) {
    const clamped = Math.round(Math.max(0.5, Math.min(1.0, zoom)) * 100) / 100;
    saveGridZoom(auto, clamped);
    invokeTauri('set_grid_zoom', { zoom: clamped, auto });
    updateUI({
      grid_zoom: clamped,
      grid_zoom_auto: auto,
      effective_grid_zoom: auto ? state.effective_grid_zoom : clamped
    });
  }

  // =========================================================
  // TIMER PERSISTENTE DE VOTO TOPIDLE (LOCALSTORAGE POR CONTA)
  // =========================================================
  function loadVoteCooldowns() {
    try {
      const raw = localStorage.getItem(VOTE_STORAGE_KEY);
      if (!raw) return {};
      const parsed = JSON.parse(raw);
      return (parsed && typeof parsed === 'object') ? parsed : {};
    } catch {
      return {};
    }
  }

  function saveVoteCooldowns(map) {
    try {
      localStorage.setItem(VOTE_STORAGE_KEY, JSON.stringify(map));
    } catch {}
  }

  function setVoteCooldown(account, untilMs = Date.now() + VOTE_COOLDOWN_MS) {
    const map = loadVoteCooldowns();
    map[String(account)] = untilMs;
    saveVoteCooldowns(map);
    renderVoteButton();
  }

  function clearVoteCooldown(account) {
    const map = loadVoteCooldowns();
    delete map[String(account)];
    saveVoteCooldowns(map);
    renderVoteButton();
  }

  function formatRemaining(ms) {
    const totalMinutes = Math.ceil(ms / 60000);
    if (totalMinutes <= 1) return 'Voto em 1 min';
    const hours = Math.floor(totalMinutes / 60);
    const mins = totalMinutes % 60;
    if (hours >= 1 && mins === 0) return `Voto em ${hours} h`;
    if (hours >= 1) return `Voto em ${hours} h ${mins}m`;
    return `Voto em ${mins} min`;
  }

  function renderVoteButton() {
    if (!btnVote || !tbVoteText) return;
    const acc = state.active_account || 1;
    const map = loadVoteCooldowns();
    const until = Number(map[String(acc)] || 0);
    const remaining = until - Date.now();

    if (remaining > 0) {
      btnVote.classList.remove('ready');
      tbVoteText.textContent = formatRemaining(remaining);
      const nextDate = new Date(until).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
      btnVote.title = `Conta ${acc}: próximo voto às ${nextDate} · Clique para abrir TopIdle · Botão direito: resetar timer`;
    } else {
      btnVote.classList.add('ready');
      tbVoteText.textContent = 'Votar agora';
      btnVote.title = `Conta ${acc}: voto disponível no TopIdle! Clique para abrir e iniciar o cooldown de 12 h`;
    }
  }

  // =========================================================
  // ATUALIZAÇÃO DA INTERFACE (SIDEBAR + CUSTOM TITLEBAR)
  // =========================================================
  function updateMaximizeIcon(isMaximized) {
    if (!iconMax || !iconRestore) return;
    iconMax.style.display = isMaximized ? 'none' : 'block';
    iconRestore.style.display = isMaximized ? 'block' : 'none';
  }

  function updateUI(newState) {
    if (!newState) return;
    state = { ...state, ...newState };

    const loadedSet = new Set(state.loaded_accounts || []);
    const modKey = isMac ? 'Cmd' : 'Ctrl';

    // Título da barra superior
    if (tbTitle) {
      if (state.is_twitch) {
        tbTitle.textContent = 'Multi-Twitch';
      } else if (state.is_grid) {
        tbTitle.textContent = 'Grid 2x2';
      } else {
        tbTitle.textContent = `Conta ${state.active_account}`;
      }
    }

    // Controle de Zoom Desktop (exibido somente no Modo Grid 2x2)
    if (gridZoomCtrl && btnZoomReset) {
      const showZoom = !!state.is_grid && !state.is_twitch;
      gridZoomCtrl.style.display = showZoom ? 'inline-flex' : 'none';
      if (showZoom) {
        const pct = Math.round((state.effective_grid_zoom || state.grid_zoom || 0.65) * 100);
        btnZoomReset.textContent = state.grid_zoom_auto ? `Auto ${pct}%` : `${pct}%`;
      }
    }

    // Botões da sidebar e abas da titlebar (indicando carregada vs descarregada)
    accountButtons.forEach(btn => {
      const acc = parseInt(btn.dataset.account, 10);
      const isLoaded = loadedSet.has(acc);
      btn.classList.toggle('active', acc === state.active_account && !state.is_grid && !state.is_twitch);
      const dot = btn.querySelector('.status-dot');
      if (dot) dot.classList.toggle('online', isLoaded);
      btn.title = isLoaded
        ? `Conta ${acc} (${modKey}+${acc}) · Ativa · Botão direito: descarregar e liberar RAM`
        : `Conta ${acc} (${modKey}+${acc}) · Descarregada (0 MB RAM) · Clique para reabrir`;
    });

    tbTabs.forEach(tab => {
      const acc = parseInt(tab.dataset.account, 10);
      const isLoaded = loadedSet.has(acc);
      tab.classList.toggle('active', acc === state.active_account && !state.is_grid && !state.is_twitch);
      tab.classList.toggle('unloaded', !isLoaded);
      tab.title = isLoaded
        ? `Conta ${acc} (${modKey}+${acc}) · Botão direito: descarregar da RAM`
        : `Conta ${acc} (${modKey}+${acc}) · Descarregada · Clique para abrir`;
    });

    // Grid
    if (state.is_grid && !state.is_twitch) {
      btnGrid.classList.add('active');
      document.body.classList.add('is-grid');
    } else {
      btnGrid.classList.remove('active');
      document.body.classList.remove('is-grid');
    }

    // Multi-Twitch e contador de Lives
    if (btnTwitch) {
      btnTwitch.classList.toggle('active', !!state.is_twitch);
    }
    if (tbLivesCount) {
      const count = state.twitch_live_count || 0;
      tbLivesCount.textContent = String(count);
      if (btnTitleLives) {
        btnTitleLives.classList.toggle('has-lives', count > 0);
        btnTitleLives.classList.toggle('active', !!state.is_twitch);
      }
    }

    // Pin (Always on Top)
    if (btnPin) {
      btnPin.classList.toggle('active', !!state.always_on_top);
    }

    // Sidebar minimizada
    document.body.classList.toggle('sidebar-collapsed', !!state.sidebar_collapsed);

    // Mute
    if (state.is_muted) {
      btnMute.classList.add('muted');
      iconVolumeHigh.style.display = 'none';
      iconVolumeX.style.display = 'block';
    } else {
      btnMute.classList.remove('muted');
      iconVolumeHigh.style.display = 'block';
      iconVolumeX.style.display = 'none';
    }

    renderVoteButton();
  }

  // =========================================================
  // EVENTOS DA CUSTOM TITLEBAR
  // =========================================================
  tbTabs.forEach(tab => {
    tab.addEventListener('click', () => {
      const account = parseInt(tab.dataset.account, 10);
      invokeTauri('switch_account', { account });
      const nextLoaded = Array.from(new Set([...(state.loaded_accounts || []), account]));
      updateUI({ active_account: account, is_grid: false, is_twitch: false, loaded_accounts: nextLoaded });
    });

    tab.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      const account = parseInt(tab.dataset.account, 10);
      invokeTauri('close_account', { account });
    });
  });

  if (btnZoomOut) {
    btnZoomOut.addEventListener('click', () => {
      const current = state.effective_grid_zoom || state.grid_zoom || 0.65;
      applyGridZoom(current - 0.05, false);
    });
  }

  if (btnZoomIn) {
    btnZoomIn.addEventListener('click', () => {
      const current = state.effective_grid_zoom || state.grid_zoom || 0.65;
      applyGridZoom(current + 0.05, false);
    });
  }

  if (btnZoomReset) {
    btnZoomReset.addEventListener('click', () => {
      applyGridZoom(0.65, true);
    });
  }

  if (btnNewInstance) {
    btnNewInstance.addEventListener('click', () => {
      invokeTauri('open_instance_window', { account: null });
    });
  }

  if (btnPopout) {
    btnPopout.addEventListener('click', () => {
      invokeTauri('open_instance_window', { account: state.active_account || 1 });
    });
  }

  if (btnVote) {
    btnVote.addEventListener('click', () => {
      const acc = state.active_account || 1;
      invokeTauri('open_topidle_vote', { account: acc, customUrl: null });
      setVoteCooldown(acc);
    });

    btnVote.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      clearVoteCooldown(state.active_account || 1);
    });
  }

  if (btnTitleLives) {
    btnTitleLives.addEventListener('click', () => {
      invokeTauri('toggle_twitch');
      updateUI({ is_twitch: !state.is_twitch });
    });
  }

  if (btnPin) {
    btnPin.addEventListener('click', async () => {
      const pinned = await invokeTauri('window_toggle_pin');
      if (typeof pinned === 'boolean') {
        updateUI({ always_on_top: pinned });
      }
    });
  }

  if (btnTitleReload) {
    btnTitleReload.addEventListener('click', () => {
      invokeTauri('reload_active');
    });
  }

  if (titlebarDrag) {
    titlebarDrag.addEventListener('dblclick', async () => {
      const isMax = await invokeTauri('window_toggle_maximize');
      if (typeof isMax === 'boolean') updateMaximizeIcon(isMax);
    });
  }

  if (btnWinMin) {
    btnWinMin.addEventListener('click', () => invokeTauri('window_minimize'));
  }
  if (btnWinMax) {
    btnWinMax.addEventListener('click', async () => {
      const isMax = await invokeTauri('window_toggle_maximize');
      if (typeof isMax === 'boolean') updateMaximizeIcon(isMax);
    });
  }
  if (btnWinClose) {
    btnWinClose.addEventListener('click', () => invokeTauri('window_close'));
  }

  // =========================================================
  // EVENTOS DA SIDEBAR
  // =========================================================
  accountButtons.forEach(btn => {
    btn.addEventListener('click', () => {
      const account = parseInt(btn.dataset.account, 10);
      invokeTauri('switch_account', { account });
      const nextLoaded = Array.from(new Set([...(state.loaded_accounts || []), account]));
      updateUI({ active_account: account, is_grid: false, is_twitch: false, loaded_accounts: nextLoaded });
    });

    // Clique direito: fecha/descarrega a conta da memória RAM mantendo login salvo
    btn.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      const account = parseInt(btn.dataset.account, 10);
      invokeTauri('close_account', { account });
    });
  });

  if (btnCollapse) {
    btnCollapse.addEventListener('click', () => {
      invokeTauri('toggle_sidebar');
      updateUI({ sidebar_collapsed: !state.sidebar_collapsed });
    });
  }

  btnGrid.addEventListener('click', () => {
    invokeTauri('toggle_grid');
    updateUI({ is_grid: !state.is_grid, is_twitch: false });
  });

  if (btnTwitch) {
    btnTwitch.addEventListener('click', () => {
      invokeTauri('toggle_twitch');
      updateUI({ is_twitch: !state.is_twitch });
    });
  }

  btnReload.addEventListener('click', () => {
    btnReload.style.transform = 'rotate(180deg)';
    setTimeout(() => {
      btnReload.style.transform = '';
    }, 300);
    invokeTauri('reload_active');
  });

  btnMute.addEventListener('click', () => {
    invokeTauri('toggle_mute');
    updateUI({ is_muted: !state.is_muted });
  });

  window.addEventListener('keydown', (e) => {
    const isMod = isMac ? (e.metaKey && !e.ctrlKey) : (e.ctrlKey && !e.metaKey);
    if (isMod && !e.altKey && !e.shiftKey) {
      const key = e.key.toLowerCase();
      if (['1', '2', '3', '4'].includes(key)) {
        e.preventDefault();
        const acc = parseInt(key, 10);
        invokeTauri('switch_account', { account: acc });
        updateUI({ active_account: acc, is_grid: false, is_twitch: false });
      } else if (key === 'g') {
        e.preventDefault();
        invokeTauri('toggle_grid');
        updateUI({ is_grid: !state.is_grid, is_twitch: false });
      } else if (key === 'b') {
        e.preventDefault();
        invokeTauri('toggle_sidebar');
        updateUI({ sidebar_collapsed: !state.sidebar_collapsed });
      } else if (key === 't') {
        e.preventDefault();
        invokeTauri('toggle_twitch');
        updateUI({ is_twitch: !state.is_twitch });
      } else if (key === 'r') {
        e.preventDefault();
        invokeTauri('reload_active');
      }
    }
  });

  window.addEventListener('storage', (e) => {
    if (e.key === VOTE_STORAGE_KEY) {
      renderVoteButton();
    }
  });

  // =========================================================
  // SINCRONIZAÇÃO COM BACKEND TAURI
  // =========================================================
  async function initBackendSync() {
    if (window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen) {
      try {
        const un1 = await window.__TAURI__.event.listen('state-changed', (event) => {
          updateUI(event.payload);
        });
        const un2 = await window.__TAURI__.event.listen('window-maximized-changed', (event) => {
          updateMaximizeIcon(!!event.payload);
        });
        const un3 = await window.__TAURI__.event.listen('topidle-opened', (event) => {
          const payload = event.payload;
          if (payload && payload.account) {
            setVoteCooldown(payload.account);
          }
        });
        cleanupCallbacks.push(un1, un2, un3);
      } catch (err) {
        console.error('[Tauri] Failed to register listeners:', err);
      }
    }

    try {
      // Restaura preferência salva de zoom do modo grade
      const savedZoom = loadSavedGridZoom();
      await invokeTauri('set_grid_zoom', { zoom: savedZoom.zoom, auto: savedZoom.auto });

      const initialState = await invokeTauri('get_launcher_state');
      if (initialState) updateUI(initialState);

      const isMax = await invokeTauri('window_is_maximized');
      if (typeof isMax === 'boolean') updateMaximizeIcon(isMax);
    } catch {}
  }

  // Monitor de CPU/RAM do processo PokeBox (assíncrono e pausado se janela oculta)
  const sysMonitor = document.getElementById('sys-monitor');
  const sysCpuVal = document.getElementById('sys-cpu-val');
  const sysCpuBar = document.getElementById('sys-cpu-bar');
  const sysRamVal = document.getElementById('sys-ram-val');
  const sysRamBar = document.getElementById('sys-ram-bar');

  function setBarLevel(barEl, pct) {
    if (!barEl) return;
    barEl.style.width = `${pct}%`;
    barEl.classList.remove('warn', 'crit');
    if (pct >= 85) {
      barEl.classList.add('crit');
    } else if (pct >= 60) {
      barEl.classList.add('warn');
    }
  }

  async function pollSystemStats() {
    if (document.hidden || state.sidebar_collapsed) return;
    const stats = await invokeTauri('get_system_stats');
    if (!stats) return;

    const cpu = Math.max(0, Math.min(100, stats.cpu_percent || 0));
    const ramPct = Math.max(0, Math.min(100, stats.ram_percent || 0));
    const ramMb = stats.app_ram_mb || 0;
    const ramText = ramMb >= 1024 ? `${(ramMb / 1024).toFixed(1)}G` : `${ramMb}M`;

    if (sysCpuVal) sysCpuVal.textContent = `${cpu}%`;
    if (sysRamVal) sysRamVal.textContent = ramText;
    setBarLevel(sysCpuBar, cpu);
    setBarLevel(sysRamBar, ramPct);

    if (sysMonitor) {
      const procs = stats.proc_count || 1;
      const totalGb = typeof stats.ram_total_gb === 'number' ? stats.ram_total_gb.toFixed(1) : '?';
      sysMonitor.title = `PokeBox 4: CPU ${cpu}% | RAM ${ramMb} MB (${ramPct}% de ${totalGb} GB) • ${procs} processos`;
    }
  }

  window.addEventListener('beforeunload', () => {
    activeIntervals.forEach((id) => clearInterval(id));
    cleanupCallbacks.forEach((fn) => {
      try { if (typeof fn === 'function') fn(); } catch {}
    });
  });

  window.addEventListener('load', () => {
    renderVoteButton();
    activeIntervals.push(setInterval(renderVoteButton, 30000));
    setTimeout(() => {
      initBackendSync();
      pollSystemStats();
      activeIntervals.push(setInterval(pollSystemStats, 3000));
    }, 500);
  });
})();
