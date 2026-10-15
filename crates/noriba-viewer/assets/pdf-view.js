// v0.5.8: PDF mode of the viewer shell (spec §3.2-3.5, §4.2-4.4). Loaded by
// viewer.js with import() the first time a PDF is shown. ES2020 syntax only:
// an old WebKit must be able to parse this file so the "unsupported" message
// can be reported when ./pdfjs/pdf.mjs fails to load.
const u = (rel) => new URL(rel, location.href).href;
const ZOOM_MIN = 0.25, ZOOM_MAX = 5, SIDE = 16;
let lib = null;
let st = null; // the open document, see open()
let post = () => {};
let panelOpen = false;
let posTimer = 0;
let resizeTimer = 0;
let gen = 0; // bumped by every open() and by close(): a stale open() gives up
let pending = null; // the version an open() is loading

function zoomFactor() { return st.zoom == null ? st.fit : st.zoom; }

function computeFit() {
  const w = st.viewer.clientWidth - SIDE;
  const base = st.pages[0] && st.pages[0].base.width;
  st.fit = base && w > 0 ? Math.max(ZOOM_MIN, w / base) : 1;
}

function layout() {
  const z = zoomFactor();
  st.viewer.style.setProperty('--scale-factor', String(z));
  for (const p of st.pages) {
    p.div.style.setProperty('--scale-factor', String(z));
    p.div.style.width = Math.floor(p.base.width * z) + 'px';
    p.div.style.height = Math.floor(p.base.height * z) + 'px';
  }
}

export function currentPosition() {
  if (!st || !st.pages.length) return null;
  const top = scrollY;
  let i = st.pages.findIndex((p) => p.div.offsetTop + p.div.offsetHeight > top);
  if (i < 0) i = st.pages.length - 1;
  const p = st.pages[i];
  const h = p.div.offsetHeight || 1;
  return { page: i + 1, pages: st.pages.length, y_ratio: Math.min(1, Math.max(0, (top - p.div.offsetTop) / h)), zoom: st.zoom };
}

function restore(pos) {
  if (!pos || !st.pages.length) return;
  const i = Math.min(st.pages.length, Math.max(1, pos.page | 0)) - 1;
  const p = st.pages[i];
  scrollTo(0, p.div.offsetTop + (pos.y_ratio || 0) * p.div.offsetHeight);
}

function reportPosition() {
  clearTimeout(posTimer);
  posTimer = setTimeout(() => {
    const pos = currentPosition();
    if (pos && st) post({ kind: 'pdf-position', version: st.version, ...pos });
  }, 150);
}

function releaseCanvas(p) {
  if (p.render) { p.render.cancel(); p.render = null; }
  if (p.canvas) { p.canvas.remove(); p.canvas = null; }
}

