// v0.5.26: image mode of the viewer shell (spec §3.1, §3.3, D5-D8). A classic
// script like code-view.js. The image is only ever shown through <img>, so an
// SVG's scripts never run and its external references are never fetched.
(() => {
  // The same range as a PDF's zoom (PDF_ZOOM_MIN / MAX); fit is never clamped below ZOOM_MIN, and an SVG's fit is capped at ZOOM_MAX.
  const ZOOM_MIN = 0.25, ZOOM_MAX = 5;
  let st = null; // the shown (or loading) image, see open()
  let post = () => {};
  let viewTimer = 0;
  let ro = null; // the ResizeObserver on the root element while an image is open
  let bound = false; // whether the listeners below are added
  let drag = null; // the last pointer position of a left-drag pan
  let gestureStart = 1;

  const clamp = (z) => Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z));
  const factor = () => (st.zoom == null ? st.fit : st.zoom);
  const ready = () => !!(st && st.loaded && !st.failed);

  // The body's content box: the viewport less the body padding.
  const pane = () => {
    const de = document.documentElement, cs = getComputedStyle(document.body);
    return {
      w: de.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight),
      h: de.clientHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom),
    };
  };

  // D5: fit the pane both ways; a raster image is never scaled above 1:1.
  const computeFit = () => {
    if (!st.w) { st.fit = 1; return; } // no natural size: the pane width is the base
    const p = pane(), f = [];
    if (p.w > 0) f.push(p.w / st.w);
    if (p.h > 0 && st.h > 0) f.push(p.h / st.h);
    const fit = f.length ? Math.min(...f) : 1;
    st.fit = st.vector ? Math.min(ZOOM_MAX, fit) : Math.min(1, fit);
  };

  const layout = () => {
    const base = st.w || Math.max(0, pane().w);
    st.img.style.width = base * factor() + 'px';
  };

  // The scroll as a share (0..=1) of the scrollable range on each axis.
  const ratios = () => {
    const de = document.documentElement;
    const sx = de.scrollWidth - de.clientWidth, sy = de.scrollHeight - de.clientHeight;
    const r = (v, max) => (max > 0 ? Math.min(1, Math.max(0, v / max)) : 0);
    return { x: r(scrollX, sx), y: r(scrollY, sy) };
  };
  const scrollToRatios = (x, y) => {
    const de = document.documentElement;
    scrollTo(Math.max(0, de.scrollWidth - de.clientWidth) * x, Math.max(0, de.scrollHeight - de.clientHeight) * y);
  };

  const report = () => {
    clearTimeout(viewTimer);
    if (!ready()) return;
    const r = ratios();
    post({ kind: 'image-view', version: st.version, zoom: st.zoom, x_ratio: r.x, y_ratio: r.y });
  };
  // Scrolls are reported 150 ms after the last one, like viewer.js's `scroll`.
  const reportLater = () => { clearTimeout(viewTimer); viewTimer = setTimeout(report, 150); };

  // A new zoom (null = fit) keeping the image point under (ax, ay) in place;
  // the keys anchor at the middle of the viewport.
  const setZoom = (z, ax, ay) => {
    if (!ready()) return;
    const next = z == null ? null : clamp(z);
    if (next === st.zoom) return;
    const de = document.documentElement;
    const x = ax ?? de.clientWidth / 2, y = ay ?? de.clientHeight / 2;
    const a = st.img.getBoundingClientRect();
    const fx = a.width ? (x - a.left) / a.width : 0.5, fy = a.height ? (y - a.top) / a.height : 0.5;
    st.zoom = next;
    layout();
    const b = st.img.getBoundingClientRect();
    scrollBy(b.left + fx * b.width - x, b.top + fy * b.height - y);
    // A zoom is reported at once: a terminal switch right after it must not drop it.
    report();
  };

  const onWheel = (e) => {
    if (!ready() || !(e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    setZoom(factor() * (e.deltaY < 0 ? 1.1 : 1 / 1.1), e.clientX, e.clientY);
  };
  const onGestureStart = (e) => { if (ready()) { e.preventDefault(); gestureStart = factor(); } };
  const onGestureChange = (e) => { if (ready()) { e.preventDefault(); setZoom(gestureStart * e.scale, e.clientX, e.clientY); } };
  const onKey = (e) => {
    if (!ready() || !(e.ctrlKey || e.metaKey)) return;
    if (e.key === '+' || e.key === '=') { e.preventDefault(); setZoom(factor() * 1.25); }
    else if (e.key === '-') { e.preventDefault(); setZoom(factor() / 1.25); }
    else if (e.key === '0') { e.preventDefault(); setZoom(null); }
  };
  // D7: a left-drag on the image pans (an image has no text to select).
  const endPan = () => { drag = null; if (st) st.root.classList.remove('panning'); };
  const onDown = (e) => {
    if (e.button !== 0 || !ready() || !(e.target instanceof Node) || !st.root.contains(e.target)) return;
    drag = { x: e.clientX, y: e.clientY };
    st.root.classList.add('panning');
  };
  const onMove = (e) => {
    if (!drag) return;
    if (!(e.buttons & 1)) { endPan(); return; }
    scrollBy(drag.x - e.clientX, drag.y - e.clientY);
    drag = { x: e.clientX, y: e.clientY };
  };
  const onUp = () => { if (drag) endPan(); };
  const onScroll = () => { if (ready()) reportLater(); };
  const handlers = [
    ['wheel', onWheel, { passive: false }],
    ['gesturestart', onGestureStart, false],
    ['gesturechange', onGestureChange, false],
    ['keydown', onKey, false],
    ['mousedown', onDown, false],
    ['mousemove', onMove, false],
    ['mouseup', onUp, false],
    ['blur', endPan, false],
    ['scroll', onScroll, false],
  ];
  const bind = () => {
    if (bound) return;
    handlers.forEach(([t, f, o]) => addEventListener(t, f, o));
    bound = true;
  };
  const unbind = () => {
    if (!bound) return;
    handlers.forEach(([t, f, o]) => removeEventListener(t, f, o));
    bound = false;
  };

  // The pane was resized: a new fit, applied only while the zoom is fit
  // (or the image has no natural size, whose base is the pane width).
  const onResize = () => {
    if (!ready()) return;
    const before = st.fit;
    computeFit();
    if ((st.zoom == null && st.fit !== before) || !st.w) layout();
  };

  // Drops the shown image: its element (and with it the decoded bytes), the
  // pending report and a pan in progress.
  const dispose = () => {
    clearTimeout(viewTimer);
    endPan();
    if (!st) return;
    const s = st; st = null;
    s.img.onload = null; s.img.onerror = null;
    s.img.removeAttribute('src');
    s.root.remove();
    if (s.err) s.err.remove();
  };

  window.noribaImage = {
    /// opts: { version, mime, position, host, post: fn }. `position` null = a
    /// reload of the shown image (keep its zoom and scroll, swap once the new
    /// version decodes); a position = another document (a terminal switch or
    /// a restore), which never shows the previous image (spec §2.5).
    open(opts) {
      post = opts.post || post;
      // The host pushes the same version twice on Windows (spec R6).
      if (st && st.version === opts.version) return;
      const host = opts.host;
      const reload = !opts.position && !!st;
      let want;
      if (opts.position) {
        const p = opts.position;
        want = { zoom: p.zoom == null ? null : clamp(p.zoom), x: +p.x_ratio || 0, y: +p.y_ratio || 0 };
      } else if (reload && ready()) {
        const r = ratios();
        want = { zoom: st.zoom, x: r.x, y: r.y };
      } else {
        want = reload ? st.want : { zoom: null, x: 0, y: 0 };
      }
      const old = reload ? st : null;
      if (!reload) dispose();
      else { clearTimeout(viewTimer); endPan(); old.img.onload = null; old.img.onerror = null; }
      const root = document.createElement('div'); root.id = 'image';
      const img = document.createElement('img');
      img.alt = '';
      img.draggable = false;
      // Zero wide until it decodes: the fit is computed without it in the layout.
      img.style.width = '0px';
      root.append(img);
      const s = { version: opts.version, vector: opts.mime === 'image/svg+xml', root, img, err: null, w: 0, h: 0, zoom: want.zoom, fit: 1, want, loaded: false, failed: false };
      st = s;
      // A reload keeps the previous image on screen until the new one decodes.
      if (!reload) host.replaceChildren(root);
      img.onload = () => {
        if (st !== s) return;
        s.w = img.naturalWidth; s.h = img.naturalHeight;
        // The size first: the host keeps it for the image-view reports that follow.
        post({ kind: 'image-info', version: s.version, width: s.w, height: s.h });
        s.loaded = true;
        if (!root.isConnected) host.replaceChildren(root);
        computeFit();
        layout();
        scrollToRatios(want.x, want.y);
        report();
      };
      img.onerror = () => {
        if (st !== s) return;
        s.failed = true;
        const d = document.createElement('div'); d.id = 'image-error'; d.textContent = 'Cannot decode this image';
        s.err = d;
        host.replaceChildren(d);
        post({ kind: 'image-error', version: s.version });
      };
      bind();
      if (!ro) { ro = new ResizeObserver(onResize); ro.observe(document.documentElement); }
      img.src = opts.src || ('image/' + encodeURIComponent(String(opts.version)));
    },
    /// Leaves image mode (another kind of document was pushed): the image,
    /// the observer and the listeners go.
    close() {
      dispose();
      if (ro) { ro.disconnect(); ro = null; }
      unbind();
    },
    shown() { return !!st; },
  };
})();
