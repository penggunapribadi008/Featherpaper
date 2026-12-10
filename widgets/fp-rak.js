/* Logika bersama widget Rak: rak.html (Rak penuh) dan rak-mini.html (Rak ringkas: tile persegi kecil, klik untuk membuka).
   Mode dibaca dari <body data-mode="full|mini">. Tiap salinan widget (?inst=2, 3, ...) punya folder dan pengaturan sendiri. */
(function () {
  "use strict";
  var MODE = document.body.getAttribute("data-mode") === "mini" ? "mini" : "full";
  var INST = fp.inst || "";
  var DATA = (MODE === "mini" ? "RakMini" : "Rak") + (INST ? "-" + INST : "");     // folder di Dokumen\Featherpaper
  var LS = (MODE === "full" && !INST) ? "featherpaper.rak.v1" : "featherpaper.rak." + MODE + (INST ? "." + INST : "") + ".v1";
  var DEFAULT_LABEL = (MODE === "mini" ? "Rak mini" : "Rak") + (INST ? " " + INST : "");

  var ICON_BASE = { s: 38, m: 46, l: 58 };
  var TILES = { s: 72, m: 88, l: 112 };                          // tile Rak mini selalu persegi (1:1)
  var WINS = { s: [340, 380], m: [420, 460], l: [540, 540], w: [700, 420] };
  var TYPES = {
    image: ["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "svg"],
    video: ["mp4", "mkv", "avi", "mov", "webm", "wmv"],
    audio: ["mp3", "wav", "flac", "ogg", "m4a", "aac"],
    archive: ["zip", "rar", "7z", "tar", "gz"],
    doc: ["pdf", "doc", "docx", "txt", "md", "rtf", "odt", "xls", "xlsx", "csv", "ppt", "pptx"],
    app: ["exe", "lnk", "url", "bat", "cmd", "msi", "appref-ms"],
    code: ["js", "ts", "py", "rs", "json", "html", "css", "cpp", "c", "cs", "java", "lua"]
  };
  var COLORS = { folder: "#f5c26b", image: "#7fd1ff", video: "#ff8aa0", audio: "#b69cff", archive: "#ffb870", doc: "#8fe0b0", app: "#c9d3ff", code: "#9fb4ff", other: "#cfd6ea" };
  var GLYPH = {
    folder: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
    image: '<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="1.5"/><path d="M21 16l-5-5-8 8"/>',
    video: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="M10 9l5 3-5 3z"/>',
    audio: '<path d="M9 18V6l10-2v12"/><circle cx="6" cy="18" r="3"/><circle cx="16" cy="16" r="3"/>',
    archive: '<rect x="4" y="3" width="16" height="18" rx="2"/><path d="M12 3v10M10 7h4M10 11h4"/>',
    doc: '<path d="M6 3h8l5 5v13H6z"/><path d="M14 3v5h5M9 13h6M9 17h6"/>',
    app: '<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M3 9h18"/><circle cx="6.5" cy="6.5" r=".6"/><circle cx="9.5" cy="6.5" r=".6"/>',
    code: '<path d="M9 8l-4 4 4 4M15 8l4 4-4 4"/>',
    other: '<path d="M6 3h8l5 5v13H6z"/><path d="M14 3v5h5"/>'
  };
  // Gambar bawaan untuk tile Rak mini (pengguna juga bisa mengunggah gambar sendiri).
  var MGLYPH = {
    shelf: '<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 12h18M7.5 7v2.5M12 7v2.5M16.5 7v2.5M7.5 15.5V18M14 15.5V18"/>',
    box: '<path d="M3 8l9-5 9 5v8l-9 5-9-5z"/><path d="M3 8l9 5 9-5M12 13v8"/>',
    game: '<rect x="2" y="7" width="20" height="11" rx="5"/><path d="M7 10v5M4.5 12.5h5"/><circle cx="16" cy="11" r="1"/><circle cx="18.5" cy="14" r="1"/>',
    folder: GLYPH.folder,
    star: '<path d="M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z"/>',
    heart: '<path d="M12 20s-8-5-8-11a4.5 4.5 0 0 1 8-2.5A4.5 4.5 0 0 1 20 9c0 6-8 11-8 11z"/>',
    bag: '<rect x="3" y="7" width="18" height="13" rx="2"/><path d="M9 7V5a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2M3 13h18"/>',
    music: GLYPH.audio
  };

  var cfg = {
    board: "", size: "m", cols: 4, names: true, view: "grid", sort: "manual", dirsFirst: true,
    win: MODE === "mini" ? "s" : "m", tint: null, noticed: false, label: "", locked: false,
    autoClose: true, closeAfterOpen: true, tile: "m", tileNames: true,
    mini: { kind: "builtin", glyph: "shelf", file: "", v: 0 }
  };
  var boards = [], items = [], order = [], busy = false, collapsed = MODE === "mini", draft = null, rootAbs = "", drag = null;

  function $(id) { return document.getElementById(id); }
  function el(t, c, h) { var e = document.createElement(t); if (c) e.className = c; if (h != null) e.innerHTML = h; return e; }
  function esc(s) { return String(s).replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]; }); }
  function clone(o) { return JSON.parse(JSON.stringify(o)); }
  function loadCfg() {
    try { var t = JSON.parse(localStorage.getItem(LS)); if (t) { var m = Object.assign({}, cfg.mini, t.mini || {}); cfg = Object.assign(cfg, t); cfg.mini = m; } } catch (e) {}
  }
  var lastLabel;
  // Nama rak juga ditulis ke berkas kecil di folder datanya, supaya daftar widget di aplikasi Featherpaper memakai nama yang sama.
  function syncLabel() { fp.call("write", { path: DATA + "/.label.txt", text: cfg.label || "" }).catch(function () {}); }
  function saveCfg() {
    try { localStorage.setItem(LS, JSON.stringify(cfg)); } catch (e) {}
    if (cfg.label !== lastLabel) { lastLabel = cfg.label; syncLabel(); }
  }
  function label() { return cfg.label || DEFAULT_LABEL; }
  function boardPath(name) { return DATA + "/" + (name || cfg.board); }
  function tileSize() { return TILES[cfg.tile] || TILES.m; }

  var toastTimer = null;
  // Saat Rak mini kecil tidak ada teks pemberitahuan sama sekali; gantinya animasi halus pada gambar tile.
  function pulse(ok) {
    var t = $("timg");
    if (!t) return;
    t.classList.remove("pulse", "shake"); void t.offsetWidth; t.classList.add(ok === false ? "shake" : "pulse");
  }
  function toast(msg, ms) {
    if (MODE === "mini" && collapsed) return;
    var t = $("toast"); t.textContent = msg; t.hidden = false;
    clearTimeout(toastTimer); toastTimer = setTimeout(function () { t.hidden = true; }, ms || 3200);
  }

  /* ---- dialog teks kecil ---- */
  function ask(title, value, okLabel) {
    busy = true;
    return new Promise(function (res) {
      var m = $("modal"), inp = $("mInput");
      $("mTitle").textContent = title; inp.value = value || ""; $("mOk").textContent = okLabel || "OK";
      m.classList.add("show"); setTimeout(function () { inp.focus(); inp.select(); }, 30);
      function done(v) { busy = false; m.classList.remove("show"); $("mOk").onclick = $("mCancel").onclick = null; inp.onkeydown = null; res(v); }
      $("mOk").onclick = function () { done(inp.value.trim() || null); };
      $("mCancel").onclick = function () { done(null); };
      inp.onkeydown = function (e) { if (e.key === "Enter") done(inp.value.trim() || null); else if (e.key === "Escape") done(null); };
    });
  }
  function nativeMenu(list) {
    busy = true;
    return fp.call("menu", { items: list }, null, 600000).then(function (r) { busy = false; return r.id || 0; }).catch(function () { busy = false; return 0; });
  }

  /* ---- jenis berkas dan ikon ---- */
  function extOf(name) { var i = name.lastIndexOf("."); return i > 0 ? name.slice(i + 1).toLowerCase() : ""; }
  function typeOf(it) {
    if (it.dir) return "folder";
    var e = extOf(it.name);
    for (var k in TYPES) { if (TYPES[k].indexOf(e) >= 0) return k; }
    return "other";
  }
  function displayName(it) {
    var e = extOf(it.name);
    return (!it.dir && (e === "lnk" || e === "url")) ? it.name.slice(0, -(e.length + 1)) : it.name;
  }
  function fileUrl(abs) {
    var parts = abs.replace(/\\/g, "/").split("/");
    var drive = parts.shift();
    return "file:///" + drive + "/" + parts.map(encodeURIComponent).join("/");
  }
  function sizeText(n) { if (n < 1024) return n + " B"; if (n < 1048576) return Math.round(n / 1024) + " KB"; if (n < 1073741824) return (n / 1048576).toFixed(1) + " MB"; return (n / 1073741824).toFixed(1) + " GB"; }

  // Ikon asli Windows lewat jembatan (op "icon"), dimuat bergiliran. Cadangan: ikon per jenis.
  var iconUrl = {}, iconFail = {}, queue = [], active = 0;
  function glyphSvg(t) { return '<svg viewBox="0 0 24 24">' + GLYPH[t] + "</svg>"; }
  function pumpIcons() {
    while (active < 4 && queue.length) {
      (function (job) {
        active++;
        fp.call("icon", { target: job.abs, size: 256 }).then(function (r) {
          if (r && r.abs) { iconUrl[job.abs] = fileUrl(r.abs); job.apply(iconUrl[job.abs]); } else iconFail[job.abs] = 1;
        }).catch(function () { iconFail[job.abs] = 1; }).then(function () { active--; pumpIcons(); });
      })(queue.shift());
    }
  }
  function applyIcon(box, url) {
    var img = new Image(); img.draggable = false;
    img.onload = function () { box.style.background = "none"; box.style.color = ""; box.innerHTML = ""; box.appendChild(img); };
    img.src = url;
  }
  function fillIcon(box, it) {
    var t = typeOf(it);
    box.style.color = COLORS[t]; box.innerHTML = glyphSvg(t);
    if (t === "image" && extOf(it.name) !== "ico") {            // gambar: thumbnail langsung dari berkas
      var im = new Image(); im.draggable = false;
      im.onload = function () { box.style.color = ""; box.innerHTML = ""; box.appendChild(im); };
      im.src = fileUrl(it.abs);
      return;
    }
    if (iconUrl[it.abs]) { applyIcon(box, iconUrl[it.abs]); return; }
    if (iconFail[it.abs]) return;
    queue.push({ abs: it.abs, apply: function (url) { applyIcon(box, url); } });
    pumpIcons();
  }

  /* ---- urutan item: manual (bisa digeser) atau otomatis ---- */
  function sortItems() {
    var by = cfg.sort;
    if (by === "manual") {
      var pos = {}; order.forEach(function (n, i) { pos[n] = i; });
      items.sort(function (a, b) {
        var pa = pos[a.name] == null ? 1e9 : pos[a.name], pb = pos[b.name] == null ? 1e9 : pos[b.name];
        if (pa !== pb) return pa - pb;
        return a.name.localeCompare(b.name, "id", { numeric: true, sensitivity: "base" });
      });
      return;
    }
    items.sort(function (a, b) {
      if (cfg.dirsFirst && a.dir !== b.dir) return a.dir ? -1 : 1;
      if (by === "new") return b.mtime - a.mtime;
      if (by === "type") { var ta = typeOf(a), tb = typeOf(b); if (ta !== tb) return ta < tb ? -1 : 1; }
      return a.name.localeCompare(b.name, "id", { numeric: true, sensitivity: "base" });
    });
  }
  function saveOrder() {
    order = items.map(function (x) { return x.name; });
    fp.call("write", { path: boardPath() + "/.order.json", text: JSON.stringify(order) }).catch(function () {});
  }

  /* ---- gambar tile Rak mini ---- */
  function tileImageHtml(m) {
    if (m.kind === "custom" && m.file && rootAbs) {
      return '<img src="' + esc(fileUrl(rootAbs + "\\" + DATA + "\\" + m.file) + "?v=" + (m.v || 0)) + '" alt="" draggable="false">';
    }
    return '<div class="gl"><svg viewBox="0 0 24 24">' + (MGLYPH[m.glyph] || MGLYPH.shelf) + "</svg></div>";
  }
  // Pasang gambar tile; kalau gambar unggahan gagal dimuat, kembali ke gambar bawaan.
  function mountTileImage(box, m) {
    box.innerHTML = tileImageHtml(m);
    var im = box.querySelector("img");
    if (im) im.onerror = function () { box.innerHTML = tileImageHtml(Object.assign({},m,{kind:"builtin"})); };
  }
  function renderTile() {
    if (MODE !== "mini") return;
    var s = tileSize();
    var img = cfg.tileNames ? Math.round(s * 0.6) : Math.round(s * 0.74);
    $("tile").style.setProperty("--timg", img + "px");
    $("wrap").classList.toggle("mini-glass",cfg.mini.kind !== "custom");
    if (fp.blurOn && collapsed && !changingSize && fp.hasHost && !fp.preview) fp.call("blur",{on:cfg.mini.kind !== "custom"}).catch(function(){});
    mountTileImage($("timg"), cfg.mini);
    $("tname").style.display = cfg.tileNames ? "" : "none";
    $("tname").textContent = label();
  }

  /* ---- gambar ---- */
  function renderBoards() {
    var box = $("boards"); box.innerHTML = "";
    box.style.display = boards.length > 1 ? "" : "none";        // satu papan saja: tab disembunyikan
    boards.forEach(function (b) {
      var btn = el("button", b === cfg.board ? "on" : "", esc(b));
      btn.onclick = function () {
        if(cfg.board === b) return;
        cfg.board = b; saveCfg(); renderBoards();
        loadItems().then(function(){if(cfg.board === b)animate($("body"),true,180);});
      };
      box.appendChild(btn);
    });
  }
  function render() {
    var body = $("body"), wrap = $("wrap");
    document.body.classList.toggle("locked", !!cfg.locked);
    [$("lock"), $("lockc")].filter(Boolean).forEach(function(button) {
      button.title = cfg.locked ? "Buka kunci posisi" : "Kunci posisi";
      button.setAttribute("aria-label", button.title);
      button.setAttribute("aria-pressed", String(!!cfg.locked));
    });
    wrap.classList.toggle("nonames", !cfg.names);
    var win = WINS[cfg.win] || WINS.m, cols = cfg.cols || 4, cell = (win[0] - 36 - 4 * (cols - 1)) / cols;
    body.style.setProperty("--cols", String(cols));
    body.style.setProperty("--icon", Math.min(ICON_BASE[cfg.size] || 46, Math.floor(cell * 0.72)) + "px");
    body.className = "body" + (cfg.view === "list" ? " list" : "") + (cfg.names ? "" : " nonames");
    $("title").textContent = $("panel").classList.contains("show") ? "Pengaturan" : label();
    renderTile();
    if (!items.length) {
      body.innerHTML = '<div class="empty"><b>' + esc(label()) + ' masih kosong</b>Seret file, pintasan, atau folder dari desktop ke sini. Filenya dipindahkan ke folder rak, jadi desktopmu jadi bersih.</div>';
      return;
    }
    var grid = el("div", "grid");
    items.forEach(function (it, i) {
      var tile = el("div", "tile", '<div class="ic"></div><div class="nm">' + esc(displayName(it)) + '</div><div class="meta">' + (it.dir ? "Folder" : sizeText(it.size)) + "</div>");
      fillIcon(tile.querySelector(".ic"), it);
      tile.title = displayName(it);
      tile.addEventListener("pointerdown", function (e) {
        if (e.button !== 0) return;
        hideCtx(); drag = { it: it, tile: tile, i: i, x: e.clientX, y: e.clientY, moved: false, out: false };
        try { tile.setPointerCapture(e.pointerId); } catch (_) {}
      });
      tile.addEventListener("pointermove", function (e) { dragMove(e, tile); });
      tile.addEventListener("pointerup", function (e) { dragEnd(e, tile); });
      tile.addEventListener("pointercancel", function () { if (drag && drag.tile === tile) { drag = null; render(); } });
      tile.oncontextmenu = function (e) { e.preventDefault(); showCtx(e, it); };
      grid.appendChild(tile);
    });
    body.innerHTML = ""; body.appendChild(grid);
  }

  /* ---- seret item: geser = ubah urutan, seret ke luar jendela = keluarkan dari rak ---- */
  function tilesOf() { return Array.prototype.slice.call($("body").querySelectorAll(".tile")); }
  function dragMove(e, tile) {
    if (!drag || drag.tile !== tile) return;
    var dx = e.clientX - drag.x, dy = e.clientY - drag.y;
    if (!drag.moved && Math.abs(dx) + Math.abs(dy) > 8) { drag.moved = true; tile.classList.add("dragging"); }
    if (!drag.moved) return;
    tile.style.transform = "translate(" + dx + "px," + dy + "px)";
    drag.out = e.clientX < 0 || e.clientY < 0 || e.clientX > window.innerWidth || e.clientY > window.innerHeight;
    tile.classList.toggle("out", drag.out);
    tilesOf().forEach(function (t) {
      if (t === tile) return;
      var r = t.getBoundingClientRect();
      t.classList.toggle("target", !drag.out && e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom);
    });
  }
  function dragEnd(e, tile) {
    if (!drag || drag.tile !== tile) return;
    var d = drag; drag = null;
    tile.classList.remove("dragging", "out"); tile.style.transform = "";
    tilesOf().forEach(function (t) { t.classList.remove("target"); });
    if (!d.moved) { openItem(d.it); return; }
    if (d.out) { eject(d.it); return; }
    var tiles = tilesOf(), idx = -1;
    tiles.forEach(function (t, j) {
      if (t === d.tile) return;
      var r = t.getBoundingClientRect();
      if (e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom) idx = j;
    });
    if (idx < 0) {
      var last = tiles[tiles.length - 1].getBoundingClientRect();
      if (e.clientY > last.bottom) idx = tiles.length - 1; else { render(); return; }
    }
    if (idx === d.i) { render(); return; }
    var m = items.splice(d.i, 1)[0]; items.splice(idx, 0, m);
    cfg.sort = "manual"; saveCfg(); saveOrder(); render();
  }

  function loadItems() {
    if (!cfg.board) return Promise.resolve();
    var board = cfg.board;
    return Promise.all([
      fp.call("list", { path: boardPath() }),
      fp.call("read", { path: boardPath() + "/.order.json" }).catch(function () { return { text: null }; })
    ]).then(function (r) {
      if (board !== cfg.board) return;
      items = r[0].entries || [];
      try { order = JSON.parse(r[1].text || "[]"); } catch (e) { order = []; }
      sortItems(); render();
    }).catch(function (e) { toast("Gagal membaca rak: " + e.message); });
  }
  function refreshBoardList() {
    return fp.call("list", { path: DATA }).then(function (r) {
      boards = (r.entries || []).filter(function (e) { return e.dir; }).map(function (e) { return e.name; })
        .sort(function (a, b) { return a.localeCompare(b, "id", { numeric: true, sensitivity: "base" }); });
      if (!boards.length) return fp.call("mkdir", { path: DATA + "/Utama" }).then(function () { boards = ["Utama"]; });
    });
  }
  function loadBoards() {
    return refreshBoardList().then(function () {
      if (boards.indexOf(cfg.board) < 0) cfg.board = boards[0];
      saveCfg(); renderBoards(); return loadItems();
    });
  }

  /* ---- mode ringkas: tile persegi, klik untuk membuka ---- */
  function resizeTile() { var s = tileSize(); return fp.call("resize", { w: s, h: s, place: "collapse" }); }
  var motionCfg = {}, changingSize = false, miniInit = Promise.resolve();
  function readMotion() {
    return fp.call("read", {path:"Dock/dock.json"}).then(function(result) {
      motionCfg = JSON.parse(result.text || "{}").cfg || {};
      document.documentElement.dataset.motion = fpMotion.enabled(motionCfg) ? "on" : "off";
    }).catch(function(){});
  }
  function animate(element, entering, normal) {
    var duration = fpMotion.scaled(motionCfg, normal);
    if (!duration || !element.animate) return Promise.resolve();
    var visible = {opacity:1, transform:"none"};
    var hidden = {opacity:0, transform:"translateY(12px) scale(.96)"};
    return element.animate(entering?[hidden,visible]:[visible,hidden],
      {duration:duration, easing:"cubic-bezier(.42,0,.58,1)"}).finished.catch(function(){});
  }
  var miniAnchor = {x:0,y:0};
  // Animate on the compositor instead of re-rasterizing an animated clip-path.
  // Native size changes once per operation, and content is refreshed after motion.
  function miniTransform(w,h,x,y,tw,th) {
    w = Math.max(1,w); h = Math.max(1,h);
    x = Math.max(0,Math.min(w-tw,x)); y = Math.max(0,Math.min(h-th,y));
    return "translate3d("+x+"px,"+y+"px,0) scale("+Math.min(1,tw/w)+","+Math.min(1,th/h)+")";
  }
  function switchMini(open) {
    if (MODE !== "mini" || changingSize || collapsed === !open) return;
    var wrap = $("wrap"), size = WINS[cfg.win] || WINS.s, anim = null, committed = false;
    changingSize = true;
    var duration = fpMotion.scaled(motionCfg, open ? 280 : 210);
    var tw = tileSize(), th = tw;
    var full = "translate3d(0,0,0) scale(1,1)";
    if (fp.setFrostTransition) fp.setFrostTransition(true);
    function morph(from,to) {
      if (!duration || !wrap.animate) return Promise.resolve();
      anim = wrap.animate([{transform:from},{transform:to}], {duration:duration, easing:"cubic-bezier(.22,.72,.25,1)",fill:"both"});
      return anim.finished.catch(function(){});
    }
    return miniInit.catch(function(){}).then(function() {
      wrap.classList.add("fp-mini-morph");
      if (open) {
        var old = wrap.getBoundingClientRect();
        tw = old.width || tw; th = old.height || th;
        wrap.style.setProperty("--fp-old-w",tw+"px"); wrap.style.setProperty("--fp-old-h",th+"px");
        wrap.classList.add("fp-mini-opening");
      } else {
        var small = miniTransform(wrap.clientWidth,wrap.clientHeight,miniAnchor.x,miniAnchor.y,tw,th);
        return morph(full,small);
      }
    }).then(function() {
      return open ? fp.call("resize", {w:size[0],h:size[1],place:"expand"}) : resizeTile();
    }).then(function(result) {
      collapsed = !open; committed = true;
      hideCtx();
      if (!open) { draft = null; $("panel").classList.remove("show"); }
      wrap.classList.remove("swap","fp-mini-opening");
      wrap.classList.toggle("collapsed", collapsed);
      $("tile").removeAttribute("title");
      if (anim) { anim.cancel(); anim = null; }
      if (open) {
        miniAnchor = {x:Number(result && result.oldOffsetX)||0,y:Number(result && result.oldOffsetY)||0};
        var small = miniTransform(size[0],size[1],miniAnchor.x,miniAnchor.y,tw,th);
        // Items are already loaded while collapsed. Avoid rebuilding icons during motion.
        return morph(small,full);
      } else renderTile();
    }).catch(function(e) {
      console.error("Rak mini resize:", e);
      if (collapsed) { $("tile").title = "Gagal membuka rak: " + e.message; pulse(false); }
      else toast("Gagal mengubah ukuran rak: " + e.message);
    }).finally(function() {
      if (anim) anim.cancel();
      wrap.classList.remove("fp-mini-opening","fp-mini-morph");
      changingSize = false;
      if (fp.setFrostTransition) fp.setFrostTransition(false);
      if (committed && open) { renderBoards(); loadItems(); }
      if (committed && fp.blurOn) fp.call("blur", {on:open || cfg.mini.kind !== "custom"}).catch(function(){});
    });
  }
  function expand() { switchMini(true); }
  function collapse() { switchMini(false); }
  if (MODE === "mini") {
    $("wrap").classList.add("collapsed");
    var down = null;
    $("tile").addEventListener("mousedown", function (e) { if (e.button === 0 && !e.target.closest("#lockc")) down = { x: e.clientX, y: e.clientY, moved: false }; });
    document.addEventListener("mousemove", function (e) {
      if (!down || down.moved || !collapsed) return;
      if (Math.abs(e.clientX - down.x) + Math.abs(e.clientY - down.y) > 6) { down.moved = true; if (!cfg.locked) fp.post("drag"); }   // geser tile (kecuali terkunci)
    });
    document.addEventListener("mouseup", function () { var d = down; down = null; if (d && !d.moved && collapsed) expand(); });
    $("collapse").onclick = collapse;
    // Close only on an actual outside mouse press from the native host.
    // Losing WebView focus during resize/composition must never close the rack.
    document.addEventListener("keydown", function (e) { if (e.key === "Escape" && !busy && !$("modal").classList.contains("show")) collapse(); });
    $("tile").addEventListener("contextmenu", function (e) {
      e.preventDefault();
      nativeMenu([{ id: 1, label: "Ganti nama..." }, { id: 2, label: "Ganti gambar..." }, { id: 3, label: "Pakai gambar bawaan" }, { sep: true }, { id: 4, label: cfg.locked ? "Buka kunci posisi" : "Kunci posisi" }]).then(function (id) {
        if (id === 1) { expand(); setTimeout(renameRak, 250); }
        else if (id === 2) uploadTileImage(function (file) { cfg.mini = Object.assign({}, cfg.mini, { kind: "custom", file: file, v: Date.now() }); saveCfg(); renderTile(); });
        else if (id === 3) { cfg.mini.kind = "builtin"; saveCfg(); renderTile(); }
        else if (id === 4) toggleLock();
      });
    });
  }

  /* ---- kunci posisi ---- */
  function toggleLock() {
    cfg.locked = !cfg.locked; if (draft) draft.locked = cfg.locked; saveCfg();
    document.body.classList.toggle("locked", cfg.locked);
    fp.post(cfg.locked ? "lock|1" : "lock|0");
    render();
  }
  $("lock").onclick = toggleLock;
  if (MODE === "mini") $("lockc").onclick = function (e) { e.stopPropagation(); toggleLock(); };
  $("drag").addEventListener("contextmenu", function (e) {
    e.preventDefault();
    nativeMenu([{ id: 1, label: "Ganti nama rak..." }, { id: 2, label: cfg.locked ? "Buka kunci posisi" : "Kunci posisi" }]).then(function (id) {
      if (id === 1) renameRak(); else if (id === 2) toggleLock();
    });
  });

  /* ---- aksi ---- */
  function openItem(it) {
    fp.call("open", { path: boardPath() + "/" + it.name }).catch(function (e) { toast("Gagal membuka: " + e.message); });
    if (MODE === "mini" && cfg.closeAfterOpen) collapse();
  }
  function eject(it) {
    fp.call("eject", { path: boardPath() + "/" + it.name }).then(function (r) { toast("Dikeluarkan dari rak ke Desktop: " + r.name); return loadItems(); })
      .catch(function (e) { toast("Gagal: " + e.message); render(); });
  }
  function renameItem(it) {
    var ext = extOf(it.name), keepExt = !it.dir && (ext === "lnk" || ext === "url");
    ask("Ganti nama", displayName(it), "Simpan").then(function (name) {
      if (!name) return;
      // Pintasan: nama dibuat tanpa ekstensi dan ekstensi aslinya selalu ditambahkan lagi (tanpa ini berkas jadi rusak/kosong).
      if (keepExt) name = name.replace(/\.(lnk|url)$/i, "").trim() + "." + ext;
      if (!name || name === it.name || name === "." + ext) return;
      return fp.call("rename", { path: boardPath() + "/" + it.name, name: name }).then(loadItems);
    }).catch(function (e) { toast("Gagal: " + e.message); });
  }
  function renameRak() {
    ask("Nama rak ini", label(), "Simpan").then(function (name) {
      if (!name) return;
      cfg.label = name; saveCfg(); if (draft) draft.label = name; render(); if (draft) buildPanel();
    });
  }
  function uploadTileImage(then) {
    busy = true;
    fp.call("pick", { filter: "image", single: true }, null, 600000).then(function (r) {
      busy = false;
      if (!r.paths || !r.paths.length) return;
      var src = r.paths[0], ext = (src.split(".").pop() || "png").toLowerCase().replace(/[^a-z0-9]/g, "") || "png";
      var file = "_icon." + ext;
      return fp.call("copy", { src: src, path: DATA + "/" + file }).then(function () { then(file); });
    }).catch(function (e) { busy = false; toast("Gagal: " + e.message); });
  }

  /* ---- operasi papan (dari Pengaturan; langsung berlaku) ---- */
  function newBoard() {
    ask("Nama papan baru", "", "Buat").then(function (name) {
      if (!name) return;
      if (/[\\\/:*?"<>|]/.test(name)) { toast('Nama tidak boleh memuat \\ / : * ? " < > |'); return; }
      return fp.call("mkdir", { path: boardPath(name) }).then(refreshBoardList).then(function () { draft.board = name; renderBoards(); buildPanel(); });
    }).catch(function (e) { toast(e.message); });
  }
  function renameBoard() {
    var old = draft.board;
    ask("Ganti nama papan", old, "Simpan").then(function (name) {
      if (!name || name === old) return;
      return fp.call("rename", { path: boardPath(old), name: name }).then(function (r) {
        draft.board = r.name; if (cfg.board === old) { cfg.board = r.name; saveCfg(); }
        return refreshBoardList().then(function () { renderBoards(); buildPanel(); return loadItems(); });
      });
    }).catch(function (e) { toast("Gagal: " + e.message); });
  }
  function deleteBoard() {
    if (boards.length <= 1) { toast("Harus ada minimal satu papan."); return; }
    var old = draft.board;
    fp.call("rmdir", { path: boardPath(old) }).then(refreshBoardList).then(function () {
      draft.board = boards[0]; if (cfg.board === old) { cfg.board = boards[0]; saveCfg(); loadItems(); }
      renderBoards(); buildPanel();
    }).catch(function () { toast("Papan masih ada isinya. Keluarkan file-nya dulu."); });
  }

  function showCtx(e, it) {
    var c = $("ctx"); c.innerHTML = "";
    [["Buka", function () { openItem(it); }], ["Tampilkan di Explorer", function () { fp.call("reveal", { path: boardPath() + "/" + it.name }); }],
     ["Ganti nama", function () { renameItem(it); }], ["Keluarkan ke Desktop", function () { eject(it); }]].forEach(function (a) {
      var b = el("button", null, a[0]); b.onclick = function () { hideCtx(); a[1](); }; c.appendChild(b);
    });
    c.classList.add("show");
    var w = $("wrap").getBoundingClientRect();
    c.style.left = Math.max(6, Math.min(e.clientX, w.width - c.offsetWidth - 6)) + "px";
    c.style.top = Math.max(6, Math.min(e.clientY, w.height - c.offsetHeight - 6)) + "px";
  }
  function hideCtx() { $("ctx").classList.remove("show"); }
  document.addEventListener("click", function (e) { if (!e.target.closest("#ctx")) hideCtx(); });
  document.addEventListener("keydown", function (e) { if (e.key === "Escape") hideCtx(); });

  /* ---- impor: seret berkas dari luar ke rak ---- */
  function report(r) {
    var n = (r.moved || []).length, f = (r.failed || []).length;
    if (MODE === "mini" && collapsed) { pulse(n > 0 && f === 0); return; }   // tanpa teks; pesan perkenalan menunggu sampai rak dibuka
    if (!n && !f) { toast("Tidak ada berkas yang bisa dimasukkan."); return; }
    var msg = n + " item dimasukkan ke " + cfg.board + (f ? ", " + f + " gagal" : "") + ".";
    if (!cfg.noticed) { msg += " Aplikasi (.exe) menjadi pintasan, file aslinya tidak dipindahkan. File lain dipindahkan ke rak; seret ke luar rak untuk mengeluarkannya lagi."; cfg.noticed = true; saveCfg(); toast(msg, 7000); }
    else toast(msg);
  }
  function runImport(fn) {
    toast("Memasukkan...", 60000);
    fn().then(function (r) { report(r); return loadItems(); }).catch(function (e) { if (MODE === "mini" && collapsed) pulse(false); else toast("Gagal: " + e.message); });
  }
  var depth = 0, wrap = $("wrap");
  wrap.addEventListener("dragenter", function (e) { e.preventDefault(); depth++; wrap.classList.add("drag"); });
  wrap.addEventListener("dragover", function (e) { e.preventDefault(); });
  wrap.addEventListener("dragleave", function () { depth = Math.max(0, depth - 1); if (!depth) wrap.classList.remove("drag"); });
  wrap.addEventListener("drop", function (e) {
    e.preventDefault(); depth = 0; wrap.classList.remove("drag");
    var files = e.dataTransfer && e.dataTransfer.files;
    if (!files || !files.length) return;
    runImport(function () { return fp.call("drop", { path: boardPath() }, files, 600000); });
  });
  // Cegah gambar ikon di dalam rak ikut terseret keluar sebagai berkas gambar.
  wrap.addEventListener("dragstart", function (e) { e.preventDefault(); });

  /* ---- pengaturan: dikerjakan di salinan (draft), baru berlaku saat "Terapkan" ---- */
  function row(lab, hint, ctrl, col) {
    var r = el("div", "row" + (col ? " col" : "")), l = el("div", "l", lab);
    if (hint) l.appendChild(el("span", "hint", hint));
    r.appendChild(l); if (ctrl) r.appendChild(ctrl); return r;
  }
  function seg(opts, get, set) {
    var w = el("div", "seg");
    opts.forEach(function (o) {
      var b = el("button", get() === o[1] ? "on" : "", o[0]);
      b.onclick = function () { set(o[1]); Array.prototype.forEach.call(w.children, function (x) { x.classList.remove("on"); }); b.classList.add("on"); };
      w.appendChild(b);
    });
    return w;
  }
  function toggle(get, set) {
    var s = el("div", "sw" + (get() ? " on" : ""));
    s.onclick = function () { var v = !get(); set(v); s.classList.toggle("on", v); };
    return s;
  }
  function pbtn(lab, fn, warn) { var b = el("button", "pbtn" + (warn ? " warn" : ""), lab); b.onclick = function () { fn(b); }; return b; }
  function applyWin() {
    if (MODE === "mini" && collapsed) return;
    var w = WINS[cfg.win] || WINS.m; fp.call("resize", { w: w[0], h: w[1] }).catch(function () {});
  }
  function buildPanel() {
    if (!draft) return;
    var b = $("pbody"); b.innerHTML = "";
    var nameIn = el("input", "field"); nameIn.value = draft.label || ""; nameIn.placeholder = DEFAULT_LABEL; nameIn.maxLength = 40;
    nameIn.style.width = "150px"; nameIn.oninput = function () { draft.label = nameIn.value.trim(); };
    b.appendChild(el("div", "sect", "Rak"));
    b.appendChild(row("Nama rak", null, nameIn));

    if (MODE === "mini") {
      b.appendChild(el("div", "sect", "Gambar tile"));
      var prev = el("div", "prevtile"), pbox = el("div", "timg");
      mountTileImage(pbox, draft.mini); prev.appendChild(pbox);
      b.appendChild(prev);
      var gl = el("div", "glyphs");
      Object.keys(MGLYPH).forEach(function (k) {
        var g = el("button", draft.mini.kind === "builtin" && draft.mini.glyph === k ? "on" : "", '<svg viewBox="0 0 24 24">' + MGLYPH[k] + "</svg>");
        g.onclick = function () { draft.mini = Object.assign({}, draft.mini, { kind: "builtin", glyph: k }); buildPanel(); };
        gl.appendChild(g);
      });
      b.appendChild(gl);
      b.appendChild(pbtn("Unggah gambar sendiri...", function () {
        uploadTileImage(function (file) { draft.mini = Object.assign({}, draft.mini, { kind: "custom", file: file, v: Date.now() }); buildPanel(); });
      }));
      b.appendChild(row("Ukuran tile", "Selalu persegi", seg([["Kecil", "s"], ["Sedang", "m"], ["Besar", "l"]], function () { return draft.tile; }, function (v) { draft.tile = v; })));
      b.appendChild(row("Tampilkan nama di tile", null, toggle(function () { return draft.tileNames; }, function (v) { draft.tileNames = v; })));
    }

    b.appendChild(el("div", "sect", "Papan"));
    b.appendChild(row("Papan aktif", boards.length > 1 ? "Tab papan muncul di rak" : "Tab tidak tampil kalau hanya ada satu papan",
      seg(boards.map(function (n) { return [n, n]; }), function () { return draft.board; }, function (v) { draft.board = v; }), true));
    b.appendChild(pbtn("Papan baru", newBoard));
    b.appendChild(pbtn("Ganti nama papan terpilih", renameBoard));
    b.appendChild(pbtn("Hapus papan terpilih (harus kosong)", deleteBoard, true));

    b.appendChild(el("div", "sect", "Isi rak"));
    b.appendChild(row("Bentuk", null, seg([["Kotak", "grid"], ["Daftar", "list"]], function () { return draft.view; }, function (v) { draft.view = v; })));
    b.appendChild(row("Jumlah kolom", null, seg([["3", 3], ["4", 4], ["5", 5], ["6", 6]], function () { return draft.cols; }, function (v) { draft.cols = v; })));
    b.appendChild(row("Ukuran ikon", null, seg([["Kecil", "s"], ["Sedang", "m"], ["Besar", "l"]], function () { return draft.size; }, function (v) { draft.size = v; })));
    b.appendChild(row("Tampilkan nama", null, toggle(function () { return draft.names; }, function (v) { draft.names = v; })));
    b.appendChild(row("Urutan", "Manual: geser item untuk mengubah urutan", seg([["Manual", "manual"], ["Nama", "name"], ["Jenis", "type"], ["Terbaru", "new"]], function () { return draft.sort; }, function (v) { draft.sort = v; }), true));
    b.appendChild(row("Folder di atas", "Hanya untuk urutan otomatis", toggle(function () { return draft.dirsFirst; }, function (v) { draft.dirsFirst = v; })));

    if (MODE === "mini") {
      b.appendChild(el("div", "sect", "Perilaku"));
      b.appendChild(row("Menutup sendiri", "Saat klik di luar rak", toggle(function () { return draft.autoClose; }, function (v) { draft.autoClose = v; })));
      b.appendChild(row("Menutup setelah membuka item", null, toggle(function () { return draft.closeAfterOpen; }, function (v) { draft.closeAfterOpen = v; })));
    }
    b.appendChild(el("div", "sect", "Jendela"));
    b.appendChild(row(MODE === "mini" ? "Ukuran saat terbuka" : "Ukuran jendela", null, seg([["Kecil", "s"], ["Sedang", "m"], ["Besar", "l"], ["Lebar", "w"]], function () { return draft.win; }, function (v) { draft.win = v; })));
    var rg = el("div", "rng"), inp = el("input"), val = el("span", null, "");
    inp.type = "range"; inp.min = 10; inp.max = 90; inp.value = draft.tint == null ? fp.defaultTint : draft.tint; val.textContent = inp.value + "%";
    inp.oninput = function () { draft.tint = Number(inp.value); val.textContent = inp.value + "%"; };
    rg.appendChild(inp); rg.appendChild(val);
    b.appendChild(row("Kegelapan kaca", null, rg));
    b.appendChild(pbtn("Buka folder rak ini di Explorer", function () { fp.call("openDir", { path: DATA }); }));
    b.appendChild(el("div", "note", "File yang kamu masukkan dipindahkan ke folder rak (Dokumen\\Featherpaper\\" + esc(DATA) + "\\" + esc(draft.board || "") + "). Seret item ke luar jendela rak untuk mengeluarkannya ke Desktop. Untuk rak tambahan, buka tab Widget di Featherpaper dan pilih \"+ Salinan\"."));
  }
  function openPanel() {
    draft = clone(cfg); buildPanel(); $("panel").classList.add("show"); render();
    animate($("panel"),true,180);
  }
  function closePanel() {
    var panel = $("panel"), closing = draft;
    animate(panel,false,110).then(function(){
      if (draft !== closing) return;
      panel.classList.remove("show"); draft = null; render();
    });
  }
  function applyDraft() {
    if (!draft) return;
    var boardChanged = draft.board !== cfg.board;
    cfg = Object.assign(cfg, draft);
    saveCfg(); fp.setTint(cfg.tint == null ? fp.defaultTint : cfg.tint);
    $("panel").classList.remove("show"); draft = null;
    sortItems();
    if (MODE === "mini" && collapsed) resizeTile().catch(function(e){console.warn("Rak resize:",e);}); else applyWin();
    renderBoards();
    if (boardChanged) loadItems(); else render();
    toast("Pengaturan diterapkan.", 1800);
  }
  $("gear").onclick = function () { if ($("panel").classList.contains("show")) closePanel(); else openPanel(); };
  $("pApply").onclick = applyDraft;
  $("pCancel").onclick = closePanel;

  loadCfg();
  lastLabel = cfg.label; syncLabel();                  // nama rak yang sudah ada ikut terbaca oleh aplikasi
  document.body.classList.toggle("locked", !!cfg.locked);
  fp.bind();
  fp.post(cfg.locked ? "lock|1" : "lock|0");
  function closeRack(fromHost) {
    if ($("close").disabled) return;
    $("close").disabled = true;
    animate($("wrap"),false,260).then(function(){fp.post(fromHost ? "close-animated" : "close");});
  }
  $("close").onclick = function(){closeRack(false);};
  if (fp.hasHost) window.chrome.webview.addEventListener("message",function(e) {
    var message = e.data;
    if (typeof message === "string") {
      try { message = JSON.parse(message); } catch (_) { return; }
    }
    if (message && message.event === "widget-close") closeRack(true);
    if (message && message.event === "mini-outside" && MODE === "mini" && !collapsed && !changingSize && cfg.autoClose && !busy) collapse();
  });
  fp.setTint(cfg.tint == null ? fp.defaultTint : cfg.tint);
  if (!fp.hasHost) {
    $("body").innerHTML = '<div class="empty"><b>Rak berjalan lewat Featherpaper</b>Nyalakan widget ini dari tab Widget di aplikasi.</div>';
  } else {
    if (MODE === "mini") {
      // Initialize immediately, not after the asynchronous motion settings read.
      // A click during startup waits for this first resize before expanding.
      miniInit = resizeTile().then(function(){ if (collapsed) renderTile(); }).catch(function(e){console.warn("Rak init:",e);});
      Promise.all([miniInit,readMotion()]).then(function(){
        if (!changingSize && collapsed) animate($("wrap"),true,260);
      });
    } else {
      readMotion().then(function(){applyWin();animate($("wrap"),true,300);});
    }
    if (!fp.preview) setInterval(readMotion,5000);
    fp.call("root").then(function (r) { rootAbs = r.path || ""; renderTile(); }).catch(function () {});
    loadBoards().catch(function (e) { toast("Gagal memuat: " + e.message, 8000); });
  }
})();