async function ensure(p) {
  if (!st || !p.near) return;
  const s = st;
  // p.gen changes when the layers are thrown away (zoom, resize): an ensure()
  // that resumes after that must not add layers built for the old viewport.
  const g = p.gen;
  const viewport = p.page.getViewport({ scale: zoomFactor() });
  if (!p.canvas && !p.render) {
    const dpr = window.devicePixelRatio || 1;
    const canvas = document.createElement('canvas');
    canvas.width = Math.floor(viewport.width * dpr);
    canvas.height = Math.floor(viewport.height * dpr);
    canvas.style.width = Math.floor(viewport.width) + 'px';
    canvas.style.height = Math.floor(viewport.height) + 'px';
    p.div.prepend(canvas);
    p.canvas = canvas;
    const task = p.page.render({ canvasContext: canvas.getContext('2d'), viewport, transform: dpr !== 1 ? [dpr, 0, 0, dpr, 0, 0] : null });
    p.render = task;
    try { await task.promise; } catch (e) { /* cancelled */ } finally { if (p.render === task) p.render = null; }
    if (st !== s || p.gen !== g) return;
  }
  if (!p.text) {
    const tl = document.createElement('div'); tl.className = 'textLayer'; p.div.appendChild(tl); p.text = tl;
    try { await new lib.TextLayer({ textContentSource: p.page.streamTextContent(), container: tl, viewport }).render(); }
    catch (e) { console.warn('noriba: text layer p.' + p.index, e); } // the page keeps its canvas
    if (st !== s || p.gen !== g) return;
  }
  if (!p.annots) {
    const al = document.createElement('div'); al.className = 'annotationLayer'; p.div.appendChild(al); p.annots = al;
    // Kept on the page so a caller that needs the rendered layer (the panel
    // click) can wait for it even when another ensure() started it.
    p.annotsDone = (async () => {
      try {
        const annotations = await p.page.getAnnotations();
        if (st !== s || p.gen !== g) return;
        const layer = new lib.AnnotationLayer({ div: al, page: p.page, viewport: viewport.clone({ dontFlip: true }), linkService,
          accessibilityManager: null, annotationCanvasMap: null, annotationEditorUIManager: null, structTreeLayer: null });
        await layer.render({ annotations, imageResourcesPath: u('pdfjs/images/'), renderForms: false, linkService,
          downloadManager: null, enableScripting: false, hasJSActions: false, fieldObjects: null });
        // A popup the PDF marks open was shown before the layer reached the
        // document, so the observer never saw it: place it now (it is pinned).
        if (st === s && p.gen === g) {
          for (const el of al.querySelectorAll('.popupAnnotation:not([hidden])')) { el.classList.add('noriba-pinned'); placePopup(s, el); }
        }
      } catch (e) { console.warn('noriba: annotation layer p.' + p.index, e); }
    })();
  }
  if (p.annotsDone) await p.annotsDone;
}

const linkService = {
  eventBus: { dispatch() {}, on() {}, off() {}, _on() {}, _off() {} },
  externalLinkEnabled: false, externalLinkTarget: 0, externalLinkRel: 'noopener', isInPresentationMode: false,
  getDestinationHash: () => '#', getAnchorUrl: () => '#', addLinkAttributes: () => {},
  executeNamedAction() {}, executeSetOCGState() {},
  async goToDestination(dest) {
    if (!st || !st.doc) return;
    try {
      const d = typeof dest === 'string' ? await st.doc.getDestination(dest) : dest;
      if (d && d[0]) { const i = await st.doc.getPageIndex(d[0]); scrollToPage(i + 1); }
    } catch (e) { /* unknown destination: stay */ }
  },
  goToPage(n) { scrollToPage(n); },
  async getAttachmentContent() { return null; },
};

// Annotation popups. pdf.js shows one by clearing its `hidden` attribute
// (pointerenter / click on the trigger, or while rendering a popup the PDF
// marks open), right of the annotation at its top, at a position it
// computes once and never checks against what is visible. noriba places a
// popup inside the visible viewer area, never over its annotation, with its
// size capped independent of the zoom: whenever it is shown (the observer
// below), when its layer renders it already open (ensure), and on resize /
// panel toggles. Hover popups take no pointer events (one under the pointer
// would hide itself on the trigger's pointerleave and flicker); pinned ones
// (`noriba-pinned`) keep them so their text stays selectable.
const POPUP_MAX_W = 360, POPUP_MARGIN = 8, POPUP_GAP = 4, POPUP_MIN_H = 24;

/// The viewer column's visible rect (widened to its pages when a zoom makes
/// them overflow it) clipped to the window viewport and kept left of the
/// open annotation panel, in client coordinates.
function visibleArea(s) {
  const de = document.documentElement;
  const v = s.viewer.getBoundingClientRect();
  let right = v.right;
  for (const p of s.pages) right = Math.max(right, p.div.getBoundingClientRect().right);
  const left = Math.max(0, v.left);
  right = Math.min(de.clientWidth, right);
  if (!s.panel.hidden) {
    const pr = s.panel.getBoundingClientRect();
    if (pr.left > left) right = Math.min(right, pr.left);
  }
  return { left, top: Math.max(0, v.top), right, bottom: Math.min(de.clientHeight, v.bottom) };
}

