/* Logika bersama widget Rak: rak.html (Rak penuh) dan rak-mini.html (Rak ringkas: kecil, klik untuk membuka).
   Mode dibaca dari <body data-mode="full|mini">. Tiap salinan widget (?inst=2, 3, ...) punya folder dan pengaturan sendiri. */
(function () {
  "use strict";
  var MODE = document.body.getAttribute("data-mode") === "mini" ? "mini" : "full";
  var INST = fp.inst || "";
  var DATA = (MODE === "mini" ? "RakMini" : "Rak") + (INST ? "-" + INST : "");     // folder di Dokumen\Featherpaper
  var LS = (MODE === "full" && !INST) ? "featherpaper.rak.v1" : "featherpaper.rak." + MODE + (INST ? "." + INST : "") + ".v1";
  var DEFAULT_LABEL = (MODE === "mini" ? "Rak mini" : "Rak") + (INST ? " " + INST : "");
  var COLLAPSED_W = 96, COLLAPSED_H = 112;

  var SIZES = { s: [64, 44], m: [80, 52], l: [104, 70] };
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

  var cfg = { board: "", size: "m", names: true, view: "grid", sort: "name", dirsFirst: true, win: MODE === "mini" ? "s" : "m", tint: null, noticed: false, label: "", autoClose: true, closeAfterOpen: true };
  var boards = [], items = [], busy = false, collapsed = MODE === "mini";

  function $(id) { return document.getElementById(id); }
  function el(t, c, h) { var e = document.createElement(t); if (c) e.className = c; if (h != null) e.innerHTML = h; return e; }
  function esc(s) { return String(s).replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]; }); }
  function loadCfg() { try { var t = JSON.parse(localStorage.getItem(LS)); if (t) cfg = Object.assign(cfg, t); } catch (e) {} }
  function saveCfg() { try { localStorage.setItem(LS, JSON.stringify(cfg)); } catch (e) {} }
  function label() { return cfg.label || DEFAULT_LABEL; }
  function boardPath(name) { return DATA + "/" + (name || cfg.board); }

  var toastTimer = null;
  function toast(msg, ms) {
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

  // Ikon asli Windows lewat jembatan (op "icon"), dimuat bergiliran supaya tidak membebani. Cadangan: ikon per jenis.
  var iconUrl = {}, iconFail = {}, queue = [], active = 0;
  function glyphSvg(t) { return '<svg viewBox="0 0 24 24">' + GLYPH[t] + "</svg>"; }
  function pumpIcons() {
    while (active < 4 && queue.length) {
      (function (job) {
        active++;
        fp.call("icon", { target: job.abs, size: 128 }).then(function (r) {
          if (r && r.abs) { iconUrl[job.abs] = fileUrl(r.abs); job.apply(iconUrl[job.abs]); } else iconFail[job.abs] = 1;
        }).catch(function () { iconFail[job.abs] = 1; }).then(function () { active--; pumpIcons(); });
      })(queue.shift());
    }
  }
  function applyIcon(box, url) {
    var img = new Image();
    img.onload = function () { box.style.background = "none"; box.style.color = ""; box.innerHTML = ""; box.appendChild(img); };
    img.src = url;
  }
  function fillIcon(box, it) {
    var t = typeOf(it);
    box.style.color = COLORS[t]; box.innerHTML = glyphSvg(t);
    if (t === "image" && extOf(it.name) !== "ico") {            // gambar: thumbnail langsung dari berkas
      var im = new Image();
      im.onload = function () { box.style.color = ""; box.innerHTML = ""; box.appendChild(im); };
      im.src = fileUrl(it.abs);
      return;
    }
    if (iconUrl[it.abs]) { applyIcon(box, iconUrl[it.abs]); return; }
    if (iconFail[it.abs]) return;
    queue.push({ abs: it.abs, apply: function (url) { applyIcon(box, url); } });
    pumpIcons();
  }

  /* ---- muat dan gambar ---- */
  function sortItems() {
    var by = cfg.sort;
    items.sort(function (a, b) {
      if (cfg.dirsFirst && a.dir !== b.dir) return a.dir ? -1 : 1;
      if (by === "new") return b.mtime - a.mtime;
      if (by === "type") { var ta = typeOf(a), tb = typeOf(b); if (ta !== tb) return ta < tb ? -1 : 1; }
      return a.name.localeCompare(b.name, "id", { numeric: true, sensitivity: "base" });
    });
  }
  function renderBoards() {
    var box = $("boards"); box.innerHTML = "";
    boards.forEach(function (b) {
      var btn = el("button", b === cfg.board ? "on" : "", esc(b));
      btn.onclick = function () { cfg.board = b; saveCfg(); loadItems(); renderBoards(); };
      box.appendChild(btn);
    });
    var add = el("button", "add", "+"); add.title = "Papan baru";
    add.onclick = newBoard; box.appendChild(add);
  }
  function renderTile() {
    if (MODE !== "mini") return;
    var mo = $("mosaic"); mo.innerHTML = "";
    items.slice(0, 4).forEach(function (it) { var b = el("div", "mi"); mo.appendChild(b); fillIcon(b, it); });
    for (var i = items.length; i < 4; i++) mo.appendChild(el("div", "mi empty"));
    $("tname").textContent = label();
    $("badge").textContent = items.length ? String(items.length) : "";
    $("badge").style.display = items.length ? "" : "none";
  }
  function render() {
    var body = $("body"), wrap = $("wrap");
    wrap.classList.toggle("nonames", !cfg.names);
    body.style.setProperty("--cell", SIZES[cfg.size][0] + "px");
    body.style.setProperty("--icon", SIZES[cfg.size][1] + "px");
    body.className = "body" + (cfg.view === "list" ? " list" : "") + (cfg.names ? "" : " nonames");
    $("title").textContent = $("panel").classList.contains("show") ? "Pengaturan" : label();
    $("count").textContent = items.length ? items.length + " item di " + cfg.board : "";
    renderTile();
    if (!items.length) {
      body.innerHTML = '<div class="empty"><b>' + esc(label()) + ' masih kosong</b>Seret file, pintasan, atau folder dari desktop ke sini. Filenya dipindahkan ke folder Rak, jadi desktopmu jadi bersih.</div>';
      return;
    }
    var grid = el("div", "grid");
    items.forEach(function (it) {
      var tile = el("div", "tile", '<div class="ic"></div><div class="nm">' + esc(displayName(it)) + '</div><div class="meta">' + (it.dir ? "Folder" : sizeText(it.size)) + "</div>");
      fillIcon(tile.querySelector(".ic"), it);
      tile.title = displayName(it);
      tile.onclick = function () { openItem(it); };
      tile.oncontextmenu = function (e) { e.preventDefault(); showCtx(e, it); };
      grid.appendChild(tile);
    });
    body.innerHTML = ""; body.appendChild(grid);
  }
  function loadItems() {
    if (!cfg.board) return Promise.resolve();
    return fp.call("list", { path: boardPath() }).then(function (r) { items = r.entries || []; sortItems(); render(); })
      .catch(function (e) { toast("Gagal membaca rak: " + e.message); });
  }
  function loadBoards() {
    return fp.call("list", { path: DATA }).then(function (r) {
      boards = (r.entries || []).filter(function (e) { return e.dir; }).map(function (e) { return e.name; })
        .sort(function (a, b) { return a.localeCompare(b, "id", { numeric: true, sensitivity: "base" }); });
      if (!boards.length) return fp.call("mkdir", { path: DATA + "/Utama" }).then(function () { boards = ["Utama"]; });
    }).then(function () {
      if (boards.indexOf(cfg.board) < 0) cfg.board = boards[0];
      saveCfg(); renderBoards(); return loadItems();
    });
  }

  /* ---- mode ringkas: kecil, klik untuk membuka ---- */
  function expand() {
    if (MODE !== "mini" || !collapsed) return;
    collapsed = false; $("wrap").classList.remove("collapsed");
    var w = WINS[cfg.win] || WINS.s;
    fp.call("resize", { w: w[0], h: w[1], place: "expand" }).catch(function () {});
    loadItems();
  }
  function collapse() {
    if (MODE !== "mini" || collapsed) return;
    collapsed = true; hideCtx(); $("panel").classList.remove("show"); $("wrap").classList.add("collapsed");
    fp.call("resize", { w: COLLAPSED_W, h: COLLAPSED_H, place: "collapse" }).catch(function () {});
  }
  if (MODE === "mini") {
    $("wrap").classList.add("collapsed");
    var down = null;
    $("tile").addEventListener("mousedown", function (e) { if (e.button === 0) down = { x: e.clientX, y: e.clientY, moved: false }; });
    document.addEventListener("mousemove", function (e) {
      if (!down || down.moved || !collapsed) return;
      if (Math.abs(e.clientX - down.x) + Math.abs(e.clientY - down.y) > 6) { down.moved = true; fp.post("drag"); }   // geser tile
    });
    document.addEventListener("mouseup", function () { var d = down; down = null; if (d && !d.moved && collapsed) expand(); });
    $("collapse").onclick = collapse;
    window.addEventListener("blur", function () {
      if (collapsed || !cfg.autoClose || busy) return;
      setTimeout(function () { if (!collapsed && !busy && !document.hasFocus()) collapse(); }, 250);
    });
    document.addEventListener("keydown", function (e) { if (e.key === "Escape" && !busy) collapse(); });
  }

  /* ---- aksi ---- */
  function openItem(it) {
    fp.call("open", { path: boardPath() + "/" + it.name }).catch(function (e) { toast("Gagal membuka: " + e.message); });
    if (MODE === "mini" && cfg.closeAfterOpen) collapse();
  }
  function newBoard() {
    ask("Nama papan baru", "", "Buat").then(function (name) {
      if (!name) return;
      if (/[\\\/:*?"<>|]/.test(name)) { toast('Nama tidak boleh memuat \\ / : * ? " < > |'); return; }
      return fp.call("mkdir", { path: boardPath(name) }).then(function () { cfg.board = name; saveCfg(); return loadBoards(); });
    }).catch(function (e) { toast(e.message); });
  }
  function renameBoard() {
    ask("Ganti nama papan", cfg.board, "Simpan").then(function (name) {
      if (!name || name === cfg.board) return;
      return fp.call("rename", { path: boardPath(), name: name }).then(function (r) { cfg.board = r.name; saveCfg(); return loadBoards(); });
    }).catch(function (e) { toast("Gagal: " + e.message); });
  }
  function deleteBoard() {
    if (boards.length <= 1) { toast("Harus ada minimal satu papan."); return; }
    fp.call("rmdir", { path: boardPath() }).then(function () { cfg.board = ""; return loadBoards(); })
      .catch(function () { toast("Papan masih ada isinya. Keluarkan file-nya dulu."); });
  }
  function eject(it) {
    fp.call("eject", { path: boardPath() + "/" + it.name }).then(function (r) { toast("Dikembalikan ke Desktop: " + r.name); return loadItems(); })
      .catch(function (e) { toast("Gagal: " + e.message); });
  }
  function renameItem(it) {
    ask("Ganti nama", it.name, "Simpan").then(function (name) {
      if (!name || name === it.name) return;
      return fp.call("rename", { path: boardPath() + "/" + it.name, name: name }).then(loadItems);
    }).catch(function (e) { toast("Gagal: " + e.message); });
  }
  function renameRak() {
    ask("Nama rak ini", label(), "Simpan").then(function (name) {
      if (!name) return;
      cfg.label = name; saveCfg(); render(); buildPanel();
    });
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

  /* ---- impor: seret-lepas dan dialog ---- */
  function report(r) {
    var n = (r.moved || []).length, f = (r.failed || []).length;
    if (!n && !f) { toast("Tidak ada berkas yang bisa dipindahkan."); return; }
    var msg = n + " item dipindahkan ke " + cfg.board + (f ? ", " + f + " gagal" : "") + ".";
    if (!cfg.noticed) { msg += " File asli dipindahkan dari lokasi lamanya. Klik kanan untuk mengeluarkannya lagi."; cfg.noticed = true; saveCfg(); toast(msg, 7000); }
    else toast(msg);
  }
  function runImport(fn) {
    toast("Memindahkan...", 60000);
    fn().then(function (r) { report(r); return loadItems(); }).catch(function (e) { toast("Gagal: " + e.message); });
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
  $("addFile").onclick = function () {
    busy = true;
    fp.call("pick", {}, null, 600000).then(function (r) {
      busy = false;
      if (!r.paths || !r.paths.length) return;
      runImport(function () { return fp.call("import", { path: boardPath(), paths: r.paths }, null, 600000); });
    }).catch(function (e) { busy = false; toast("Gagal: " + e.message); });
  };

  /* ---- pengaturan ---- */
  function row(lab, hint, ctrl) {
    var r = el("div", "row"), l = el("div", "l", lab);
    if (hint) l.appendChild(el("span", "hint", hint));
    r.appendChild(l); if (ctrl) r.appendChild(ctrl); return r;
  }
  function seg(opts, get, set) {
    var w = el("div", "seg");
    opts.forEach(function (o) {
      var b = el("button", get() === o[1] ? "on" : "", o[0]);
      b.onclick = function () { set(o[1]); Array.prototype.forEach.call(w.children, function (x) { x.classList.remove("on"); }); b.classList.add("on"); saveCfg(); sortItems(); render(); };
      w.appendChild(b);
    });
    return w;
  }
  function toggle(get, set) {
    var s = el("div", "sw" + (get() ? " on" : ""));
    s.onclick = function () { var v = !get(); set(v); s.classList.toggle("on", v); saveCfg(); sortItems(); render(); };
    return s;
  }
  function pbtn(lab, fn, warn) { var b = el("button", "pbtn" + (warn ? " warn" : ""), lab); b.onclick = function () { fn(b); }; return b; }
  function applyWin() {
    if (MODE === "mini" && collapsed) return;
    var w = WINS[cfg.win] || WINS.m; fp.call("resize", { w: w[0], h: w[1] }).catch(function () {});
  }
  function buildPanel() {
    var b = $("pbody"); b.innerHTML = "";
    b.appendChild(el("div", "sect", "Rak: " + esc(label())));
    b.appendChild(pbtn("Ganti nama rak ini", renameRak));
    b.appendChild(el("div", "sect", "Papan: " + esc(cfg.board)));
    b.appendChild(pbtn("Papan baru", newBoard));
    b.appendChild(pbtn("Ganti nama papan ini", renameBoard));
    b.appendChild(pbtn("Hapus papan ini (harus kosong)", deleteBoard, true));
    b.appendChild(el("div", "sect", "Tampilan"));
    b.appendChild(row("Bentuk", null, seg([["Kotak", "grid"], ["Daftar", "list"]], function () { return cfg.view; }, function (v) { cfg.view = v; })));
    b.appendChild(row("Ukuran ikon", null, seg([["Kecil", "s"], ["Sedang", "m"], ["Besar", "l"]], function () { return cfg.size; }, function (v) { cfg.size = v; })));
    b.appendChild(row("Tampilkan nama", null, toggle(function () { return cfg.names; }, function (v) { cfg.names = v; })));
    b.appendChild(row("Urutkan", null, seg([["Nama", "name"], ["Jenis", "type"], ["Terbaru", "new"]], function () { return cfg.sort; }, function (v) { cfg.sort = v; })));
    b.appendChild(row("Folder di atas", null, toggle(function () { return cfg.dirsFirst; }, function (v) { cfg.dirsFirst = v; })));
    if (MODE === "mini") {
      b.appendChild(el("div", "sect", "Perilaku"));
      b.appendChild(row("Menutup sendiri", "Saat klik di luar rak", toggle(function () { return cfg.autoClose; }, function (v) { cfg.autoClose = v; })));
      b.appendChild(row("Menutup setelah membuka item", null, toggle(function () { return cfg.closeAfterOpen; }, function (v) { cfg.closeAfterOpen = v; })));
    }
    b.appendChild(el("div", "sect", "Jendela"));
    b.appendChild(row(MODE === "mini" ? "Ukuran saat terbuka" : "Ukuran jendela", null, seg([["Kecil", "s"], ["Sedang", "m"], ["Besar", "l"], ["Lebar", "w"]], function () { return cfg.win; }, function (v) { cfg.win = v; applyWin(); })));
    var rg = el("div", "rng"), inp = el("input"), val = el("span", null, "");
    inp.type = "range"; inp.min = 10; inp.max = 90; inp.value = cfg.tint == null ? fp.defaultTint : cfg.tint; val.textContent = inp.value + "%";
    inp.oninput = function () { cfg.tint = Number(inp.value); val.textContent = inp.value + "%"; fp.setTint(cfg.tint); saveCfg(); };
    rg.appendChild(inp); rg.appendChild(val);
    b.appendChild(row("Kegelapan kaca", null, rg));
    b.appendChild(el("div", "sect", "Folder"));
    b.appendChild(pbtn("Buka folder rak ini di Explorer", function () { fp.call("openDir", { path: DATA }); }));
    b.appendChild(el("div", "note", "File yang kamu masukkan dipindahkan ke folder rak (Dokumen\\Featherpaper\\" + esc(DATA) + "\\" + esc(cfg.board) + "). Tiap papan adalah satu subfolder, jadi kamu juga bisa mengatur isinya langsung dari Explorer. Untuk rak tambahan, buka tab Widget di Featherpaper dan pilih \"+ Salinan\"."));
  }
  $("gear").onclick = function () {
    var open = !$("panel").classList.contains("show");
    $("panel").classList.toggle("show", open);
    if (open) buildPanel();
    render();
  };

  fp.bind();
  loadCfg();
  fp.setTint(cfg.tint == null ? fp.defaultTint : cfg.tint);
  if (!fp.hasHost) {
    $("body").innerHTML = '<div class="empty"><b>Rak berjalan lewat Featherpaper</b>Nyalakan widget ini dari tab Widget di aplikasi.</div>';
  } else {
    if (MODE === "mini") fp.call("resize", { w: COLLAPSED_W, h: COLLAPSED_H }).catch(function () {});
    else applyWin();
    loadBoards().catch(function (e) { toast("Gagal memuat: " + e.message, 8000); });
  }
})();
