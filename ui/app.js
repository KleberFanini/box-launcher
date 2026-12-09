// PokeAFK Multi-Launcher UI Controller
(function() {
  'use strict';

  // Platform Detection (macOS vs Windows/Linux)
  const isMac = (typeof navigator !== 'undefined') &&
    (navigator.platform?.toUpperCase().includes('MAC') ||
     navigator.userAgent?.toUpperCase().includes('MAC'));

  if (isMac) {
    document.body.classList.add('is-mac');
  }

  // DOM Elements
  const accountButtons = document.querySelectorAll('.account-btn');
  const btnCollapse = document.getElementById('btn-collapse');
  const btnGrid = document.getElementById('btn-grid');
  const btnReload = document.getElementById('btn-reload');
  const btnTwitch = document.getElementById('btn-twitch');
  const btnMute = document.getElementById('btn-mute');
  const iconVolumeHigh = btnMute.querySelector('.icon-volume-high');
  const iconVolumeX = btnMute.querySelector('.icon-volume-x');

  // Adapt tooltips for macOS (Cmd+ vs Ctrl+)
  if (isMac) {
    document.querySelectorAll('[title]').forEach(el => {
      el.title = el.title.replace(/Ctrl\+/g, 'Cmd+');
    });
  }

  // Local State
  let state = {
    active_account: 1,
    is_grid: false,
    is_muted: false,
    is_twitch: false,
    sidebar_collapsed: false
  };

  // Helper to safely call Tauri invoke
  async function invokeTauri(cmd, args = {}) {
    if (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke) {
      try {
        return await window.__TAURI__.core.invoke(cmd, args);
      } catch (err) {
        console.error(`[Tauri] Error executing ${cmd}:`, err);
      }
    } else {
      console.warn(`[Tauri] __TAURI__.core.invoke not available (running in browser preview?)`);
    }
  }

  // Update UI components according to state
  function updateUI(newState) {
    if (!newState) return;
    state = { ...state, ...newState };

    // Update account buttons
    accountButtons.forEach(btn => {
      const acc = parseInt(btn.dataset.account, 10);
      if (acc === state.active_account && !state.is_grid && !state.is_twitch) {
        btn.classList.add('active');
      } else {
        btn.classList.remove('active');
      }
    });

    // Update Grid button
    if (state.is_grid && !state.is_twitch) {
      btnGrid.classList.add('active');
      document.body.classList.add('is-grid');
    } else {
      btnGrid.classList.remove('active');
      document.body.classList.remove('is-grid');
    }

    // Update Twitch button
    if (btnTwitch) {
      btnTwitch.classList.toggle('active', !!state.is_twitch);
    }

    // Update Sidebar Collapsed state
    document.body.classList.toggle('sidebar-collapsed', !!state.sidebar_collapsed);

    // Update Mute button
    if (state.is_muted) {
      btnMute.classList.add('muted');
      iconVolumeHigh.style.display = 'none';
      iconVolumeX.style.display = 'block';
    } else {
      btnMute.classList.remove('muted');
      iconVolumeHigh.style.display = 'block';
      iconVolumeX.style.display = 'none';
    }
  }

  // Event Listeners for Account Buttons
  accountButtons.forEach(btn => {
    btn.addEventListener('click', () => {
      const account = parseInt(btn.dataset.account, 10);
      invokeTauri('switch_account', { account });
      // Optimistic update
      updateUI({ active_account: account, is_grid: false, is_twitch: false });
    });
  });

  // Event Listener for Sidebar Collapse
  if (btnCollapse) {
    btnCollapse.addEventListener('click', () => {
      invokeTauri('toggle_sidebar');
      updateUI({ sidebar_collapsed: !state.sidebar_collapsed });
    });
  }

  // Event Listener for Grid Mode
  btnGrid.addEventListener('click', () => {
    invokeTauri('toggle_grid');
    // Optimistic toggle
    updateUI({ is_grid: !state.is_grid, is_twitch: false });
  });

  // Event Listener for Multi-Twitch Tab
  if (btnTwitch) {
    btnTwitch.addEventListener('click', () => {
      invokeTauri('toggle_twitch');
      updateUI({ is_twitch: !state.is_twitch });
    });
  }

  // Event Listener for Reload
  btnReload.addEventListener('click', () => {
    // Add visual click animation
    btnReload.style.transform = 'rotate(180deg)';
    setTimeout(() => {
      btnReload.style.transform = '';
    }, 300);
    invokeTauri('reload_active');
  });

  // Event Listener for Mute
  btnMute.addEventListener('click', () => {
    invokeTauri('toggle_mute');
    // Optimistic toggle
    updateUI({ is_muted: !state.is_muted });
  });

  // Keyboard Shortcuts (when UI has focus)
  window.addEventListener('keydown', (e) => {
    // On macOS use Cmd (metaKey), on Windows/Linux use Ctrl (ctrlKey)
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

  // Listen for backend State Sync events
  async function initBackendSync() {
    if (window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen) {
      try {
        await window.__TAURI__.event.listen('state-changed', (event) => {
          updateUI(event.payload);
        });
      } catch (err) {
        console.error('[Tauri] Failed to listen to state-changed:', err);
      }
    }

    // Initial fetch of state from backend (if needed)
    try {
      const initialState = await invokeTauri('get_launcher_state');
      if (initialState) {
        updateUI(initialState);
      }
    } catch(e) {}
  }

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
    if (state.sidebar_collapsed) return;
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

  // Initialize once DOM is ready with a safe delay to let event loop start
  window.addEventListener('load', () => {
    setTimeout(() => {
      initBackendSync();
      pollSystemStats();
      setInterval(pollSystemStats, 2000);
    }, 800);
  });
})();