/// The union of the client rects of the annotations a popup belongs to
/// (`aria-controls` names their ids), or null.
function popupAnchor(el) {
  let box = null;
  for (const id of (el.getAttribute('aria-controls') || '').split(',')) {
    const t = id && document.getElementById(id);
    if (!t) continue;
    const r = t.getBoundingClientRect();
    box = box ? { left: Math.min(box.left, r.left), right: Math.max(box.right, r.right), top: Math.min(box.top, r.top), bottom: Math.max(box.bottom, r.bottom) }
      : { left: r.left, right: r.right, top: r.top, bottom: r.bottom };
  }
  return box;
}

function placePopup(s, el) {
  const d = el.dataset, style = el.style;
  // Start from pdf.js' own position each time: it sets it once (again only
  // after it reset it), so what is in the style is either ours or new.
  if (style.left !== d.noribaLeft) d.pdfjsLeft = style.left;
  if (style.top !== d.noribaTop) d.pdfjsTop = style.top;
  style.left = d.pdfjsLeft || '';
  style.top = d.pdfjsTop || '';
  const a = visibleArea(s), M = POPUP_MARGIN;
  style.maxWidth = Math.max(0, Math.min(POPUP_MAX_W, a.right - a.left - 2 * M)) + 'px';
  // A tall note (large zoom) scrolls inside the popup instead of running
  // past the bottom (`.popup` is border-box with overflow auto).
  const box = el.querySelector('.popup');
  if (box) box.style.maxHeight = Math.max(POPUP_MIN_H, a.bottom - a.top - 2 * M) + 'px';
  let r = el.getBoundingClientRect();
  const an = popupAnchor(el);
  const minX = a.left + M, maxX = a.right - M - r.width;
  let x = r.left, y = r.top;
  let beside = true;
  if (x > maxX) {
    // No room on the right: left of the annotation, with pdf.js' gap.
    const gap = an ? Math.max(0, r.left - an.right) : 0;
    const lx = an ? an.left - gap - r.width : -Infinity;
    if (lx >= minX || !an) x = lx >= minX ? lx : maxX;
    else beside = false;
  }
  if (beside) {
    if (x < minX) x = minX;
    if (y > a.bottom - M - r.height) y = a.bottom - M - r.height;
    if (y < a.top + M) y = a.top + M;
  } else {
    // No room on either side: below the annotation, else above it (the
    // side with more room when neither fits, the popup shortened to it);
    // never over it.
    const below = a.bottom - M - (an.bottom + POPUP_GAP), above = an.top - POPUP_GAP - (a.top + M);
    const under = r.height <= below || (r.height > above && below >= above);
    const room = under ? below : above;
    if (r.height > room && box) {
      box.style.maxHeight = Math.max(POPUP_MIN_H, room) + 'px';
      r = el.getBoundingClientRect();
    }
    x = Math.max(minX, Math.min(an.left, a.right - M - r.width));
    y = under ? an.bottom + POPUP_GAP : an.top - POPUP_GAP - r.height;
  }
  const cs = getComputedStyle(el);
  if (x !== r.left) style.left = (parseFloat(cs.left) + x - r.left) + 'px';
  if (y !== r.top) style.top = (parseFloat(cs.top) + y - r.top) + 'px';
  d.noribaLeft = style.left;
  d.noribaTop = style.top;
}

function placeShownPopups(s) {
  for (const el of s.viewer.querySelectorAll('.popupAnnotation:not([hidden])')) placePopup(s, el);
}

/// The popups whose `aria-controls` names `trigger`.
function popupsOf(s, trigger) {
  const out = [];
  for (const el of s.viewer.querySelectorAll('.popupAnnotation')) {
    if ((el.getAttribute('aria-controls') || '').split(',').includes(trigger.id)) out.push(el);
  }
  return out;
}

