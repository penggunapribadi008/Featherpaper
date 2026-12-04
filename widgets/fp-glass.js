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
})();
