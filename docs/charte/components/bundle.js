/* @ds-bundle: {"format":4,"namespace":"Mirador","components":[{"name":"Mark"},{"name":"Button"},{"name":"StatusBadge"},{"name":"Toggle"},{"name":"Segmented"},{"name":"RequestCard"},{"name":"WorkspaceCard"},{"name":"CommandBar"},{"name":"Notch"},{"name":"Toast"},{"name":"MiradorApp"}]} */
/* Mirador — composants de la charte, écrits sans JSX ni étape de build.
   Ils lisent window.React et window.ReactDOM (18) et s'exposent sous window.Mirador.
   Ce sont des références de rendu et de comportement : l'app les reprend en SwiftUI. */
(function () {
  'use strict';
  var React = window.React;
  var h = React.createElement;
  var useState = React.useState;
  var useEffect = React.useEffect;
  var useRef = React.useRef;

  function cx() {
    var out = [];
    for (var i = 0; i < arguments.length; i++) if (arguments[i]) out.push(arguments[i]);
    return out.join(' ');
  }

  /* Apparence : « system » suit le Mac (prefers-color-scheme), « light » / « dark » forcent, « inherit » laisse le parent décider. */
  function useScheme(pref) {
    var mq = typeof window.matchMedia === 'function' ? window.matchMedia('(prefers-color-scheme: dark)') : null;
    var s = useState(mq ? mq.matches : false); var dark = s[0], setDark = s[1];
    useEffect(function () {
      if (!mq) return undefined;
      function f(e) { setDark(e.matches); }
      if (mq.addEventListener) mq.addEventListener('change', f); else if (mq.addListener) mq.addListener(f);
      return function () { if (mq.removeEventListener) mq.removeEventListener('change', f); else if (mq.removeListener) mq.removeListener(f); };
    }, []);
    if (pref === 'light' || pref === 'dark') return pref;
    if (pref === 'inherit') return undefined;
    return dark ? 'dark' : 'light';
  }

  /* ---------- Icônes (équivalents des SF Symbols de la charte) ---------- */
  function Icon(p) {
    var paths = {
      check: ['M3 8.5 6.5 12 13 4.5'],
      triangle: ['M8 2.5 14 13H2Z', 'M8 6.5v3'],
      arrow: ['M3 8h10', 'M9 4l4 4-4 4'],
      out: ['M6 3h7v7', 'M13 3 4 12'],
      grid: ['M2.5 2.5h4.5v4.5H2.5Z', 'M9 2.5h4.5v4.5H9Z', 'M2.5 9h4.5v4.5H2.5Z', 'M9 9h4.5v4.5H9Z'],
      list: ['M6 4h7.5', 'M6 8h7.5', 'M6 12h7.5', 'M2.5 3.2l1 1 1.6-1.8', 'M2.5 7.2l1 1 1.6-1.8', 'M2.5 11.2l1 1 1.6-1.8'],
      gear: ['M8 5.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5Z', 'M8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2M3.4 3.4l1.4 1.4M11.2 11.2l1.4 1.4M3.4 12.6l1.4-1.4M11.2 4.8l1.4-1.4'],
      sidebar: ['M2 3h12v10H2Z', 'M6 3v10'],
      folder: ['M2 4.5h4l1.5 1.5H14v6.5H2Z'],
      chevron: ['M6 4l4 4-4 4'],
      trash: ['M3 4.5h10', 'M6.5 4.5V3h3v1.5', 'M4.5 4.5l.7 8.5h5.6l.7-8.5']
    }[p.name] || [];
    var sz = p.size || 14;
    return h('svg', { width: sz, height: sz, viewBox: '0 0 16 16', fill: 'none', stroke: 'currentColor', strokeWidth: p.w || 1.6, strokeLinecap: 'round', strokeLinejoin: 'round', 'aria-hidden': 'true', className: cx('mi-icon', p.className) },
      paths.map(function (d, i) { return h('path', { key: i, d: d }); }));
  }

  /* ---------- Mark : L'objectif (bague fine). « brand » : lentille orange, pour l'icône et les fichiers ; « mono » : tout à l'encre, dans l'app. ---------- */
  function Mark(p) {
    var w = p.size || 32;
    return h('svg', {
      className: cx('mi-mark', p.reverse && 'is-reverse', p.tone === 'mono' && 'is-mono'), width: w, height: w, viewBox: '0 0 64 64',
      role: p.label ? 'img' : undefined, 'aria-label': p.label || undefined, 'aria-hidden': p.label ? undefined : 'true'
    },
      h('circle', { className: 'mi-mark-ring', cx: 32, cy: 32, r: 25, fill: 'none', strokeWidth: 5 }),
      h('circle', { className: 'mi-mark-lens', cx: 32, cy: 32, r: 12 }),
      h('circle', { className: 'mi-mark-glint', cx: 27.4, cy: 27.4, r: 3.5 }));
  }

  /* ---------- Button : capsules, comme les boutons de macOS 26 ---------- */
  function Button(p) {
    return h('button', {
      type: 'button', disabled: p.disabled, onClick: p.onClick, 'aria-label': p.ariaLabel,
      className: cx('mi-btn', 'mi-btn--' + (p.variant || 'secondary'), p.size === 'sm' && 'mi-btn--sm', p.size === 'lg' && 'mi-btn--lg', p.className)
    }, p.children);
  }

  /* ---------- StatusBadge ---------- */
  var STATUS = {
    waiting: { word: 'À toi', cls: 'sig' },
    running: { word: 'En cours', cls: 'run' },
    done: { word: 'À relire', cls: 'done' },
    idle: { word: 'Au repos', cls: 'idle' },
    error: { word: 'Erreur', cls: 'err' }
  };
  function Glyph(status, still) {
    if (status === 'done') return h(Icon, { name: 'check', size: 11, w: 2.2 });
    if (status === 'error') return h(Icon, { name: 'triangle', size: 11 });
    return h('span', { className: cx('mi-dot', 'mi-dot--' + status, still && 'is-still') });
  }
  function StatusBadge(p) {
    var s = STATUS[p.status] || STATUS.idle;
    var label = p.label || (p.count ? p.count + ' ' + s.word.toLowerCase() : s.word);
    return h('span', { className: cx('mi-badge', 'mi-badge--' + s.cls) }, Glyph(p.status), label);
  }

  /* ---------- Toggle (interrupteur) ---------- */
  function Toggle(p) {
    var st = useState(!!p.defaultChecked); var on = p.checked !== undefined ? p.checked : st[0];
    function flip() { var n = !on; if (p.checked === undefined) st[1](n); if (p.onChange) p.onChange(n); }
    return h('button', { type: 'button', role: 'switch', 'aria-checked': on, 'aria-label': p.label, className: cx('mi-toggle', on && 'is-on'), onClick: flip }, h('span', { className: 'mi-toggle-knob' }));
  }

  /* ---------- Segmented (contrôle segmenté) ---------- */
  function Segmented(p) {
    var opts = p.options || [];
    var st = useState(p.defaultValue || (opts[0] && opts[0].value)); var val = p.value !== undefined ? p.value : st[0];
    return h('div', { className: 'mi-seg', role: 'radiogroup', 'aria-label': p.label },
      opts.map(function (o) {
        var on = o.value === val;
        return h('button', { key: o.value, type: 'button', role: 'radio', 'aria-checked': on, className: cx('mi-seg-item', on && 'is-on'), onClick: function () { if (p.value === undefined) st[1](o.value); if (p.onChange) p.onChange(o.value); } }, o.label);
      }));
  }

  /* ---------- RequestCard ---------- */
  function RequestCard(p) {
    var notch = p.tone === 'notch';
    var size = notch || p.size === 'sm' ? 'sm' : 'md';
    var isQ = p.kind === 'question';
    var actions = isQ
      ? (p.options || []).map(function (o) {
        return h(Button, { key: o, size: size, variant: 'secondary', onClick: function () { if (p.onAnswer) p.onAnswer(o); } }, o);
      })
      : [
        h(Button, { key: 'a', size: size, variant: 'primary', onClick: p.onAllow }, 'Autoriser'),
        h(Button, { key: 't', size: size, variant: 'secondary', onClick: p.onAlways }, notch ? 'Toujours' : 'Toujours autoriser'),
        h(Button, { key: 'r', size: size, variant: 'deny', onClick: p.onDeny }, 'Refuser')
      ];
    actions.push(h(Button, { key: 'o', size: size, variant: 'quiet', onClick: p.onOpen }, isQ ? 'Répondre dans Cursor' : 'Ouvrir dans Cursor'));
    return h('article', { className: cx('mi-req', notch && 'mi-req--notch', p.flat && 'mi-req--flat'), 'aria-label': (isQ ? 'Question' : 'Autorisation') + ', ' + p.workspace },
      h('div', { className: 'mi-req-top' },
        notch
          ? h('div', { className: 'mi-req-meta' }, p.workspace + ' · ' + p.session)
          : h('div', null,
            p.onSelect ? h('button', { type: 'button', className: 'mi-req-ws', onClick: p.onSelect }, p.workspace) : h('div', { className: 'mi-req-ws' }, p.workspace),
            h('div', { className: 'mi-req-meta' }, (p.client ? p.client + ' · ' : '') + p.session)),
        notch ? null : h(StatusBadge, { status: 'waiting', label: isQ ? 'Question' : 'Autorisation' })),
      h('div', { className: 'mi-req-text' }, p.text),
      !isQ && p.command ? h('div', { className: 'mi-code' }, p.command) : null,
      h('div', { className: 'mi-row' }, actions));
  }

  /* ---------- WorkspaceCard ---------- */
  function WorkspaceCard(p) {
    return h('button', { type: 'button', className: cx('mi-ws', p.selected && 'is-selected'), onClick: p.onClick, 'aria-pressed': p.selected === undefined ? undefined : !!p.selected },
      h('span', { className: 'mi-ws-top' }, h('span', { className: 'mi-ws-name' }, p.name), h(Icon, { name: 'chevron', size: 12, className: 'mi-ws-chev' })),
      h('span', { className: 'mi-ws-meta' }, p.client + ' · ' + p.repos),
      h(StatusBadge, { status: p.status || 'idle', count: p.status === 'idle' ? null : p.count }),
      h('span', { className: 'mi-ws-last' }, p.summary || 'Aucune session ouverte.'));
  }

  /* ---------- CommandBar ---------- */
  function detect(projects, text) {
    var t = (text || '').toLowerCase();
    for (var i = 0; i < projects.length; i++) {
      var keys = projects[i].keys || [];
      for (var j = 0; j < keys.length; j++) if (t.indexOf(keys[j]) !== -1) return projects[i].id;
    }
    return null;
  }
  function CommandBar(p) {
    var projects = p.projects || [];
    var st = useState(p.defaultValue || ''); var text = st[0], setText = st[1];
    var ch = useState(null); var chosen = ch[0], setChosen = ch[1];
    var inputRef = useRef(null);
    var id = chosen || detect(projects, text);
    var proj = projects.filter(function (x) { return x.id === id; })[0];
    var open = text.trim().length > 3;
    function launch() {
      if (!text.trim() || !proj) return;
      if (p.onLaunch) p.onLaunch(text.trim(), proj);
      setText(''); setChosen(null);
    }
    useEffect(function () {
      function onKey(e) { if ((e.metaKey || e.ctrlKey) && e.key === 'k' && inputRef.current) { e.preventDefault(); inputRef.current.focus(); } }
      window.addEventListener('keydown', onKey);
      return function () { window.removeEventListener('keydown', onKey); };
    }, []);
    return h('div', { className: 'mi-cmd' },
      h('label', { className: cx('mi-cmd-field', open && 'is-open') },
        h(Icon, { name: 'arrow', size: 13, className: 'mi-cmd-icon' }),
        h('input', {
          ref: inputRef, value: text, 'aria-label': 'Demander une tâche à Mirador',
          placeholder: p.placeholder || 'Demande à Mirador…',
          onChange: function (e) { setText(e.target.value); if (!e.target.value.trim()) setChosen(null); },
          onKeyDown: function (e) { if (e.key === 'Enter') launch(); if (e.key === 'Escape') { setText(''); setChosen(null); } }
        }),
        h('span', { className: 'mi-kbd' }, '⌘K')),
      open ? h('div', { className: 'mi-cmd-pop', role: 'dialog', 'aria-label': 'Projet de la demande' },
        h('span', { className: 'mi-overline' }, 'Projet'),
        h('div', { className: 'mi-cmd-proj' },
          h('div', null,
            h('div', { className: cx('mi-cmd-name', !proj && 'is-missing') }, proj ? proj.name : 'Projet non détecté'),
            h('div', { className: 'mi-ws-meta' }, proj ? proj.client + ' · ' + proj.repos + (chosen ? ' · choisi' : ' · détecté') : 'Choisis-le ci-dessous')),
          h(Button, { variant: 'accent', disabled: !proj, onClick: launch }, 'Lancer dans Cursor')),
        h('div', { className: 'mi-row mi-row--tight' }, projects.map(function (x) {
          return h('button', { key: x.id, type: 'button', className: cx('mi-chip', x.id === id && 'is-on'), 'aria-pressed': x.id === id, onClick: function () { setChosen(x.id); } }, x.name);
        })),
        h('span', { className: 'mi-help' }, 'La demande arrive pré-remplie dans l’extension Claude Code du bon workspace.')) : null);
  }

  /* ---------- Notch ---------- */
  function Notch(p) {
    var reqs = p.requests || [];
    var o = useState(!!p.defaultOpen); var open = o[0], setOpen = o[1];
    var n = reqs.length;
    var label = n ? n + (n > 1 ? ' demandes' : ' demande') : 'Tout roule';
    // « Thème de l'encoche » : sombre par défaut, quel que soit le thème de l'app.
    var theme = p.theme || 'dark'; var reverse = theme === 'dark';
    useEffect(function () {
      if (!open) return undefined;
      function onKey(e) { if (e.key === 'Escape') setOpen(false); }
      window.addEventListener('keydown', onKey);
      return function () { window.removeEventListener('keydown', onKey); };
    }, [open]);
    function act(r, action, value) { if (p.onAction) p.onAction(r.id, action, value); }
    if (!open) {
      return h('button', { type: 'button', 'data-theme': theme, style: p.style, className: cx('mi-notch', n && 'has-signal'), onClick: function () { setOpen(true); }, 'aria-label': 'Ouvrir l’encoche Mirador, ' + label },
        h(Mark, { size: 18, reverse: reverse, tone: 'mono' }),
        h('span', { className: 'mi-notch-label' }, label),
        n ? h('span', { className: 'mi-notch-dot' }) : h('span', { className: 'mi-notch-ring' }));
    }
    return h('div', { className: 'mi-notch-open', 'data-theme': theme, style: p.style, role: 'dialog', 'aria-label': 'Encoche Mirador' },
      h('div', { className: 'mi-notch-head' },
        h('span', { className: 'mi-notch-title' }, h(Mark, { size: 18, reverse: reverse, tone: 'mono' }), label),
        h('span', { className: 'mi-row mi-row--tight' },
          p.onOpenApp ? h('button', { type: 'button', className: 'mi-notch-link', onClick: function () { setOpen(false); p.onOpenApp(); } }, 'Ouvrir Mirador') : null,
          h('button', { type: 'button', className: 'mi-notch-link', onClick: function () { setOpen(false); } }, 'Réduire'))),
      n ? null : h('div', { className: 'mi-notch-empty' }, 'Rien ne t’attend. ' + (p.running || 0) + ' sessions en cours.'),
      reqs.slice(0, 3).map(function (r) {
        return h(RequestCard, {
          key: r.id, tone: 'notch', workspace: r.workspace, session: r.session, kind: r.kind, text: r.text, command: r.command, options: r.options,
          onAllow: function () { act(r, 'allow'); }, onAlways: function () { act(r, 'always'); }, onDeny: function () { act(r, 'deny'); },
          onAnswer: function (v) { act(r, 'answer', v); }, onOpen: function () { act(r, 'open'); }
        });
      }),
      n > 3 ? h('div', { className: 'mi-notch-empty' }, '+ ' + (n - 3) + ' dans Mirador') : null);
  }

  /* ---------- Toast ---------- */
  function Toast(p) {
    if (!p.message) return null;
    return h('div', { className: 'mi-toast', role: 'status' }, h('span', { className: 'mi-dot mi-dot--waiting is-still' }), p.message);
  }

  /* ---------- Données de démonstration ---------- */
  var PROJECTS = [
    { id: 'portail', name: 'Jalon — Portail', client: 'Atelier Nord', repos: 'portail · studio · vitrine', path: '~/Code/atelier/jalon', keys: ['portail', 'oidc', 'jalon', 'studio', 'vitrine', 'sso'],
      status: { fait: 'Refresh token OIDC corrigé pour le studio.', valider: 'PR #42 : nouveau scope « studio », à tester en staging.', suite: 'Brancher la vitrine sur le portail.', bloque: 'Accès DNS côté Atelier Nord.' } },
    { id: 'clarte', name: 'Clarté Play — Bornes', client: 'Atelier Nord', repos: 'kiosk-shell · player-rpi', path: '~/Clarte', keys: ['borne', 'clart', 'kiosk', 'raspberry'],
      status: { fait: 'Lecteur de mur pour Raspberry Pi, première version.', valider: 'Logiciel de borne 0.3.15 avant le salon.', suite: 'Export USB des réponses.', bloque: 'Rien.' } },
    { id: 'flotte', name: 'Gestion de flotte', client: 'Atelier Nord', repos: 'flotte-api · flotte-web', path: '~/Code/atelier/flotte', keys: ['flotte', 'véhicule', 'vehicule'],
      status: { fait: 'Fiches véhicules et import du parc.', valider: 'PR #12.', suite: 'Alertes de contrôle technique.', bloque: 'Rien.' } },
    { id: 'commissions', name: 'Commissions', client: 'Coopérative du Vallon', repos: 'commissions-app · commissions-api', path: '~/Code/commissions', keys: ['commissions', 'commission', 'cgp'],
      status: { fait: 'Règles de rétrocession du T4.', valider: 'PR #88.', suite: 'Export PDF des commissions.', bloque: 'Rien.' } },
    { id: 'site', name: 'Refonte du site', client: 'Studio Bleu', repos: 'site-wp', path: '~/Code/studio-bleu/site', keys: ['site', 'refonte', 'wordpress'],
      status: { fait: 'Maquette des pages services validée.', valider: 'Rien pour l’instant.', suite: 'Intégrer les 4 pages restantes.', bloque: 'Textes définitifs.' } },
    { id: 'seo', name: 'SEO Studio Bleu', client: 'Studio Bleu', repos: 'seo-site', path: '~/Code/studio-bleu/seo', keys: ['seo', 'balise', 'studio bleu'],
      status: { fait: 'Audit technique.', valider: 'Liste des mots-clés.', suite: 'Balises title des pages services.', bloque: 'Rien.' } },
    { id: 'recettes', name: 'Recettes', client: 'Perso', repos: 'recettes', path: '~/Code/recettes', keys: ['recettes', 'cuisine'],
      status: { fait: 'Rien depuis trois semaines.', valider: 'Rien.', suite: 'Mise à jour de Stripe.', bloque: 'Rien.' } }
  ];
  var SESSIONS = [
    { id: 's1', ws: 'portail', session: 'Scope studio OIDC', status: 'waiting', kind: 'permission', text: 'Claude veut lancer une migration sur la base de dev.', command: 'psql $DEV_DB -f migrations/014_studio_scope.sql' },
    { id: 's2', ws: 'portail', session: 'Refresh token vitrine', status: 'running', text: 'Tests e2e en cours, 14 sur 22.' },
    { id: 's3', ws: 'clarte', session: 'Export USB des réponses', status: 'waiting', kind: 'question', text: 'Quel format pour l’export des réponses ?', options: ['Un fichier par code', 'Un fichier unique', 'Les deux'] },
    { id: 's4', ws: 'clarte', session: 'Lecteur Raspberry Pi', status: 'running', text: 'Compile le lecteur, deuxième passe de tests.' },
    { id: 's5', ws: 'commissions', session: 'Commissions T4', status: 'done', text: 'Fait : règles de rétrocession · À valider : PR #88 · Suite : export PDF.' },
    { id: 's6', ws: 'site', session: 'Pages services', status: 'running', text: 'Intègre la maquette, 3 pages sur 7.' },
    { id: 's7', ws: 'flotte', session: 'V1 parc véhicules', status: 'done', text: 'Fait : véhicules · À valider : PR #12 · Suite : alertes CT.' }
  ];
  var ISSUES = [
    { id: 'ELO-142', title: 'Export PDF des commissions', ws: 'commissions', q: 'Le PDF est destiné à qui ?', opts: ['Le CGP', 'Le client final', 'Les deux'], state: 'todo', prio: 'Haute' },
    { id: 'ELO-139', title: 'QR code illisible sur la borne mairie', ws: 'clarte', q: 'Ça touche quelles bornes ?', opts: ['Toutes', 'Mairie uniquement', 'À vérifier'], state: 'todo', prio: 'Urgente' },
    { id: 'ELO-131', title: 'Balises title des pages services', ws: 'seo', q: 'On part des mots-clés de l’audit ?', opts: ['Oui', 'Je te les envoie', 'Propose-moi'], state: 'todo', prio: 'Normale' },
    { id: 'ELO-120', title: 'Filtre par conseiller', ws: 'commissions', state: 'review', pr: 'PR #85 à relire', prio: 'Normale' }
  ];
  var SWATCHES = [
    { name: 'Orange (par défaut)', hex: null }, { name: 'Corail', hex: '#e0604f' }, { name: 'Rose', hex: '#d94a73' }, { name: 'Violet', hex: '#9a5bd0' },
    { name: 'Indigo', hex: '#5b5fc7' }, { name: 'Bleu', hex: '#2f74c0' }, { name: 'Sarcelle', hex: '#2a8f9a' }, { name: 'Vert', hex: '#3f9a5c' }, { name: 'Graphite', hex: '#6e6e73' }
  ];
  var RULES = ['Bash(npm run *)', 'Bash(pnpm *)', 'Bash(docker compose *)', 'Bash(pytest *)', 'Bash(git commit *)'];
  function proj(id) { return PROJECTS.filter(function (x) { return x.id === id; })[0]; }
  function count(list, status) { return list.filter(function (s) { return s.status === status; }).length; }
  function wsStatus(sessions, id) {
    var ss = sessions.filter(function (s) { return s.ws === id; });
    if (count(ss, 'waiting')) return 'waiting';
    if (count(ss, 'running')) return 'running';
    if (count(ss, 'done')) return 'done';
    return 'idle';
  }

  /* Couleur de texte lisible sur un aplat donné (noir ou blanc). */
  function onColor(hex) {
    var m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex || '');
    if (!m) return '#ffffff';
    var l = [m[1], m[2], m[3]].map(function (x) { var c = parseInt(x, 16) / 255; return c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4); });
    var lum = 0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2];
    return lum > 0.179 ? '#1d1d1f' : '#ffffff';
  }

  /* ---------- MiradorApp : l'écran complet ---------- */
  function MiradorApp(p) {
    var scheme = useScheme(p.theme || 'system');
    var a = useState(SESSIONS); var sessions = a[0], setSessions = a[1];
    var b = useState(ISSUES); var issues = b[0], setIssues = b[1];
    var c = useState(p.initialView || 'overview'); var view = c[0], setView = c[1];
    var e = useState(p.initialWorkspace || 'portail'); var sel = e[0], setSel = e[1];
    var f = useState(''); var toast = f[0], setToast = f[1];
    var g = useState(p.initialAppOpen !== false); var appOpen = g[0], setAppOpen = g[1];
    var k = useState('board'); var linMode = k[0], setLinMode = k[1];
    var r = useState(RULES); var rules = r[0], setRules = r[1];
    var sb = useState(true); var sideOpen = sb[0], setSideOpen = sb[1];
    var ac = useState(p.accent || null); var accent = ac[0], setAccent = ac[1];
    var bs = useState(p.buttons || 'color'); var btnStyle = bs[0], setBtnStyle = bs[1];
    useEffect(function () { setAccent(p.accent || null); }, [p.accent]);
    useEffect(function () { setBtnStyle(p.buttons || 'color'); }, [p.buttons]);
    var timer = useRef(null);
    function say(m) { setToast(m); clearTimeout(timer.current); timer.current = setTimeout(function () { setToast(''); }, 3200); }
    useEffect(function () { return function () { clearTimeout(timer.current); }; }, []);

    function resolve(id, text, msg) {
      setSessions(function (list) { return list.map(function (s) { return s.id === id ? Object.assign({}, s, { status: 'running', kind: null, text: text }) : s; }); });
      say(msg);
    }
    function onAction(id, action, value) {
      var s = sessions.filter(function (x) { return x.id === id; })[0]; if (!s) return;
      var w = proj(s.ws);
      if (action === 'allow') resolve(id, 'Reprend après ton autorisation.', 'Autorisé une fois · ' + s.session);
      if (action === 'always') { resolve(id, 'Reprend : règle ajoutée à tes autorisations.', 'Règle enregistrée · ' + s.session); if (s.command) setRules(function (l) { return l.concat(['Bash(' + s.command.split(' ')[0] + ' *)']); }); }
      if (action === 'deny') resolve(id, 'Refusé : Claude cherche une autre approche.', 'Refusé · ' + s.session);
      if (action === 'answer') resolve(id, 'Réponse : ' + value + '. Reprend le travail.', 'Réponse envoyée · ' + value);
      if (action === 'open') say('Cursor › ' + w.name + ' au premier plan, onglet « ' + s.session + ' ».');
    }
    function launchIssue(it) {
      if (it.state !== 'todo') return;
      setSessions(function (list) { return list.concat([{ id: 'i' + it.id, ws: it.ws, session: it.id + ' · ' + it.title, status: 'waiting', kind: 'question', text: it.q, options: it.opts }]); });
      setIssues(function (list) { return list.map(function (x) { return x.id === it.id ? Object.assign({}, x, { state: 'claude' }) : x; }); });
      say(it.id + ' → ' + proj(it.ws).name + ' : Claude a une question avant de démarrer.');
    }
    function launchText(text, pr) {
      setSessions(function (list) { return list.concat([{ id: 'n' + Date.now(), ws: pr.id, session: text.length > 44 ? text.slice(0, 42) + '…' : text, status: 'running', text: 'Session lancée depuis Mirador.' }]); });
      say('Cursor › ' + pr.name + ' : demande pré-remplie, session lancée.');
    }
    function simulate() {
      if (sessions.some(function (s) { return s.id === 'demo'; })) return;
      setSessions(function (list) { return list.concat([{ id: 'demo', ws: 'recettes', session: 'Mise à jour Stripe', status: 'waiting', kind: 'permission', text: 'Claude veut mettre à jour une dépendance de paiement.', command: 'npm install stripe@latest' }]); });
      say('Nouvelle demande · Recettes · Mise à jour Stripe');
    }
    function openWs(id) { setSel(id); setView('workspace'); }
    function reqProps(s) {
      var w = proj(s.ws);
      return {
        key: s.id, workspace: w.name, client: w.client, session: s.session, kind: s.kind, text: s.text, command: s.command, options: s.options,
        onSelect: function () { openWs(w.id); },
        onAllow: function () { onAction(s.id, 'allow'); }, onAlways: function () { onAction(s.id, 'always'); }, onDeny: function () { onAction(s.id, 'deny'); },
        onAnswer: function (v) { onAction(s.id, 'answer', v); }, onOpen: function () { onAction(s.id, 'open'); }
      };
    }

    var pending = sessions.filter(function (s) { return s.status === 'waiting'; });
    var notchReqs = pending.map(function (s) { return { id: s.id, workspace: proj(s.ws).name, session: s.session, kind: s.kind, text: s.text, command: s.command, options: s.options }; });
    var todo = issues.filter(function (x) { return x.state === 'todo'; }).length;
    var titles = { overview: 'Vue d’ensemble', linear: 'Linear', settings: 'Réglages', workspace: proj(sel) ? proj(sel).name : '' };

    /* Barre latérale : liste source, groupée par client */
    function sideItem(key, active, icon, label, onClick, trail) {
      return h('button', { key: key, type: 'button', className: cx('mi-side-item', active && 'is-active'), 'aria-current': active ? 'page' : undefined, onClick: onClick },
        icon, h('span', { className: 'mi-side-label' }, label), trail || null);
    }
    var groups = ['Atelier Nord', 'Coopérative du Vallon', 'Studio Bleu', 'Perso'];
    var side = h('nav', { className: 'mi-side', 'aria-label': 'Navigation' },
      h('div', { className: 'mi-side-group' },
        sideItem('overview', view === 'overview', h(Icon, { name: 'grid', className: 'mi-side-icon' }), 'Vue d’ensemble', function () { setView('overview'); }, pending.length ? h('span', { className: 'mi-side-count' }, pending.length) : null),
        sideItem('linear', view === 'linear', h(Icon, { name: 'list', className: 'mi-side-icon' }), 'Linear', function () { setView('linear'); }, todo ? h('span', { className: 'mi-side-num' }, todo) : null)),
      groups.map(function (gname) {
        return h('div', { key: gname, className: 'mi-side-group' },
          h('span', { className: 'mi-side-title' }, gname),
          PROJECTS.filter(function (w) { return w.client === gname; }).map(function (w) {
            var st = wsStatus(sessions, w.id);
            var nW = count(sessions.filter(function (s) { return s.ws === w.id; }), 'waiting');
            return sideItem(w.id, view === 'workspace' && sel === w.id, h('span', { className: 'mi-side-glyph' }, Glyph(st, st !== 'waiting')), w.name, function () { openWs(w.id); }, nW ? h('span', { className: 'mi-side-count' }, nW) : null);
          }));
      }),
      h('div', { className: 'mi-side-foot' },
        sideItem('settings', view === 'settings', h(Icon, { name: 'gear', className: 'mi-side-icon' }), 'Réglages', function () { setView('settings'); }),
        h('button', { type: 'button', className: 'mi-side-demo', onClick: simulate }, 'Simuler une demande')));

    /* Vue d'ensemble */
    var calm = PROJECTS.filter(function (w) { return wsStatus(sessions, w.id) !== 'waiting'; }).map(function (w) {
      var ss = sessions.filter(function (s) { return s.ws === w.id; });
      var st = wsStatus(sessions, w.id);
      var first = ss.filter(function (s) { return s.status === 'running'; })[0] || ss[0];
      return { w: w, status: st, count: count(ss, st), summary: first ? first.session + ' — ' + first.text : null, rank: { running: 0, done: 1, idle: 2 }[st] };
    }).sort(function (x, y) { return x.rank - y.rank; });
    var overview = h('div', { className: 'mi-page' },
      h('div', { className: 'mi-page-head' }, h('h1', { className: 'mi-page-title' }, 'Vue d’ensemble'),
        h('span', { className: 'mi-page-sub' }, pending.length ? pending.length + ' à toi · ' + count(sessions, 'running') + ' en cours · ' + count(sessions, 'done') + ' à relire' : 'Rien ne t’attend. Les sessions avancent.')),
      pending.length ? h('section', { className: 'mi-section' },
        h('h2', { className: 'mi-section-title is-signal' }, h('span', { className: 'mi-dot mi-dot--waiting' }), 'Besoin de toi'),
        h('div', { className: 'mi-grid mi-grid--req' }, pending.map(function (s) { return h(RequestCard, reqProps(s)); }))) : null,
      h('section', { className: 'mi-section' },
        h('h2', { className: 'mi-section-title' }, 'Workspaces'),
        h('div', { className: 'mi-grid mi-grid--ws' }, calm.map(function (x) {
          return h(WorkspaceCard, { key: x.w.id, name: x.w.name, client: x.w.client, repos: x.w.repos, status: x.status, count: x.count, summary: x.summary, onClick: function () { openWs(x.w.id); } });
        }))));

    /* Workspace */
    var W = proj(sel);
    var wsSess = sessions.filter(function (s) { return s.ws === sel; });
    var workspace = W ? h('div', { className: 'mi-page' },
      h('div', { className: 'mi-page-head mi-page-head--row' },
        h('div', null, h('h1', { className: 'mi-page-title' }, W.name), h('span', { className: 'mi-page-sub' }, W.client + ' · ' + W.repos)),
        h('div', { className: 'mi-row' },
          h(Button, { variant: 'secondary', onClick: function () { say('Nouvelle session dans ' + W.name + '.'); } }, 'Nouvelle session'),
          h(Button, { variant: 'accent', onClick: function () { say('Cursor › ' + W.name + ' au premier plan.'); } }, h(Icon, { name: 'out', size: 12, w: 1.8 }), 'Ouvrir dans Cursor'))),
      wsSess.filter(function (s) { return s.status === 'waiting'; }).map(function (s) { return h(RequestCard, Object.assign(reqProps(s), { onSelect: null })); }),
      h('section', { className: 'mi-section' },
        h('h2', { className: 'mi-section-title' }, 'Sessions'),
        h('div', { className: 'mi-group' }, wsSess.length ? wsSess.map(function (s) {
          return h('div', { key: s.id, className: 'mi-group-row' },
            h('span', { className: 'mi-group-glyph' }, Glyph(s.status, true)),
            h('div', { className: 'mi-group-main' }, h('div', { className: 'mi-group-title' }, s.session), h('div', { className: 'mi-group-sub' }, s.text)),
            h(StatusBadge, { status: s.status }),
            h(Button, { size: 'sm', variant: 'quiet', onClick: function () { onAction(s.id, 'open'); } }, 'Voir'));
        }) : h('div', { className: 'mi-group-row' }, h('div', { className: 'mi-group-sub' }, 'Aucune session. Lance une tâche depuis la barre du haut.'))))
      ,
      h('section', { className: 'mi-section' },
        h('h2', { className: 'mi-section-title' }, 'État du projet · STATUS.md'),
        h('div', { className: 'mi-group' }, [['Fait récemment', W.status.fait], ['À valider', W.status.valider], ['Prochaine étape', W.status.suite], ['Bloquants', W.status.bloque]].map(function (row) {
          return h('div', { key: row[0], className: 'mi-group-row' }, h('div', { className: 'mi-group-key' }, row[0]), h('div', { className: 'mi-group-val' }, row[1]));
        }))),
      h('section', { className: 'mi-section' },
        h('h2', { className: 'mi-section-title' }, 'Dossier'),
        h('div', { className: 'mi-group' }, h('div', { className: 'mi-group-row' }, h(Icon, { name: 'folder', className: 'mi-side-icon' }), h('div', { className: 'mi-group-val mi-mono-inline' }, W.path), h(Button, { size: 'sm', variant: 'quiet', onClick: function () { say('Ouvert dans le Finder.'); } }, 'Afficher'))))) : null;

    /* Linear */
    var linear = h('div', { className: 'mi-page' },
      h('div', { className: 'mi-page-head mi-page-head--row' },
        h('div', null, h('h1', { className: 'mi-page-title' }, 'Linear'), h('span', { className: 'mi-page-sub' }, 'Issues avec le label « claude », tous clients confondus.')),
        h(Segmented, { label: 'Affichage', value: linMode, onChange: setLinMode, options: [{ value: 'board', label: 'Tableau' }, { value: 'list', label: 'Liste' }] })),
      linMode === 'board'
        ? h('div', { className: 'mi-board' }, [['todo', 'À lancer'], ['claude', 'Avec Claude'], ['review', 'En review']].map(function (col) {
          var items = issues.filter(function (x) { return x.state === col[0]; });
          return h('div', { key: col[0], className: 'mi-col' },
            h('div', { className: 'mi-col-head' }, h('span', null, col[1]), h('span', { className: 'mi-page-sub' }, String(items.length))),
            items.map(function (it) { return issueCard(it, false); }));
        }))
        : h('div', { className: 'mi-group' }, issues.map(function (it) { return issueCard(it, true); })));
    function issueCard(it, row) {
      var s = sessions.filter(function (x) { return x.id === 'i' + it.id; })[0];
      var action = it.state === 'todo' ? h(Button, { size: 'sm', variant: 'secondary', onClick: function () { launchIssue(it); } }, 'Lancer avec Claude')
        : it.state === 'review' ? h(StatusBadge, { status: 'done', label: it.pr })
          : h(StatusBadge, { status: s ? s.status : 'running', label: s && s.status === 'waiting' ? 'Attend ta réponse' : 'Claude travaille' });
      if (row) {
        return h('div', { key: it.id, className: 'mi-group-row' },
          h('span', { className: 'mi-mono' }, it.id),
          h('div', { className: 'mi-group-main' }, h('div', { className: 'mi-group-title' }, it.title), h('div', { className: 'mi-group-sub' }, proj(it.ws).name + ' · priorité ' + it.prio.toLowerCase())),
          action);
      }
      return h('div', { key: it.id, className: 'mi-issue' },
        h('span', { className: 'mi-mono' }, it.id + ' · ' + it.prio),
        h('span', { className: 'mi-issue-title' }, it.title),
        h('span', { className: 'mi-page-sub' }, '→ ' + proj(it.ws).name),
        action);
    }

    /* Réglages */
    function setRow(label, sub, control) {
      return h('div', { className: 'mi-group-row', key: label }, h('div', { className: 'mi-group-main' }, h('div', { className: 'mi-group-title' }, label), sub ? h('div', { className: 'mi-group-sub' }, sub) : null), control);
    }
    var settings = h('div', { className: 'mi-page mi-page--narrow' },
      h('div', { className: 'mi-page-head' }, h('h1', { className: 'mi-page-title' }, 'Réglages')),
      h('section', { className: 'mi-section' }, h('h2', { className: 'mi-section-title' }, 'Général'),
        h('div', { className: 'mi-group' },
          setRow('Ouvrir Mirador à la connexion', null, h(Toggle, { label: 'Ouvrir à la connexion', defaultChecked: true })),
          setRow('Raccourci global', 'Ouvre la barre de commande depuis n’importe quelle app.', h('span', { className: 'mi-kbd mi-kbd--lg' }, '⌃⌥ Espace')),
          setRow('Apparence', 'Mirador suit le réglage du Mac.', h(Segmented, { label: 'Apparence', defaultValue: 'system', options: [{ value: 'system', label: 'Auto' }, { value: 'light', label: 'Clair' }, { value: 'dark', label: 'Sombre' }] })),
          setRow('Couleur du signal', 'Ce qui t’attend : pastille, compteur, bouton Autoriser.', h('div', { className: 'mi-swatches', role: 'radiogroup', 'aria-label': 'Couleur du signal' }, SWATCHES.map(function (sw) {
            var on = (accent || null) === sw.hex;
            return h('button', { key: sw.name, type: 'button', role: 'radio', 'aria-checked': on, 'aria-label': sw.name, title: sw.name, className: cx('mi-swatch', on && 'is-on'), style: { background: sw.hex || '#e8772e' }, onClick: function () { setAccent(sw.hex); say('Couleur du signal : ' + sw.name.toLowerCase() + '.'); } });
          }))),
          setRow('Bouton Autoriser', 'En couleur, ou à l’encre pour une app plus sobre.', h(Segmented, { label: 'Bouton Autoriser', value: btnStyle, onChange: setBtnStyle, options: [{ value: 'color', label: 'Couleur' }, { value: 'ink', label: 'Encre' }] })))),
      h('section', { className: 'mi-section' }, h('h2', { className: 'mi-section-title' }, 'Encoche'),
        h('div', { className: 'mi-group' },
          setRow('Ouvrir au survol', 'Après 400 ms sur l’encoche.', h(Toggle, { label: 'Ouvrir au survol', defaultChecked: true })),
          setRow('Son à l’arrivée d’une demande', null, h(Toggle, { label: 'Son', defaultChecked: true })),
          setRow('Demandes affichées', 'Les suivantes restent dans la fenêtre.', h(Segmented, { label: 'Demandes affichées', defaultValue: '3', options: [{ value: '1', label: '1' }, { value: '3', label: '3' }, { value: '5', label: '5' }] })))),
      h('section', { className: 'mi-section' }, h('h2', { className: 'mi-section-title' }, 'Intégrations'),
        h('div', { className: 'mi-group' },
          setRow('Linear', 'Connecté · label « claude »', h(Button, { size: 'sm', variant: 'secondary', onClick: function () { say('Ouverture des réglages Linear.'); } }, 'Configurer')),
          setRow('Cursor', '7 workspaces trouvés dans ~/Code et ~/Clarte', h(Button, { size: 'sm', variant: 'secondary', onClick: function () { say('Recherche de nouveaux workspaces.'); } }, 'Rechercher')))),
      h('section', { className: 'mi-section' }, h('h2', { className: 'mi-section-title' }, 'Toujours autorisé'),
        h('div', { className: 'mi-group' }, rules.map(function (rule) {
          return h('div', { key: rule, className: 'mi-group-row' }, h('div', { className: 'mi-group-val mi-mono-inline' }, rule),
            h(Button, { size: 'sm', variant: 'quiet', ariaLabel: 'Retirer ' + rule, onClick: function () { setRules(rules.filter(function (x) { return x !== rule; })); say('Règle retirée · ' + rule); } }, h(Icon, { name: 'trash', size: 13 })));
        })),
        h('span', { className: 'mi-help' }, 'Ces règles sont écrites dans ~/.claude/settings.json et valent pour tous tes projets.')));

    var content = view === 'linear' ? linear : view === 'settings' ? settings : view === 'workspace' ? workspace : overview;

    var acc = accent;
    var accStyle = acc ? { '--signal': acc, '--signal-text': acc, '--notch-signal': acc, '--signal-soft': 'color-mix(in srgb, ' + acc + ' 18%, transparent)', '--on-signal': onColor(acc), '--on-notch-signal': onColor(acc) } : undefined;
    return h('div', { className: cx('mi-root', 'mi-screen', btnStyle === 'ink' && 'is-ink-buttons'), 'data-theme': scheme, style: accStyle },
      h('div', { className: 'mi-menubar' },
        h('span', { className: 'mi-menubar-items' }, h('b', null, 'Mirador'), h('span', null, 'Fichier'), h('span', null, 'Présentation'), h('span', null, 'Fenêtre')),
        h('div', { className: 'mi-menubar-notch' }, h(Notch, { theme: p.notchTheme, style: accStyle, requests: notchReqs, running: count(sessions, 'running'), defaultOpen: p.initialNotchOpen, onAction: onAction, onOpenApp: function () { setAppOpen(true); } })),
        h('span', { className: 'mi-menubar-items' },
          h('button', { type: 'button', className: 'mi-menubar-btn', onClick: function () { setAppOpen(!appOpen); } }, appOpen ? 'Fermer la fenêtre' : 'Ouvrir Mirador'),
          h('span', null, 'mar. 1 déc. 12:04'))),
      appOpen ? h('div', { className: 'mi-window' },
        h('div', { className: cx('mi-shell', !sideOpen && 'is-collapsed') },
          sideOpen ? h('div', { className: 'mi-side-panel' },
            h('div', { className: 'mi-side-chrome' },
              h('span', { className: 'mi-lights', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')),
              h('button', { type: 'button', className: 'mi-tool-btn', 'aria-label': 'Masquer la barre latérale', onClick: function () { setSideOpen(false); } }, h(Icon, { name: 'sidebar' }))),
            side) : null,
          h('div', { className: 'mi-content' },
            h('div', { className: 'mi-toolbar' },
              sideOpen ? null : h('span', { className: 'mi-row mi-row--tight' }, h('span', { className: 'mi-lights', 'aria-hidden': 'true' }, h('i'), h('i'), h('i')),
                h('button', { type: 'button', className: 'mi-tool-btn', 'aria-label': 'Afficher la barre latérale', onClick: function () { setSideOpen(true); } }, h(Icon, { name: 'sidebar' }))),
              h('div', { className: 'mi-toolbar-title' }, h(Mark, { size: 20, label: 'Mirador', tone: 'mono' }), h('span', null, titles[view])),
              h(CommandBar, { projects: PROJECTS, onLaunch: launchText }),
              h('div', { className: 'mi-tool-group' },
                h(StatusBadge, { status: 'waiting', count: pending.length || null, label: pending.length ? null : '0 à toi' }),
                h(StatusBadge, { status: 'running', count: count(sessions, 'running') }),
                h(StatusBadge, { status: 'done', count: count(sessions, 'done') }))),
            h('main', { className: 'mi-main' }, content)))) : h('div', { className: 'mi-closed' },
              h(Mark, { size: 56, tone: 'mono' }),
              h('div', { className: 'mi-closed-title' }, 'Mirador veille depuis l’encoche'),
              h('div', { className: 'mi-page-sub' }, 'Clique sur l’encoche, en haut, pour répondre sans rouvrir la fenêtre.')),
      h(Toast, { message: toast }));
  }

  window.Mirador = {
    Mark: Mark, Button: Button, StatusBadge: StatusBadge, Toggle: Toggle, Segmented: Segmented, RequestCard: RequestCard, WorkspaceCard: WorkspaceCard,
    CommandBar: CommandBar, Notch: Notch, Toast: Toast, MiradorApp: MiradorApp,
    data: { projects: PROJECTS, sessions: SESSIONS, issues: ISSUES }
  };
})();
