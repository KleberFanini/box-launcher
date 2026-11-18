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
  const btnGrid = document.getElementById('btn-grid');
  const btnReload = document.getElementById('btn-reload');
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
    is_muted: false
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
      if (acc === state.active_account && !state.is_grid) {
        btn.classList.add('active');
      } else {
        btn.classList.remove('active');
      }
    });

    // Update Grid button
    if (state.is_grid) {
      btnGrid.classList.add('active');
      document.body.classList.add('is-grid');
    } else {
      btnGrid.classList.remove('active');
      document.body.classList.remove('is-grid');
    }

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
      updateUI({ active_account: account, is_grid: false });
    });
  });

  // Event Listener for Grid Mode
  btnGrid.addEventListener('click', () => {
    invokeTauri('toggle_grid');
    // Optimistic toggle
    updateUI({ is_grid: !state.is_grid });
  });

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
        updateUI({ active_account: acc, is_grid: false });
      } else if (key === 'g') {
        e.preventDefault();
        invokeTauri('toggle_grid');
        updateUI({ is_grid: !state.is_grid });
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

  // Initialize once DOM is ready with a safe delay to let event loop start
  window.addEventListener('load', () => {
    setTimeout(initBackendSync, 800);
  });
})();
