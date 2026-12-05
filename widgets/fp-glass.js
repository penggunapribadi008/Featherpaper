/* Pembantu bersama untuk widget kaca Featherpaper. Memasang objek global `fp`:
     fp.post(pesan)        kirim pesan ke program widget ("drag", "close", "alarm|...")
     fp.blurOn             true kalau efek blur Windows aktif (dari ?blur=1 di alamat halaman)
     fp.setTint(persen)    atur kegelapan kaca 10..90
     fp.bind({onClose})    pasang geser lewat elemen #drag dan tombol #close */
(function () {
  var q = new URLSearchParams(location.search);
  var blurOn = q.get("blur") !== "0";
  var fp = window.fp = {
    blurOn: blurOn,
    defaultTint: blurOn ? 45 : 72,
    post: function (m) { try { window.chrome.webview.postMessage(m); } catch (e) {} },
    setTint: function (pct) {
      var v = Math.min(90, Math.max(10, Number(pct) || fp.defaultTint));
      document.documentElement.style.setProperty("--a", String(v / 100));
    },
    bind: function (opts) {
      var top = document.getElementById("drag");
      if (top) {
        top.addEventListener("mousedown", function (e) {
          if (e.button === 0 && !e.target.closest("button,input,textarea,.nodrag")) fp.post("drag");
        });
      }
      var c = document.getElementById("close");
      if (c) {
        c.onclick = function () {
          if (opts && opts.onClose) opts.onClose();
          fp.post("close");
        };
      }
    }
  };
  fp.setTint(fp.defaultTint);

  /* ---- Jembatan ke program widget (berkas, folder, buka, impor) ----
     fp.call(op, args, files?) -> Promise. Jalur selalu relatif terhadap folder data Featherpaper
     (Dokumen\Featherpaper). Ops: root, list, read, write, delete, mkdir, rmdir, rename, open, reveal,
     openDir, eject, search, pick, import, drop (kirim `files` dari DataTransfer), resize. */
  var pending = {}, seq = 0;
  function onMessage(e) {
    var m = e.data;
    if (typeof m === "string") { try { m = JSON.parse(m); } catch (_) { return; } }
    if (!m || m.id == null) return;
    var p = pending[m.id];
    if (!p) return;
    delete pending[m.id];
    if (m.ok) p.res(m.data); else p.rej(new Error(m.error || "gagal"));
  }
  try { window.chrome.webview.addEventListener("message", onMessage); } catch (_) {}
  fp.hasHost = !!(window.chrome && window.chrome.webview);
  fp.call = function (op, args, files, timeoutMs) {
    return new Promise(function (res, rej) {
      var id = ++seq;
      pending[id] = { res: res, rej: rej };
      var msg = "b|" + JSON.stringify(Object.assign({}, args || {}, { id: id, op: op }));
      try {
        var wv = window.chrome.webview;
        if (files && wv.postMessageWithAdditionalObjects) wv.postMessageWithAdditionalObjects(msg, files);
        else wv.postMessage(msg);
      } catch (err) { delete pending[id]; rej(err); return; }
      setTimeout(function () {
        if (pending[id]) { delete pending[id]; rej(new Error("waktu habis")); }
      }, timeoutMs || 20000);
    });
  };
})();