/// Re-places a popup in the same task pdf.js shows it (the observer runs as
/// a microtask), so it is never painted at pdf.js' position first. Tracks
/// pinning: a click on a trigger or a popup toggles pdf.js' pin, after
/// which the popup is visible exactly when it is pinned.
function watchPopups(s) {
  s.mo = new MutationObserver((records) => {
    if (st !== s) return;
    for (const m of records) {
      const el = m.target;
      if (!el.classList.contains('popupAnnotation')) continue;
      if (el.hidden) el.classList.remove('noriba-pinned'); else placePopup(s, el);
    }
  });
  s.mo.observe(s.viewer, { subtree: true, attributes: true, attributeFilter: ['hidden'] });
  s.viewer.addEventListener('click', (e) => {
    if (st !== s) return;
    const t = e.target instanceof Element ? e.target.closest('.popupTriggerArea, .popupAnnotation') : null;
    if (!t) return;
    const els = t.classList.contains('popupAnnotation') ? [t] : popupsOf(s, t);
    for (const el of els) el.classList.toggle('noriba-pinned', !el.hidden);
  });
}

function scrollToPage(n) {
  const p = st && st.pages[Math.min(st.pages.length, Math.max(1, n)) - 1];
  if (p) scrollTo(0, p.div.offsetTop);
}

function observe() {
  if (st.io) st.io.disconnect();
  const s = st;
  s.io = new IntersectionObserver((entries) => {
    if (st !== s) return;
    for (const e of entries) {
      const p = s.pages[+e.target.dataset.page - 1];
      if (!p) continue;
      p.near = e.isIntersecting;
      if (p.near) ensure(p); else releaseCanvas(p);
    }
  }, { rootMargin: innerHeight + 'px 0px' });
  for (const p of s.pages) s.io.observe(p.div);
}

function rerenderAll() {
  for (const p of st.pages) {
    p.gen++;
    releaseCanvas(p);
    if (p.text) { p.text.remove(); p.text = null; }
    if (p.annots) { p.annots.remove(); p.annots = null; p.annotsDone = null; }
  }
  layout();
  for (const p of st.pages) if (p.near) ensure(p);
}

function setZoom(z, keep) {
  if (!st) return;
  const pos = keep || currentPosition();
  st.zoom = z == null ? null : Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z));
  rerenderAll();
  restore(pos);
  reportPosition();
}

async function collectAnnotations(s) {
  const list = [];
  for (const p of s.pages) {
    let annots = [];
    try { annots = await p.page.getAnnotations(); } catch (e) { continue; }
    if (st !== s) return list;
    for (const a of annots) {
      if (a.annotationType === lib.AnnotationType.POPUP || a.noHTML || a.hidden) continue;
      if (a.subtype === 'Link' || a.subtype === 'Widget') continue;
      list.push({ page: p.index, id: a.id, subtype: a.subtype, author: (a.titleObj && a.titleObj.str) || '', body: (a.contentsObj && a.contentsObj.str) || '', y: a.rect ? -a.rect[3] : 0 });
    }
  }
  list.sort((a, b) => a.page - b.page || a.y - b.y);
  return list;
}

function renderPanel() {
  const panel = st.panel;
  panel.innerHTML = '';
  for (const a of st.annotations) {
    const item = document.createElement('div'); item.className = 'annot'; item.dataset.page = String(a.page); item.dataset.id = a.id;
    const head = document.createElement('div'); head.className = 'annot-head';
    head.textContent = 'p.' + a.page + ' · ' + a.subtype + (a.author ? ' · ' + a.author : '');
    const body = document.createElement('div'); body.className = 'annot-body'; body.textContent = a.body || '(本文なし)';
    item.append(head, body);
    head.addEventListener('click', async () => {
      const s = st;
      if (!s) return;
      scrollToPage(a.page);
      const pg = s.pages[a.page - 1];
      if (!pg) return;
      // The observer reports the page as near only later: build its layers
      // now so a page far from the old position can flash its annotation.
      pg.near = true;
      await ensure(pg);
      if (st !== s) return;
      const el = pg.annots && pg.annots.querySelector('[data-annotation-id="' + CSS.escape(a.id) + '"]');
      if (el) { el.classList.add('flash'); setTimeout(() => el.classList.remove('flash'), 1000); }
    });
    panel.appendChild(item);
  }
  panel.hidden = !panelOpen;
  st.root.classList.toggle('panel-open', panelOpen);
}

