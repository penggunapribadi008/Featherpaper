/* Pembantu bersama untuk widget kaca Featherpaper. Memasang objek global `fp`:
     fp.post(pesan)        kirim pesan ke program widget ("drag", "close", "alarm|...")
     fp.blurOn             true kalau material frosted aktif (dari ?blur=1 di alamat halaman)
     fp.setTint(persen)    atur kegelapan kaca 10..90
     fp.bind({onClose})    pasang geser lewat elemen #drag dan tombol #close */
(function () {
  var q = new URLSearchParams(location.search);
  var isDock = /(?:^|\/)dock\.html$/i.test(location.pathname);
  var blurOn = !isDock && q.get("blur") !== "0";
  var liquid = document.querySelector('meta[name="fp-surface"][content="liquid"]') !== null;
  if (liquid) {
    document.documentElement.classList.add("fp-liquid");
    document.documentElement.dataset.theme = "auto";
  }
  // Mode pratinjau (?preview=1): dipakai kartu di tab Widget. Halaman hanya TAMPIL: tidak boleh menulis
  // penyimpanan, tidak mengirim pesan ke program widget, dan memakai data contoh untuk Rak dan Journal.
  var preview = q.get("preview") === "1";
  if (blurOn) document.documentElement.classList.add("fp-frosted");
  if (preview) {
    document.documentElement.classList.add("fp-preview");
    try {
      Storage.prototype.setItem = function () {};
      Storage.prototype.removeItem = function () {};
      Storage.prototype.clear = function () {};
    } catch (_) {}
  }
  var fp = window.fp = {
    blurOn: blurOn,
    defaultTint: liquid ? (blurOn ? 48 : 76) : blurOn ? 45 : 78,
    preview: preview,
    inst: (/^[A-Za-z0-9_-]*$/.test(q.get("inst") || "") ? (q.get("inst") || "") : ""),
    post: function (m) {
      if (preview) return;
      if (m === "drag" && fp.suspendFrost) fp.suspendFrost();
      try { window.chrome.webview.postMessage(m); } catch (e) { if (m === "drag" && fp.resumeFrost) fp.resumeFrost(); }
    },
    setTint: function (pct) {
      var v = Math.min(90, Math.max(10, Number(pct) || fp.defaultTint));
      document.documentElement.style.setProperty("--a", String(v / 100));
    },
    bind: function (opts) {
      var top = document.getElementById("drag");
      if (top) {
        if (!preview && !document.getElementById("lock") && !top.querySelector(".fp-position-lock")) {
          var key = "featherpaper.position-lock:" + location.pathname + ":" + fp.inst;
          var locked = false;
          try { locked = localStorage.getItem(key) === "1"; } catch (_) {}
          var lock = document.createElement("button");
          lock.type = "button";
          lock.className = "ib fp-position-lock nodrag";
          function paintLock() {
            document.body.classList.toggle("locked", locked);
            lock.title = locked ? "Buka kunci posisi" : "Kunci posisi";
            lock.setAttribute("aria-label", lock.title);
            lock.setAttribute("aria-pressed", String(locked));
            lock.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="5" y="11" width="14" height="9" rx="2"/><path d="' + (locked ? 'M8 11V8a4 4 0 0 1 8 0v3' : 'M8 11V8a4 4 0 0 1 7.5-2') + '"/></svg>';
            fp.post(locked ? "lock|1" : "lock|0");
          }
          lock.onclick = function () {
            locked = !locked;
            try { localStorage.setItem(key, locked ? "1" : "0"); } catch (_) {}
            paintLock();
          };
          var close = document.getElementById("close");
          top.insertBefore(lock, close && close.parentNode === top ? close : null);
          paintLock();
        }
        top.addEventListener("mousedown", function (e) {
          if (e.button === 0 && !document.body.classList.contains("locked") && !e.target.closest("button,input,textarea,.nodrag")) fp.post("drag");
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
    clearTimeout(p.timer);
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
      if (!pending[id]) return;
      pending[id].timer = setTimeout(function () {
        if (pending[id]) { delete pending[id]; rej(new Error("waktu habis")); }
      }, timeoutMs || 20000);
    });
  };
  // Shared live wallpaper texture. A single in-flight request per widget; the
  // engine only produces frames while a widget requests them. CSS clips the panel.
  if (blurOn && !preview && fp.hasHost) {
    var frostTimer, frostBusy = false, frostAgain = false, revision = "";
    var moving = false, generation = 0, restorePending = false;
    var root = document.documentElement;
    var video = null, videoLayer = null, videoSource = "", fallbackSource = "", videoStarted = 0;
    var haveClock = false, lastClock = null, videoSynced = false;
    var clockReceived = 0, lastSeek = -Infinity, driftSamples = 0, lastDriftStamp = 0, lastPlaying = null;
    var geometryKey = "", frameReady = false, waitingFrame = false, frameWaitStart = 0;
    var filteredError = null, seekDirection = 0, playPending = false, transitioning = false, lastRateChange = -Infinity;
    var frameCallback = null, frameStats = {presented:0, mediaTime:0, at:0, fps:0, dropped:0};
    function trackFrames(v) {
      if (!v.requestVideoFrameCallback) return;
      var prevCount = 0, sampleAt = 0, sampleCount = 0;
      function frame(now, meta) {
        if (video !== v) return;
        var count = meta.presentedFrames || prevCount + 1;
        if (!sampleAt) { sampleAt = now; sampleCount = count; }
        if (now - sampleAt >= 1000) {
          frameStats.fps = (count - sampleCount) * 1000 / (now - sampleAt);
          sampleAt = now; sampleCount = count;
          if (v.getVideoPlaybackQuality) frameStats.dropped = v.getVideoPlaybackQuality().droppedVideoFrames;
        }
        frameStats.presented = count; frameStats.mediaTime = meta.mediaTime;
        frameStats.at = meta.expectedDisplayTime || now;
        prevCount = count;
        frameCallback = v.requestVideoFrameCallback(frame);
      }
      frameCallback = v.requestVideoFrameCallback(frame);
    }
    // Local diagnostic, accessible in a WebView developer console. No external reporting.
    fp.frostStats = function(){
      var drift = null;
      if (video && lastClock && frameStats.presented && performance.now()-frameStats.at < 1000) {
        var expected = lastClock.time + (lastClock.playing ? (frameStats.at-clockReceived)/1000 : 0);
        drift = expected - frameStats.mediaTime;
        var d = video.duration;
        if (Number.isFinite(d) && d>0) drift = ((drift+d/2)%d+d)%d-d/2;
      }
      return Object.assign({}, frameStats, {mode:video ? "video" : fallbackSource ? "fallback" : "static", clockErrorMs:filteredError === null ? null : Math.round(filteredError*1000), frameDelayMs:drift === null ? null : Math.round(drift*1000), rate:video ? video.playbackRate : null});
    };
    // Optional per-widget readout: Ctrl+Shift+F when the widget has keyboard focus.
    var diagnostic = null, diagnosticTimer = null;
    document.addEventListener("keydown", function(e){
      if (!e.ctrlKey || !e.shiftKey || e.code !== "KeyF" || e.repeat) return;
      e.preventDefault();
      if (diagnostic) { clearInterval(diagnosticTimer); diagnostic.remove(); diagnostic=null; return; }
      diagnostic = document.createElement("div"); diagnostic.className="fp-frost-diagnostic";
      document.body.appendChild(diagnostic);
      function paint(){ var d=fp.frostStats(); diagnostic.textContent=d.mode+" | "+(d.mode==="video" ? d.fps.toFixed(1)+" fps | "+(d.frameDelayMs===null?"—":d.frameDelayMs+" ms")+" | drop "+d.dropped : "no video FPS"); }
      paint(); diagnosticTimer=setInterval(paint,1000);
    });
    function clearVideo() {
      root.classList.remove("fp-video-ready");
      if (video) { if (frameCallback !== null && video.cancelVideoFrameCallback) video.cancelVideoFrameCallback(frameCallback); video.pause(); video.removeAttribute("src"); video.load(); }
      frameCallback = null; filteredError = null; seekDirection = 0; playPending = false; lastRateChange = -Infinity;
      frameStats = {presented:0, mediaTime:0, at:0, fps:0, dropped:0};
      if (videoLayer) videoLayer.remove();
      video = videoLayer = null; videoSource = ""; haveClock = videoSynced = false; lastClock = null;
      clockReceived = 0; lastSeek = -Infinity; driftSamples = 0; lastDriftStamp = 0; lastPlaying = null;
      geometryKey = ""; frameReady = waitingFrame = false; frameWaitStart = 0;
    }
    function failVideo() {
      if (!videoSource) return;
      fallbackSource = videoSource; clearVideo(); revision = ""; queueFrost();
    }
    function ensureVideo(src) {
      if (videoSource === src && video) return true;
      clearVideo();
      var wrap = document.querySelector(".wrap");
      if (!wrap) return false;
      videoSource = src; videoStarted = performance.now();
      videoLayer = document.createElement("div");
      videoLayer.className = "fp-live-video-layer"; videoLayer.setAttribute("aria-hidden", "true");
      video = document.createElement("video");
      video.muted = true; video.defaultMuted = true; video.loop = true; video.playsInline = true;
      video.preload = "auto"; video.disablePictureInPicture = true; video.tabIndex = -1;
      var own = video;
      own.addEventListener("error", function(){ if (video === own) failVideo(); });
      own.addEventListener("loadedmetadata", function(){ if (video === own) queueFrost(); });
      var crop = document.createElement("div"); crop.className = "fp-live-video-crop";
      crop.appendChild(video); videoLayer.appendChild(crop); wrap.prepend(videoLayer); video.src = src; trackFrames(video);
      return true;
    }
    function applyVideo(m) {
      if (!ensureVideo(m.video)) return false;
      var v = video;
      if (v.error || (!frameReady && v.readyState < 2 && performance.now() - videoStarted > 15000)) { failVideo(); return false; }
      var c = m.clock;
      // Only accept new clock samples. A temporary missing/stale disk read must
      // not pause a video that is already playing.
      if (c && Number.isFinite(c.time) && Number.isFinite(c.stamp) && (!lastClock || c.stamp !== lastClock.stamp)) {
        lastClock = c; haveClock = true;
        clockReceived = performance.now() - Math.max(0, Date.now() - c.stamp);
      }
      c = lastClock;
      var fit = c && c.scale === "fit" ? "contain" : c && c.scale === "stretch" ? "fill" : "cover";
      var nextGeometry = [m.w,m.h,m.x,m.y,fit].join("|");
      if (geometryKey !== nextGeometry) {
        geometryKey = nextGeometry;
        v.style.width = m.w + "px"; v.style.height = m.h + "px";
        // The crop has a 12px overscan on every side for the 4px filter.
        v.style.left = (m.x + 12) + "px"; v.style.top = (m.y + 12) + "px";
        v.style.objectFit = fit;
      }
      if (!haveClock || !c || v.readyState < 1) {
        if (performance.now() - videoStarted > 15000) failVideo();
        return false;
      }
      var now = performance.now();
      var age = Math.max(0, (now - clockReceived) / 1000);
      var playing = !!c.playing && age < 10 && !document.hidden && !moving;
      var fresh = age < .7;
      var desired = Math.max(0, c.time + (c.playing ? age : 0));
      var duration = v.duration;
      if (Number.isFinite(duration) && duration > 0) desired %= duration;
      var error = desired - v.currentTime;
      if (Number.isFinite(duration) && duration > 0) {
        if (error > duration / 2) error -= duration;
        if (error < -duration / 2) error += duration;
      }
      // Phase-lock to the player clock. Slew small drift, seek only when
      // a large error persists or playback starts/resumes. Never seek on each poll.
      var stateChanged = lastPlaying !== playing;
      if (stateChanged) { filteredError = null; driftSamples = 0; seekDirection = 0; }
      var newSample = fresh && c.stamp !== lastDriftStamp;
      if (newSample && !v.seeking) {
        lastDriftStamp = c.stamp;
        filteredError = filteredError === null ? error : .65 * filteredError + .35 * error;
        var sign = Math.sign(error);
        if (Math.abs(error) > .25) {
          driftSamples = sign === seekDirection ? driftSamples + 1 : 1;
          seekDirection = sign;
        } else { driftSamples = 0; seekDirection = 0; }
      }
      if (fresh && !v.seeking && !transitioning && (!videoSynced ||
          (stateChanged && Math.abs(error) > .08) ||
          (playing && driftSamples >= 3 && now - lastSeek > 1800) ||
          (!playing && Math.abs(error) > .10 && now - lastSeek > 800))) {
        try { v.currentTime = desired; videoSynced = true; lastSeek = now; driftSamples = 0; filteredError = null; }
        catch (_) { return false; }
      }
      lastPlaying = playing;
      if (!transitioning && !v.seeking) {
        var e = filteredError || 0;
        var deadband = Math.max(.025, .75 / (Number(m.fps) || 30));
        var rate = playing && fresh && Math.abs(e) > deadband ? 1 + Math.max(-.04, Math.min(.04, e * .30)) : 1;
        // Quantize and limit the rate adjustment to clock updates, not video frames.
        rate = Math.round(rate * 200) / 200;
        if (Math.abs(v.playbackRate-rate) >= .005 && (stateChanged || !fresh || (newSample && now-lastRateChange >= 400))) { v.playbackRate = rate; lastRateChange = now; }
      }
      if (playing && v.paused && !playPending) {
        playPending = true;
        v.play().catch(function(e){ if (video === v && e.name !== "AbortError") failVideo(); }).finally(function(){if(video===v) playPending=false;});
      } else if (!playing && !v.paused) v.pause();
      if (v.readyState >= 2 && !v.seeking && videoSynced) {
        // On first load wait for a decoded frame when playing; do not replace
        // the existing glass with an empty video surface.
        if (!frameReady && playing && v.requestVideoFrameCallback) {
          if (!waitingFrame) {
            waitingFrame = true; frameWaitStart = now;
            v.requestVideoFrameCallback(function(){ if(video === v){frameReady = true; waitingFrame = false; queueFrost();} });
          }
          if (now - frameWaitStart < 1000) return false;
        }
        frameReady = true;
        root.classList.add("fp-video-ready"); return true;
      }
      return false;
    }
    fp.setFrostTransition = function(active) {
      transitioning = !!active;
      if (transitioning && video) video.playbackRate = 1;
      if (!transitioning) { filteredError = null; driftSamples = 0; queueFrost(); }
    };
    fp.suspendFrost = function () {
      if (moving) return;
      moving = true; generation++; restorePending = false; frostAgain = false;
      clearTimeout(frostTimer);
      root.classList.add("fp-frost-moving");
      if (video) { video.pause(); video.playbackRate = 1; videoSynced = false; frameReady = false; filteredError = null; lastRateChange = -Infinity; }
    };
    fp.resumeFrost = function () {
      if (!moving) return;
      moving = false; generation++; restorePending = true;
      scheduleFrost(0);
    };
    function scheduleFrost(ms) {
      clearTimeout(frostTimer);
      if (!moving) frostTimer = setTimeout(refreshFrost, ms);
    }
    function refreshFrost() {
      if (moving) return;
      if (frostBusy) { frostAgain = true; return; }
      if (document.hidden) { scheduleFrost(1000); return; }
      frostBusy = true;
      var started = performance.now(), token = generation;
      var interval = 1500;
      fp.call("frosted", {revision:revision, fallbackSource:fallbackSource}, null, 3000).then(async function(m) {
        if (moving || token !== generation) return;
        if (m && m.moving) { interval = 32; return; }
        var fps = Number(m && m.fps);
        interval = m && m.live ? 1000 / (Number.isFinite(fps) && fps > 0 ? Math.min(240, fps) : 30) : 1500;
        var st = root.style;
        if (m && typeof m.video === "string" && m.video.startsWith("file:") &&
            [m.w,m.h,m.x,m.y].every(Number.isFinite) && m.w > 0 && m.h > 0) {
          // WebView's media/compositor pipeline presents decoded video on display refresh,
          // independent of this low-frequency clock/position synchronization.
          interval = 120;
          if (applyVideo(m) && restorePending) { restorePending = false; root.classList.remove("fp-frost-moving"); }
          return;
        }
        if (video) clearVideo();
        if (m && typeof m.revision === "string" &&
            [m.w,m.h,m.x,m.y].every(Number.isFinite) && m.w > 0 && m.h > 0) {
          if (/^data:image\/jpeg;base64,[A-Za-z0-9+/=]+$/.test(m.image || "")) {
            // Decode before swapping; a response from before the drag must never repaint.
            var next = new Image();
            next.src = m.image;
            try { await next.decode(); } catch (_) { interval = Math.min(interval, 100); return; }
            if (moving || token !== generation) return;
            st.setProperty("--fp-frost-image", 'url("' + m.image + '")');
            revision = m.revision;
          }
          if (revision === m.revision) {
            st.setProperty("--fp-frost-size", m.w + "px " + m.h + "px");
            st.setProperty("--fp-frost-position", m.x + "px " + m.y + "px");
          }
        } else {
          revision = "";
          ["--fp-frost-image","--fp-frost-size","--fp-frost-position"].forEach(function(k){st.removeProperty(k);});
        }
        if (restorePending) { restorePending = false; root.classList.remove("fp-frost-moving"); }
      }).catch(function(){ if (!moving && token === generation) { interval = 250; } }).finally(function(){
        frostBusy = false;
        var again = frostAgain || token !== generation; frostAgain = false;
        scheduleFrost(again ? 0 : Math.max(0, interval - (performance.now() - started)));
      });
    }
    function queueFrost() { if (!moving) scheduleFrost(0); }
    window.chrome.webview.addEventListener("message",function(e){
      var m=e.data; if(typeof m==="string") {try{m=JSON.parse(m);}catch(_){return;}}
      if (!m) return;
      if (m.event === "frosted-drag-start") fp.suspendFrost();
      if (m.event === "frosted-drag-end") fp.resumeFrost();
      if (m.event === "frosted-position") queueFrost();
    });
    window.addEventListener("resize",queueFrost);
    document.addEventListener("visibilitychange",function(){ if (document.hidden && video) video.pause(); else { videoSynced = false; frameReady = false; queueFrost(); } });
    refreshFrost();
  }
  if (liquid && !preview && fp.hasHost) {
    fp.call("read", {path:"Dock/dock.json"}).then(function(result) {
      var settings = JSON.parse(result.text || "{}").cfg;
      if (settings && ["auto","light","dark"].includes(settings.theme)) {
        document.documentElement.dataset.theme = settings.theme;
      }
    }).catch(function(){});
  }
  /* ---- Data contoh untuk pratinjau: Rak dan Journal tampil terisi tanpa menyentuh berkas pengguna ---- */
  if (preview) {
    var today = new Date();
    var p2 = function (n) { return (n < 10 ? "0" : "") + n; };
    var day = function (off) {
      var d = new Date(today.getFullYear(), today.getMonth(), today.getDate() - off);
      return d.getFullYear() + "-" + p2(d.getMonth() + 1) + "-" + p2(d.getDate());
    };
    var entry = function (date, mood, title, body) { return { text: "---\ndate: " + date + "\nmood: " + mood + "\n---\n# " + title + "\n\n" + body + "\n" }; };
    var fs = { "Rak/Game": { dir: true }, "Rak/Kerja": { dir: true }, "Rak/Stream": { dir: true } };
    [["Mod", true], ["Wuthering Waves.lnk"], ["Genshin Impact.lnk"], ["Zelda TotK.lnk"], ["Clip stream.mp4"], ["Screenshot.png"], ["Catatan.txt"], ["Musik.mp3"], ["Tools.zip"]].forEach(function (f, i) {
      fs["Rak/Game/" + f[0]] = { dir: !!f[1], size: 40960 * (i + 3), mtime: i };
    });
    fs["Journal/" + day(0) + ".md"] = entry(day(0), 4, "Hari yang tenang", "Hari ini ngoding widget dan minum kopi sambil dengar musik.\nBesok lanjut lagi.");
    fs["Journal/" + day(1) + ".md"] = entry(day(1), 3, "Biasa saja", "Banyak rapat, tapi sempat jalan sore.");
    fs["Journal/" + day(2) + ".md"] = entry(day(2), 5, "Hari yang seru", "Stream pertama berjalan lancar.");
    fs["Dock/dock.json"] = { text: JSON.stringify({ v: 1, cfg: {}, items: [
      { p: "C:\\contoh\\Chrome.lnk", n: "Chrome" }, { p: "C:\\contoh\\Discord.lnk", n: "Discord" }, { p: "C:\\contoh\\Steam.lnk", n: "Steam" },
      { p: "C:\\contoh\\Wuthering Waves.lnk", n: "Wuthering Waves" }, { p: "C:\\contoh\\OBS Studio.lnk", n: "OBS Studio" }, { p: "C:\\contoh\\Explorer", n: "Explorer" } ] }) };
    var norm = function (p) { return p.replace(/^Rak[^\/]*/, "Rak"); };   // Rak, RakMini, Rak-2, ... memakai data contoh yang sama
    var children = function (dir) {
      dir = norm(dir);
      var out = [], pre = dir + "/";
      Object.keys(fs).forEach(function (k) {
        if (k.indexOf(pre) === 0 && k.slice(pre.length).indexOf("/") < 0) {
          var e = fs[k];
          out.push({ name: k.slice(pre.length), dir: !!e.dir, size: e.size || 0, mtime: e.mtime || 0, abs: "C:\\contoh\\" + k.replace(/\//g, "\\") });
        }
      });
      return out;
    };
    fp.call = function (op, args) {
      var p = (args && args.path) || "";
      return new Promise(function (res) {
        setTimeout(function () {
          if (op === "list") res({ entries: children(p), abs: "C:\\contoh" });
          else if (op === "read") res({ text: fs[norm(p)] && fs[norm(p)].text != null ? fs[norm(p)].text : null });
          else if (op === "search") res({ hits: [] });
          else res({});
        }, 0);
      });
    };
  }
})();
