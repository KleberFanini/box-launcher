// PokeBox 4 UI Controller — Barra Individual por Conta (C1–C4) + Sincronização Real TopIdle + Sidebar + Segundo Plano
(function() {
  'use strict';

  const NUM_ACCOUNTS = 4;

  const isMac = (typeof navigator !== 'undefined') &&
    (navigator.platform?.toUpperCase().includes('MAC') ||
     navigator.userAgent?.toUpperCase().includes('MAC'));

  if (isMac) {
    document.body.classList.add('is-mac');
  }

  // DOM Elements — Sidebar & Stage
  const accountButtons = document.querySelectorAll('.account-btn');
  const btnCollapse = document.getElementById('btn-collapse');
  const btnGrid = document.getElementById('btn-grid');
  const btnReload = document.getElementById('btn-reload');
  const btnTwitch = document.getElementById('btn-twitch');
  const btnMonitor = document.getElementById('btn-monitor');
  const btnMute = document.getElementById('btn-mute');
  const iconVolumeHigh = btnMute.querySelector('.icon-volume-high');
  const iconVolumeX = btnMute.querySelector('.icon-volume-x');
  const stage = document.getElementById('stage');

  if (isMac) {
    document.querySelectorAll('[title]').forEach(el => {
      el.title = el.title.replace(/Ctrl\+/g, 'Cmd+');
    });
  }

  // Registro para limpeza de timers e listeners no beforeunload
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
    loaded_accounts: [1, 2, 3, 4],
    detached_accounts: [],
    muted_accounts: []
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
  // CONSTRÓI AS 4 JANELAS/PAINÉIS DE CONTA COM BARRA PRÓPRIA
  // =========================================================
  const panelRefs = {};

  function buildAccountPanels() {
    if (!stage) return;
    stage.innerHTML = '';

    for (let acc = 1; acc <= NUM_ACCOUNTS; acc++) {
      const panel = document.createElement('section');
      panel.className = 'account-panel loaded' + (acc === 1 ? ' visible' : '');
      panel.id = `panel-${acc}`;
      panel.dataset.account = String(acc);

      panel.innerHTML = `
        <header class="panel-bar acc-border-${acc}">
          <div class="panel-left">
            <span class="panel-acc-dot acc-dot-${acc}" aria-hidden="true"></span>
            <div class="panel-icon">
              <svg class="panel-prism-svg" viewBox="0 0 128 128" width="16" height="16" aria-hidden="true">
                <rect width="128" height="128" rx="28" fill="#191628"/>
                <rect x="20" y="20" width="39" height="39" rx="11" fill="#a855f7"/>
                <rect x="69" y="20" width="39" height="39" rx="11" fill="#22d3ee"/>
                <rect x="20" y="69" width="39" height="39" rx="11" fill="#06b6d4" opacity="0.72"/>
                <rect x="69" y="69" width="39" height="39" rx="11" fill="#7c3aed" opacity="0.8"/>
                <circle cx="64" cy="64" r="22" fill="#0e0e14"/>
                <path d="M64 42 L69.5 58.5 L86 64 L69.5 69.5 L64 86 L58.5 69.5 L42 64 L58.5 58.5 Z" fill="#f59e0b"/>
              </svg>
              <div class="panel-sprite-clip">
                <span class="panel-sprite-bg"></span>
                <img class="panel-sprite-img" alt="" />
              </div>
              <span class="panel-online-dot"></span>
            </div>
            <span class="panel-title">Conta ${acc}</span>
            <span class="panel-trainer"></span>
          </div>

          <div class="panel-right">
            <button class="panel-vote-btn waiting" data-action="vote" title="Entre na conta do PokeAFK para sincronizar automaticamente o voto do TopIdle">
              <span class="panel-vote-coin">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
                  <circle cx="12" cy="12" r="9"></circle>
                  <path d="M14.5 9.5a3 3 0 1 0 0 5"></path>
                </svg>
              </span>
              <span class="panel-vote-text">Aguardando login</span>
            </button>

            <div class="panel-sep"></div>

            <button class="panel-lives-btn" data-action="lives" title="Abrir aba Multi-Twitch (Ctrl+T)">
              <span>Lives</span>
              <span class="panel-lives-count">0</span>
            </button>

            <div class="panel-sep"></div>

            <div class="panel-actions">
              <button class="panel-icon-btn" data-action="mute" title="Mutar/Desmutar Conta ${acc}">
                <svg class="ic-vol-on" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                  <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon>
                  <path d="M15.54 8.46a5 5 0 0 1 0 7.07"></path>
                </svg>
                <svg class="ic-vol-off" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" style="display: none;">
                  <polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon>
                  <line x1="23" y1="9" x2="17" y2="15"></line>
                  <line x1="17" y1="9" x2="23" y2="15"></line>
                </svg>
              </button>

              <button class="panel-icon-btn" data-action="reload" title="Recarregar Conta ${acc}">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                  <path d="M21.5 2v6h-6M21.34 15.57a10 10 0 1 1-.57-8.38l5.67-5.67"></path>
                </svg>
              </button>

              <button class="panel-icon-btn" data-action="expand" title="Expandir Conta ${acc} / Alternar Grade 2x2">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                  <polyline points="15 3 21 3 21 9"></polyline>
                  <polyline points="9 21 3 21 3 15"></polyline>
                  <line x1="21" y1="3" x2="14" y2="10"></line>
                  <line x1="3" y1="21" x2="10" y2="14"></line>
                </svg>
              </button>

              <button class="panel-icon-btn" data-action="popout" title="Transferir Conta ${acc} para janela separada">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                  <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"></path>
                  <polyline points="15 3 21 3 21 9"></polyline>
                  <line x1="10" y1="14" x2="21" y2="3"></line>
                </svg>
              </button>

              <button class="panel-icon-btn close-btn" data-action="close" title="Descarregar Conta ${acc} da memória RAM">
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round">
                  <line x1="18" y1="6" x2="6" y2="18"></line>
                  <line x1="6" y1="6" x2="18" y2="18"></line>
                </svg>
              </button>
            </div>
          </div>
        </header>
        <div class="panel-body">
          <span class="panel-status-msg">Carregando Conta ${acc}...</span>
          <div class="panel-body-actions">
            <button class="panel-open-btn" data-action="reopen" style="display: none;">Abrir Conta ${acc}</button>
            <button class="panel-open-btn panel-btn-secondary" data-action="focus-detached" style="display: none;">Focar Janela</button>
            <button class="panel-open-btn" data-action="redock" style="display: none;">Trazer de Volta</button>
          </div>
        </div>
      `;

      const panelIcon = panel.querySelector('.panel-icon');
      const spriteBg = panel.querySelector('.panel-sprite-bg');
      const spriteImg = panel.querySelector('.panel-sprite-img');
      const titleEl = panel.querySelector('.panel-title');
      const trainerEl = panel.querySelector('.panel-trainer');
      const voteBtn = panel.querySelector('[data-action="vote"]');
      const voteText = panel.querySelector('.panel-vote-text');
      const livesBtn = panel.querySelector('[data-action="lives"]');
      const livesCount = panel.querySelector('.panel-lives-count');
      const muteBtn = panel.querySelector('[data-action="mute"]');
      const icVolOn = muteBtn.querySelector('.ic-vol-on');
      const icVolOff = muteBtn.querySelector('.ic-vol-off');
      const reloadBtn = panel.querySelector('[data-action="reload"]');
      const expandBtn = panel.querySelector('[data-action="expand"]');
      const popoutBtn = panel.querySelector('[data-action="popout"]');
      const closeBtn = panel.querySelector('[data-action="close"]');
      const statusMsg = panel.querySelector('.panel-status-msg');
      const reopenBtn = panel.querySelector('[data-action="reopen"]');
      const focusDetachedBtn = panel.querySelector('[data-action="focus-detached"]');
      const redockBtn = panel.querySelector('[data-action="redock"]');

      voteBtn.addEventListener('click', () => {
        const vs = voteStatuses[acc];
        const customUrl = (vs && vs.vote_url) ? vs.vote_url : null;
        invokeTauri('open_topidle_vote', { account: acc, customUrl });
        setTimeout(() => invokeTauri('refresh_vote_status', { account: acc }), 3000);
      });

      voteBtn.addEventListener('contextmenu', (e) => {
        e.preventDefault();
        invokeTauri('refresh_vote_status', { account: acc });
      });

      livesBtn.addEventListener('click', () => {
        invokeTauri('toggle_twitch');
        updateUI({ is_twitch: !state.is_twitch });
      });

      muteBtn.addEventListener('click', () => {
        invokeTauri('toggle_account_mute', { account: acc });
      });

      reloadBtn.addEventListener('click', () => {
        invokeTauri('reload_account', { account: acc });
      });

      expandBtn.addEventListener('click', () => {
        if (state.is_grid) {
          invokeTauri('switch_account', { account: acc });
          updateUI({ active_account: acc, is_grid: false, is_twitch: false });
        } else {
          invokeTauri('toggle_grid');
          updateUI({ is_grid: true, is_twitch: false });
        }
      });

      popoutBtn.addEventListener('click', () => {
        invokeTauri('open_instance_window', { account: acc });
      });

      closeBtn.addEventListener('click', () => {
        invokeTauri('close_account', { account: acc });
      });

      reopenBtn.addEventListener('click', () => {
        invokeTauri('switch_account', { account: acc });
      });

      focusDetachedBtn.addEventListener('click', () => {
        invokeTauri('open_instance_window', { account: acc });
      });

      redockBtn.addEventListener('click', () => {
        invokeTauri('redock_instance_window', { account: acc });
      });

      if (spriteImg) {
        spriteImg.addEventListener('error', () => {
          if (panelIcon) panelIcon.classList.remove('has-sprite');
          spriteImg.removeAttribute('src');
        });
      }

      stage.appendChild(panel);
      panelRefs[acc] = {
        panel,
        panelIcon,
        spriteBg,
        spriteImg,
        titleEl,
        trainerEl,
        voteBtn,
        voteText,
        livesBtn,
        livesCount,
        muteBtn,
        icVolOn,
        icVolOff,
        statusMsg,
        reopenBtn,
        focusDetachedBtn,
        redockBtn
      };
    }
  }

  // =========================================================
  // SINCRONIZAÇÃO EM TEMPO REAL DO VOTO TOPIDLE POR CONTA
  // =========================================================
  const voteStatuses = {};

  function applyVoteStatus(status) {
    if (!status || typeof status.account !== 'number') return;
    voteStatuses[status.account] = status;
    renderVoteButton(status.account);
  }

  function setPanelSprite(ref, spriteUrl, spriteMeta) {
    if (!ref || !ref.panelIcon || !ref.spriteImg || !ref.spriteBg) return;
    if (spriteUrl && spriteMeta) {
      const parts = String(spriteMeta).split('|');
      const w = Math.max(12, parseFloat(parts[0]) || 32);
      const h = Math.max(12, parseFloat(parts[1]) || 32);
      const bgSize = parts[2] || 'auto';
      const bgPos = parts[3] || '0px 0px';
      const bgRepeat = parts[4] || 'no-repeat';
      const scale = Math.min(18 / w, 18 / h);
      ref.spriteImg.style.display = 'none';
      ref.spriteImg.removeAttribute('src');
      ref.spriteBg.style.display = 'block';
      ref.spriteBg.style.width = `${w}px`;
      ref.spriteBg.style.height = `${h}px`;
      ref.spriteBg.style.backgroundImage = `url("${spriteUrl.replace(/"/g, '\\"')}")`;
      ref.spriteBg.style.backgroundSize = bgSize;
      ref.spriteBg.style.backgroundPosition = bgPos;
      ref.spriteBg.style.backgroundRepeat = bgRepeat;
      ref.spriteBg.style.transform = `translate(-50%, -50%) scale(${scale})`;
      ref.panelIcon.classList.add('has-sprite');
    } else if (spriteUrl) {
      ref.spriteBg.style.display = 'none';
      ref.spriteBg.style.backgroundImage = '';
      ref.spriteImg.style.display = 'block';
      if (ref.spriteImg.getAttribute('src') !== spriteUrl) {
        ref.spriteImg.src = spriteUrl;
      }
      ref.panelIcon.classList.add('has-sprite');
    } else {
      ref.panelIcon.classList.remove('has-sprite');
      ref.spriteBg.style.display = 'none';
      ref.spriteBg.style.backgroundImage = '';
      ref.spriteImg.style.display = 'none';
      ref.spriteImg.removeAttribute('src');
    }
  }

  function renderVoteButton(acc) {
    const ref = panelRefs[acc];
    if (!ref) return;

    const loadedSet = new Set(state.loaded_accounts || []);
    const detachedSet = new Set(state.detached_accounts || []);
    const isLoaded = loadedSet.has(acc) || detachedSet.has(acc);
    const vs = voteStatuses[acc];

    ref.voteBtn.classList.remove('ready', 'active', 'waiting');

    if (!isLoaded) {
      setPanelSprite(ref, null, null);
      if (ref.titleEl) ref.titleEl.textContent = `Conta ${acc}`;
      ref.trainerEl.textContent = '';
      ref.voteBtn.classList.add('waiting');
      ref.voteText.textContent = 'TopIdle';
      ref.voteBtn.title = `Conta ${acc} descarregada · Abra a conta para sincronizar o voto TopIdle`;
      return;
    }

    if (!vs || !vs.logged_in) {
      setPanelSprite(ref, null, null);
      if (ref.titleEl) ref.titleEl.textContent = `Conta ${acc}`;
      ref.trainerEl.textContent = '';
      ref.voteBtn.classList.add('waiting');
      ref.voteText.textContent = 'Aguardando login';
      ref.voteBtn.title = `Conta ${acc}: entre na sua conta do PokeAFK para sincronizar automaticamente o voto do TopIdle · Clique para abrir TopIdle`;
      return;
    }

    setPanelSprite(ref, vs.trainer_sprite || null, vs.trainer_sprite_meta || null);
    const who = vs.trainer_name ? vs.trainer_name : `Conta ${acc}`;
    if (ref.titleEl) ref.titleEl.textContent = who;
    ref.trainerEl.textContent = vs.trainer_name ? `· C${acc}` : '';

    if (vs.active) {
      ref.voteBtn.classList.add('active');
      ref.voteText.textContent = vs.time_text ? `Voto ativo · ${vs.time_text}` : 'Voto ativo';
      const detail = vs.raw_text || '+5% de XP ativo';
      const renewHint = vs.ready ? ' · Renovação já disponível no TopIdle!' : '';
      ref.voteBtn.title = `${who} · ${detail}${renewHint} · Sincronizado com PokeAFK (botão direito: atualizar)`;
    } else if (vs.ready) {
      ref.voteBtn.classList.add('ready');
      ref.voteText.textContent = 'Votar agora';
      const detail = vs.raw_text || 'Vote e ganhe +5% de XP por 12 horas';
      ref.voteBtn.title = `${who} · ${detail} · Clique para votar no TopIdle já preenchido para ${who}`;
    } else {
      ref.voteText.textContent = vs.time_text ? `Voto em ${vs.time_text}` : 'Em cooldown';
      const detail = vs.raw_text || 'Aguardando próximo voto no TopIdle';
      ref.voteBtn.title = `${who} · ${detail} · Sincronizado com PokeAFK (botão direito: atualizar)`;
    }
  }

  function renderAllVoteButtons() {
    for (let acc = 1; acc <= NUM_ACCOUNTS; acc++) {
      renderVoteButton(acc);
    }
  }

  // =========================================================
  // ATUALIZAÇÃO DA INTERFACE (SIDEBAR + PAINÉIS POR CONTA)
  // =========================================================
  function updateUI(newState) {
    if (!newState) return;
    state = { ...state, ...newState };

    const loadedSet = new Set(state.loaded_accounts || []);
    const detachedSet = new Set(state.detached_accounts || []);
    const mutedSet = new Set(state.muted_accounts || []);
    const modKey = isMac ? 'Cmd' : 'Ctrl';
    const liveCount = state.twitch_live_count || 0;

    // Sidebar account buttons
    accountButtons.forEach(btn => {
      const acc = parseInt(btn.dataset.account, 10);
      const isLoaded = loadedSet.has(acc);
      const isDetached = detachedSet.has(acc);
      btn.classList.toggle('active', acc === state.active_account && !state.is_grid && !state.is_twitch);
      const dot = btn.querySelector('.status-dot');
      if (dot) dot.classList.toggle('online', isLoaded || isDetached);
      btn.title = isDetached
        ? `Conta ${acc} (${modKey}+${acc}) · Rodando em janela separada`
        : isLoaded
          ? `Conta ${acc} (${modKey}+${acc}) · Ativa · Botão direito: descarregar da RAM`
          : `Conta ${acc} (${modKey}+${acc}) · Descarregada (0 MB RAM) · Clique para abrir`;
    });

    // Stage layout (Individual vs Grid 2x2 vs Twitch)
    if (stage) {
      stage.classList.toggle('grid-mode', !!state.is_grid && !state.is_twitch);
      stage.style.display = state.is_twitch ? 'none' : '';
    }

    for (let acc = 1; acc <= NUM_ACCOUNTS; acc++) {
      const ref = panelRefs[acc];
      if (!ref) continue;
      const isLoaded = loadedSet.has(acc);
      const isDetached = detachedSet.has(acc);
      const isMuted = state.is_muted || mutedSet.has(acc);

      ref.panel.classList.toggle('loaded', isLoaded || isDetached);
      ref.panel.classList.toggle('visible', !state.is_twitch && (state.is_grid || acc === state.active_account));

      ref.livesCount.textContent = String(liveCount);
      ref.livesBtn.classList.toggle('has-lives', liveCount > 0);

      ref.muteBtn.classList.toggle('muted', isMuted);
      ref.icVolOn.style.display = isMuted ? 'none' : 'block';
      ref.icVolOff.style.display = isMuted ? 'block' : 'none';

      if (isDetached) {
        ref.statusMsg.textContent = `Conta ${acc} está rodando em janela separada`;
        ref.reopenBtn.style.display = 'none';
        ref.focusDetachedBtn.style.display = 'inline-block';
        ref.redockBtn.style.display = 'inline-block';
      } else if (isLoaded) {
        ref.statusMsg.textContent = `Carregando Conta ${acc}...`;
        ref.reopenBtn.style.display = 'none';
        ref.focusDetachedBtn.style.display = 'none';
        ref.redockBtn.style.display = 'none';
      } else {
        ref.statusMsg.textContent = `Conta ${acc} descarregada (0 MB RAM)`;
        ref.reopenBtn.style.display = 'inline-block';
        ref.focusDetachedBtn.style.display = 'none';
        ref.redockBtn.style.display = 'none';
      }
      renderVoteButton(acc);
    }

    // Botão Grid 2x2
    if (state.is_grid && !state.is_twitch) {
      btnGrid.classList.add('active');
      document.body.classList.add('is-grid');
    } else {
      btnGrid.classList.remove('active');
      document.body.classList.remove('is-grid');
    }

    // Botão Twitch
    if (btnTwitch) {
      btnTwitch.classList.toggle('active', !!state.is_twitch);
    }

    // Sidebar colapsada
    document.body.classList.toggle('sidebar-collapsed', !!state.sidebar_collapsed);

    // Mute global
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

  // =========================================================
  // EVENTOS DA SIDEBAR
  // =========================================================
  accountButtons.forEach(btn => {
    btn.addEventListener('click', () => {
      const account = parseInt(btn.dataset.account, 10);
      invokeTauri('switch_account', { account });
      const detachedSet = new Set(state.detached_accounts || []);
      const nextLoaded = detachedSet.has(account)
        ? (state.loaded_accounts || [])
        : Array.from(new Set([...(state.loaded_accounts || []), account]));
      updateUI({ active_account: account, is_grid: false, is_twitch: false, loaded_accounts: nextLoaded });
    });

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

  if (btnMonitor) {
    btnMonitor.addEventListener('click', () => {
      invokeTauri('open_mini_monitor');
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
    if (isMod && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'h') {
      e.preventDefault();
      invokeTauri('send_to_background');
      return;
    }
    if (isMod && !e.altKey && !e.shiftKey) {
      const key = e.key.toLowerCase();
      if (['1', '2', '3', '4'].includes(key)) {
        e.preventDefault();
        const acc = parseInt(key, 10);
        invokeTauri('switch_account', { account: acc });
        const detachedSet = new Set(state.detached_accounts || []);
        const nextLoaded = (detachedSet.has(acc) || state.loaded_accounts.includes(acc))
          ? state.loaded_accounts
          : [...state.loaded_accounts, acc];
        updateUI({ active_account: acc, is_grid: false, is_twitch: false, loaded_accounts: nextLoaded });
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
      } else if (key === 'm') {
        e.preventDefault();
        invokeTauri('open_mini_monitor');
      } else if (key === 'r') {
        e.preventDefault();
        invokeTauri('reload_active');
      }
    }
  });

  // =========================================================
  // SINCRONIZAÇÃO COM BACKEND TAURI
  // =========================================================
  const mainWinTray = document.getElementById('main-win-tray');
  const mainWinMin = document.getElementById('main-win-min');
  const mainWinMax = document.getElementById('main-win-max');
  const mainWinClose = document.getElementById('main-win-close');
  const mainIcMax = document.getElementById('main-ic-max');
  const mainIcRestore = document.getElementById('main-ic-restore');
  const mainTbDrag = document.getElementById('main-tb-drag');

  function updateMainMaxIcon(isMax) {
    if (!mainIcMax || !mainIcRestore) return;
    mainIcMax.style.display = isMax ? 'none' : 'block';
    mainIcRestore.style.display = isMax ? 'block' : 'none';
  }

  if (mainTbDrag) {
    mainTbDrag.addEventListener('dblclick', async () => {
      const isMax = await invokeTauri('window_toggle_maximize');
      if (typeof isMax === 'boolean') updateMainMaxIcon(isMax);
    });
  }
  if (mainWinTray) mainWinTray.addEventListener('click', () => invokeTauri('send_to_background'));
  if (mainWinMin) mainWinMin.addEventListener('click', () => invokeTauri('window_minimize'));
  if (mainWinMax) {
    mainWinMax.addEventListener('click', async () => {
      const isMax = await invokeTauri('window_toggle_maximize');
      if (typeof isMax === 'boolean') updateMainMaxIcon(isMax);
    });
  }
  if (mainWinClose) mainWinClose.addEventListener('click', () => invokeTauri('window_close'));

  let receivedLiveState = false;
  async function initBackendSync() {
    if (window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen) {
      try {
        const un1 = await window.__TAURI__.event.listen('state-changed', (event) => {
          receivedLiveState = true;
          updateUI(event.payload);
        });
        const un2 = await window.__TAURI__.event.listen('vote-status-changed', (event) => {
          applyVoteStatus(event.payload);
        });
        const un3 = await window.__TAURI__.event.listen('window-maximized-changed', (event) => {
          updateMainMaxIcon(!!event.payload);
        });
        cleanupCallbacks.push(un1, un2, un3);
      } catch (err) {
        console.error('[Tauri] Failed to register listeners:', err);
      }
    }

    try {
      const isMax = await invokeTauri('window_is_maximized');
      if (typeof isMax === 'boolean') updateMainMaxIcon(isMax);
    } catch {}

    try {
      const initialState = await invokeTauri('get_launcher_state');
      if (initialState && !receivedLiveState) updateUI(initialState);
    } catch {}

    try {
      const statuses = await invokeTauri('get_vote_statuses');
      if (Array.isArray(statuses)) {
        statuses.forEach(applyVoteStatus);
      }
      invokeTauri('refresh_vote_status', { account: null });
    } catch {}
  }

  // Monitor de CPU/RAM do processo PokeBox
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

  let isPollingStats = false;
  async function pollSystemStats() {
    if (isPollingStats || document.hidden || state.sidebar_collapsed) return;
    isPollingStats = true;
    try {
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
        sysMonitor.title = `LightDeck: CPU ${cpu}% | RAM ${ramMb} MB (${ramPct}% de ${totalGb} GB) • ${procs} processos`;
      }
    } finally {
      isPollingStats = false;
    }
  }

  window.addEventListener('beforeunload', () => {
    activeIntervals.forEach((id) => clearInterval(id));
    cleanupCallbacks.forEach((fn) => {
      try { if (typeof fn === 'function') fn(); } catch {}
    });
  });

  window.addEventListener('load', () => {
    buildAccountPanels();
    renderAllVoteButtons();
    initBackendSync();
    pollSystemStats();
    activeIntervals.push(setInterval(pollSystemStats, 3000));
  });
})();