export function setPanel(open) {
  panelOpen = !!open;
  if (!st) return;
  st.panel.hidden = !panelOpen;
  st.root.classList.toggle('panel-open', panelOpen);
  const pos = currentPosition();
  computeFit();
  if (st.zoom == null) rerenderAll(); else layout();
  restore(pos);
  placeShownPopups(st);
}

export function pageOf(node) {
  for (let n = node && node.nodeType === 1 ? node : node && node.parentElement; n; n = n.parentElement) {
    if (n.dataset && n.dataset.page) return +n.dataset.page;
  }
  return 0;
}

function dispose() {
  if (!st) return;
  const s = st; st = null;
  clearTimeout(posTimer); clearTimeout(resizeTimer);
  if (s.io) s.io.disconnect();
  if (s.ro) s.ro.disconnect();
  if (s.mo) s.mo.disconnect();
  for (const p of s.pages) releaseCanvas(p);
  if (s.task) s.task.destroy().catch(() => {});
  if (s.root) s.root.remove();
}

/// Leaves PDF mode (a Markdown or empty document was pushed): an open() in
/// flight gives up and the shown document is destroyed.
export function close() {
  gen++;
  pending = null;
  dispose();
}

/// The body while no PDF is shown and one loads (spec §4.2): the same words
/// as the host's `Loading`. `host.replaceChildren(root)` removes it.
function showLoading(host) {
  const d = document.createElement('div'); d.id = 'pdf-loading'; d.textContent = '読み込み中…';
  host.replaceChildren(d);
}

/// opts: { version, position, host, post: fn }. `position` null = a reload
/// of the shown document (keep its page and zoom, swap only once the new
/// version opens, spec §3.5); a position = another document (a terminal
/// switch or a restore), which never shows the previous one's pages.
export async function open(opts) {
  post = opts.post || post;
  // The host pushes the same version twice on Windows (spec R6).
  if (st && st.version === opts.version) {
    // Back to the shown version: a newer load in flight is superseded and
    // must not replace it when it finishes.
    if (pending !== null) { gen++; pending = null; }
    return;
  }
  if (pending === opts.version) return;
  const host = opts.host;
  const reload = !opts.position;
  // Read the position before anything replaces the document (spec §3.5).
  const keep = st && reload ? currentPosition() : null;
  const prevZoom = st && reload ? st.zoom : null;
  // Another document: the shown one (another terminal's) goes now, so its
  // pages can neither stay under this terminal's header nor be quoted as
  // this terminal's file, and an error status is not hidden below them.
  if (!reload) dispose();
  if (!st) showLoading(host);
  const g = ++gen;
  pending = opts.version;
  const done = () => { if (g === gen) pending = null; };
  // A failure with nothing shown leaves the body empty, so the host's
  // status line (after #doc) is what the user sees.
  const failed = () => { if (!st) host.replaceChildren(); };
  if (!lib) {
    let m = null;
    try { m = await import('./pdfjs/pdf.mjs'); }
    catch (e) {
      if (g !== gen) return;
      done(); failed();
      post({ kind: 'pdf-error', version: opts.version, error: 'unsupported', message: String(e && e.message || e) });
      return;
    }
    m.GlobalWorkerOptions.workerSrc = u('pdfjs/pdf.worker.mjs');
    lib = m;
  }
  if (g !== gen) return;
  let task = null, doc = null;
  try {
    const r = await fetch(u('pdf/' + opts.version));
    if (!r.ok) { done(); return; } // a version no longer declared: wait for the next push
    const data = new Uint8Array(await r.arrayBuffer());
    if (g !== gen) return;
    task = lib.getDocument({ data, cMapUrl: u('pdfjs/cmaps/'), cMapPacked: true, standardFontDataUrl: u('pdfjs/standard_fonts/'),
      wasmUrl: u('pdfjs/wasm/'), iccUrl: u('pdfjs/iccs/'), enableScripting: false, isEvalSupported: false });
    doc = await task.promise;
  } catch (e) {
    if (task) task.destroy().catch(() => {});
    if (g !== gen) return;
    done();
    if (e instanceof TypeError && !task) return; // the fetch itself failed (macOS refuse): stale version
    failed();
    post({ kind: 'pdf-error', version: opts.version, error: 'open', message: String(e && e.message || e) });
    return; // on a reload the previous document stays on screen (spec §3.5)
  }
  if (g !== gen) { task.destroy().catch(() => {}); return; }
  const pages = [];
  try {
    for (let i = 1; i <= doc.numPages; i++) {
      const page = await doc.getPage(i);
      if (g !== gen) { task.destroy().catch(() => {}); return; }
      const div = document.createElement('div'); div.className = 'page'; div.dataset.page = String(i);
      pages.push({ index: i, page, base: page.getViewport({ scale: 1 }), div, canvas: null, render: null, text: null, annots: null, annotsDone: null, near: false, gen: 0 });
    }
  } catch (e) {
    task.destroy().catch(() => {});
    if (g !== gen) return;
    done();
    failed();
    post({ kind: 'pdf-error', version: opts.version, error: 'open', message: String(e && e.message || e) });
    return;
  }
  done();
  // Opened: now replace the old document (a reload's) or the placeholder.
  dispose();
  const root = document.createElement('div'); root.id = 'pdf-root';
  const viewer = document.createElement('div'); viewer.className = 'pdfViewer';
  const panel = document.createElement('div'); panel.id = 'pdf-annots'; panel.hidden = true;
  for (const p of pages) viewer.appendChild(p.div);
  root.append(viewer, panel);
  host.replaceChildren(root);
  // A reload keeps the page's zoom; another document takes its own (null =
  // fit-width), never the previous document's.
  const z = reload ? prevZoom : opts.position.zoom;
  const s = { version: opts.version, task, doc, pages, zoom: z == null ? null : Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z)), fit: 1, root, viewer, panel, io: null, ro: null, mo: null, annotations: [] };
  st = s;
  computeFit(); layout(); observe(); watchPopups(s);
  s.ro = new ResizeObserver(() => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => { if (st !== s) return; const pos = currentPosition(); const before = s.fit; computeFit(); if (s.zoom == null && s.fit !== before) rerenderAll(); else layout(); observe(); restore(pos); placeShownPopups(s); }, 100);
  });
  s.ro.observe(viewer);
  restore(opts.position || keep);
  reportPosition();
  s.annotations = await collectAnnotations(s);
  if (st !== s) return;
  renderPanel();
  post({ kind: 'pdf-info', version: s.version, pages: pages.length, annotations: s.annotations.length });
}

addEventListener('scroll', () => { if (st) reportPosition(); });
addEventListener('wheel', (e) => {
  if (!st || !(e.ctrlKey || e.metaKey)) return;
  e.preventDefault();
  setZoom(zoomFactor() * (e.deltaY < 0 ? 1.1 : 1 / 1.1));
}, { passive: false });
let gestureStart = 1;
addEventListener('gesturestart', (e) => { if (st) { e.preventDefault(); gestureStart = zoomFactor(); } });
addEventListener('gesturechange', (e) => { if (st) { e.preventDefault(); setZoom(gestureStart * e.scale); } });
addEventListener('keydown', (e) => {
  if (!st || !(e.ctrlKey || e.metaKey)) return;
  if (e.key === '+' || e.key === '=') { e.preventDefault(); setZoom(zoomFactor() * 1.25); }
  else if (e.key === '-') { e.preventDefault(); setZoom(zoomFactor() / 1.25); }
  else if (e.key === '0') { e.preventDefault(); setZoom(null); }
});
