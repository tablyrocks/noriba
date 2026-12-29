// v0.5.8: PDF mode of the viewer shell (spec §3.2-3.5, §4.2-4.4). Loaded by
// viewer.js with import() the first time a PDF is shown. ES2020 syntax only:
// an old WebKit must be able to parse this file so the "unsupported" message
// can be reported when ./pdfjs/pdf.mjs fails to load.
const u = (rel) => new URL(rel, location.href).href;
const ZOOM_MIN = 0.25, ZOOM_MAX = 5, SIDE = 16;
let lib = null;
let st = null; // the open document, see open()
let post = () => {};
let posTimer = 0;
let resizeTimer = 0;
let gen = 0; // bumped by every open() and by close(): a stale open() gives up
let pending = null; // the version an open() is loading
// #31: the page and zoom the document on its way will open at, while none
// is shown: a reload that replaces that open takes them over.
let pendingPos = null;
// v0.5.14: a jump and the find / outline requests that reached the module
// while open() was loading their version, applied once it shows it.
let pendingJump = null; // { version, target }
let pendingReqs = [];   // [{ version, run }]
const MAX_MATCHES = 100, EXCERPT_CONTEXT = 40;
// pdf.js' TextLayer stops building spans past this many items (R3): a match
// beyond it cannot be selected, only scrolled to.
const MAX_TEXT_DIVS_TO_RENDER = 100000;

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

/// Builds the page's canvas, text and annotation layers. Resolves true once
/// its text layer is in the DOM for the current `p.gen` (false when the
/// document or the layers were replaced meanwhile). `force` builds a page
/// that is not near the viewport yet (a jump to it).
async function ensure(p, force) {
  if (!st || !(p.near || force)) return false;
  const s = st;
  // p.gen changes when the layers are thrown away (zoom, resize): an ensure()
  // that resumes after that must not add layers built for the old viewport.
  const g = p.gen;
  const live = () => st === s && p.gen === g;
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
    if (!live()) return false;
  }
  if (!p.text) {
    const tl = document.createElement('div'); tl.className = 'textLayer'; p.div.appendChild(tl); p.text = tl;
    // Kept on the page so every ensure() of it (a jump's too) waits for the
    // rendered layer, even one that did not start it.
    p.textDone = new lib.TextLayer({ textContentSource: p.page.streamTextContent(), container: tl, viewport }).render()
      .then(() => true, (e) => { console.warn('noriba: text layer p.' + p.index, e); return false; }); // the page keeps its canvas
  }
  const text = await p.textDone;
  if (!live()) return false;
  if (!p.annots) {
    const al = document.createElement('div'); al.className = 'annotationLayer'; p.div.appendChild(al); p.annots = al;
    // Kept on the page so every ensure() of it waits for the rendered layer,
    // even one that did not start it.
    p.annotsDone = (async () => {
      try {
        const annotations = await p.page.getAnnotations();
        if (!live()) return;
        const layer = new lib.AnnotationLayer({ div: al, page: p.page, viewport: viewport.clone({ dontFlip: true }), linkService,
          accessibilityManager: null, annotationCanvasMap: null, annotationEditorUIManager: null, structTreeLayer: null });
        await layer.render({ annotations, imageResourcesPath: u('pdfjs/images/'), renderForms: false, linkService,
          downloadManager: null, enableScripting: false, hasJSActions: false, fieldObjects: null });
        // A popup the PDF marks open was shown before the layer reached the
        // document, so the observer never saw it: place it now (it is pinned).
        if (live()) {
          for (const el of al.querySelectorAll('.popupAnnotation:not([hidden])')) { el.classList.add('noriba-pinned'); placePopup(s, el); }
        }
      } catch (e) { console.warn('noriba: annotation layer p.' + p.index, e); }
    })();
  }
  if (p.annotsDone) await p.annotsDone;
  return text && live();
}

/// The 1-based page a destination (a name or an explicit array) points at,
/// or null when it cannot be resolved.
async function destPage(s, dest) {
  try {
    const d = typeof dest === 'string' ? await s.doc.getDestination(dest) : dest;
    if (!Array.isArray(d) || d[0] == null) return null;
    // Some PDFs name the page by its index instead of a reference.
    const i = Number.isInteger(d[0]) ? d[0] : await s.doc.getPageIndex(d[0]);
    return i >= 0 && i < s.pages.length ? i + 1 : null;
  } catch (e) { return null; } // an unknown destination
}

const linkService = {
  eventBus: { dispatch() {}, on() {}, off() {}, _on() {}, _off() {} },
  externalLinkEnabled: false, externalLinkTarget: 0, externalLinkRel: 'noopener', isInPresentationMode: false,
  getDestinationHash: () => '#', getAnchorUrl: () => '#',
  // #169: an external link keeps its URL in a data attribute, not an href, so a
  // click never navigates the page; viewer.js posts it as a `pdf` link.
  addLinkAttributes(link, url) { if (typeof url === 'string') link.dataset.noribaUrl = url; },
  executeNamedAction() {}, executeSetOCGState() {},
  async goToDestination(dest) {
    if (!st || !st.doc) return;
    const s = st;
    const n = await destPage(s, dest);
    if (n && st === s) scrollToPage(n); // an unknown destination: stay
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
// below), when its layer renders it already open (ensure), and on resize.
// Hover popups take no pointer events (one under the pointer
// would hide itself on the trigger's pointerleave and flicker); pinned ones
// (`noriba-pinned`) keep them so their text stays selectable.
const POPUP_MAX_W = 360, POPUP_MARGIN = 8, POPUP_GAP = 4, POPUP_MIN_H = 24;

/// The viewer column's visible rect (widened to its pages when a zoom makes
/// them overflow it) clipped to the window viewport, in client coordinates.
function visibleArea(s) {
  const de = document.documentElement;
  const v = s.viewer.getBoundingClientRect();
  let right = v.right;
  for (const p of s.pages) right = Math.max(right, p.div.getBoundingClientRect().right);
  const left = Math.max(0, v.left);
  right = Math.min(de.clientWidth, right);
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
/// pinning: a click on a trigger or a popup, or an Enter with no modifier
/// on one, toggles pdf.js' pin, after which the popup is visible exactly
/// when it is pinned.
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
  const track = (e) => {
    if (st !== s) return;
    const t = e.target instanceof Element ? e.target.closest('.popupTriggerArea, .popupAnnotation') : null;
    if (!t) return;
    const els = t.classList.contains('popupAnnotation') ? [t] : popupsOf(s, t);
    for (const el of els) el.classList.toggle('noriba-pinned', !el.hidden);
  };
  s.viewer.addEventListener('click', track);
  // #33: pdf.js toggles the pin on an Enter with no modifier too. Its
  // Escape only unpins, which hides the popup: the observer drops the class.
  s.viewer.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.altKey && !e.shiftKey && !e.ctrlKey && !e.metaKey) track(e);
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
    if (p.text) { p.text.remove(); p.text = null; p.textDone = null; }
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
  pendingPos = null;
  pendingJump = null;
  pendingReqs = [];
  dispose();
}

/// The body while no PDF is shown and one loads (spec §4.2): the same words
/// as the host's `Loading`. `host.replaceChildren(root)` removes it.
function showLoading(host) {
  const d = document.createElement('div'); d.id = 'pdf-loading'; d.textContent = 'Loading…';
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
  // With nothing shown, a reload replaces an open that has not shown its
  // document yet (a switch drops the shown one first): keep what that open
  // carried (#31).
  const keep = reload ? (st ? currentPosition() : pendingPos) : null;
  const prevZoom = reload ? (st ? st.zoom : pendingPos && pendingPos.zoom) : null;
  // Another document: the shown one (another terminal's) goes now, so its
  // pages can neither stay under this terminal's header nor be quoted as
  // this terminal's file, and an error status is not hidden below them.
  if (!reload) dispose();
  if (!st) showLoading(host);
  const g = ++gen;
  pending = opts.version;
  pendingPos = st ? null : (opts.position || keep);
  // What waited for another version is for a document no longer coming.
  if (pendingJump && pendingJump.version !== opts.version) pendingJump = null;
  pendingReqs = pendingReqs.filter((r) => r.version === opts.version);
  const done = () => { if (g === gen) pending = null; };
  // A failure with nothing shown leaves the body empty, so the host's
  // status line (after #doc) is what the user sees.
  const failed = () => { pendingPos = null; if (!st) host.replaceChildren(); };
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
  // #32: set once the bytes are here, so a TypeError after that is
  // `getDocument`'s own and not the fetch's.
  let fetched = false;
  try {
    const r = await fetch(u('pdf/' + opts.version));
    if (!r.ok) { done(); return; } // a version no longer declared: wait for the next push
    const data = new Uint8Array(await r.arrayBuffer());
    if (g !== gen) return;
    fetched = true;
    task = lib.getDocument({ data, cMapUrl: u('pdfjs/cmaps/'), cMapPacked: true, standardFontDataUrl: u('pdfjs/standard_fonts/'),
      wasmUrl: u('pdfjs/wasm/'), iccUrl: u('pdfjs/iccs/'), enableScripting: false, isEvalSupported: false });
    doc = await task.promise;
  } catch (e) {
    if (task) task.destroy().catch(() => {});
    if (g !== gen) return;
    done();
    if (e instanceof TypeError && !fetched) return; // the fetch itself failed (macOS refuse): stale version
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
      pages.push({ index: i, page, base: page.getViewport({ scale: 1 }), div, canvas: null, render: null, text: null, textDone: null, annots: null, annotsDone: null, near: false, gen: 0 });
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
  pendingPos = null;
  // Opened: now replace the old document (a reload's) or the placeholder.
  dispose();
  const root = document.createElement('div'); root.id = 'pdf-root';
  const viewer = document.createElement('div'); viewer.className = 'pdfViewer';
  for (const p of pages) viewer.appendChild(p.div);
  root.append(viewer);
  host.replaceChildren(root);
  // A reload keeps the page's zoom; another document takes its own (null =
  // fit-width), never the previous document's.
  const z = reload ? prevZoom : opts.position.zoom;
  const s = { version: opts.version, task, doc, pages, zoom: z == null ? null : Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z)), fit: 1, root, viewer, io: null, ro: null, mo: null, textIndex: [] };
  st = s;
  computeFit(); layout(); observe(); watchPopups(s);
  s.ro = new ResizeObserver(() => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => {
      if (st !== s) return;
      const pos = currentPosition(); const before = s.fit; computeFit();
      if (s.zoom == null && s.fit !== before) { rerenderAll(); observe(); restore(pos); } else {
        // Page sizes are unchanged, so the current scroll is still valid.
        // Restoring would hurt: `currentPosition` cannot represent a scroll
        // inside the top margin above page 1, so a centred match there would
        // snap to the page top.
        layout(); observe();
      }
      placeShownPopups(s);
    }, 100);
  });
  s.ro.observe(viewer);
  restore(opts.position || keep);
  // A jump that arrived while this version loaded wins over the restore.
  const j = pendingJump; pendingJump = null;
  if (j && j.version === s.version) applyJump(s, j.target);
  reportPosition();
  post({ kind: 'pdf-info', version: s.version, pages: pages.length });
  const q = pendingReqs; pendingReqs = [];
  for (const r of q) if (r.version === s.version) r.run();
}

/// v0.5.14 (spec §3.3): jump to a page (its top at the viewport's top, D12)
/// or to a find match (selected in the text layer and centred). Before the
/// version handed to open() is shown the jump waits for it.
export function jumpTo(target) {
  if (!target) return;
  if (pending !== null) { pendingJump = { version: pending, target }; return; }
  if (st) applyJump(st, target);
}

function applyJump(s, target) {
  if (target.kind === 'page') { scrollToPage(target.page); reportPosition(); return; }
  if (target.kind === 'pdf-match') selectMatch(s, target).catch(() => {});
}

async function selectMatch(s, t) {
  scrollToPage(t.page);
  reportPosition();
  const p = s.pages[t.page - 1];
  if (!p) return;
  const text = await pageText(s, t.page - 1);
  if (!text || st !== s || !(await ensure(p, true)) || st !== s || !p.text) return;
  // The n-th DOM span is the n-th item with a non-empty `str` (pdf.js'
  // `hasText`); none past the TextLayer's own cap (R3).
  if (t.end.item >= MAX_TEXT_DIVS_TO_RENDER) return;
  const spans = p.text.querySelectorAll('span:not(.markedContent)');
  const at = (pos) => {
    const el = spans[text.spanOf[pos.item]];
    const node = el && el.firstChild;
    return node && node.nodeType === 3 && pos.offset <= node.data.length ? [node, pos.offset] : null;
  };
  const a = at(t.start), b = at(t.end);
  if (!a || !b) return;
  const r = document.createRange();
  r.setStart(a[0], a[1]); r.setEnd(b[0], b[1]);
  const sel = getSelection();
  sel.removeAllRanges(); sel.addRange(r);
  if (window.noribaNav) window.noribaNav.centerRect(r.getBoundingClientRect());
  reportPosition();
}

/// Page `i`'s folded text (spec §2.5), built once per version from the
/// page's text content stream (not from the DOM, so a page without a text
/// layer is searched too): `chars` are folded code points (lowercase,
/// whitespace runs to one space, a space after an item with `hasEOL`),
/// `map[k]` is the origin of `chars[k]` as [item, offset, length],
/// `spanOf[item]` the item's DOM span index (-1 for an empty `str`, which
/// gets no span).
function pageText(s, i) {
  if (!s.textIndex[i]) {
    // Read `streamTextContent()` with a reader, as pdf.js's TextLayer does:
    // `getTextContent()` iterates the stream with `for await`, and WebKit
    // (macOS 26) has no `ReadableStream.prototype[Symbol.asyncIterator]`.
    // Started inside a promise so a throw still ends in the `null` handler.
    s.textIndex[i] = Promise.resolve().then(() => {
      const reader = s.pages[i].page.streamTextContent().getReader();
      const items = [];
      const readAll = () => reader.read().then(({ value, done }) => {
        if (done) return { items };
        items.push(...value.items);
        return readAll();
      });
      return readAll();
    }).then((content) => {
      const chars = [], map = [], spanOf = [];
      let space = false, spans = 0;
      const push = (ch, item, offset, len) => {
        if (/\s/.test(ch)) { if (!space) { space = true; chars.push(' '); map.push([item, offset, len]); } return; }
        space = false;
        for (const l of ch.toLowerCase()) { chars.push(l); map.push([item, offset, len]); }
      };
      content.items.forEach((it, item) => {
        const str = typeof it.str === 'string' ? it.str : '';
        spanOf.push(str !== '' ? spans++ : -1);
        for (let o = 0; o < str.length;) {
          const ch = String.fromCodePoint(str.codePointAt(o));
          push(ch, item, o, ch.length);
          o += ch.length;
        }
        if (it.hasEOL) push(' ', item, str.length, 0);
      });
      // Each UTF-16 unit of `text` to its code point index, for indexOf().
      const cp = [];
      chars.forEach((c, k) => { for (let j = 0; j < c.length; j++) cp.push(k); });
      return { chars, map, spanOf, text: chars.join(''), cp };
    }, () => null);
  }
  return s.textIndex[i];
}

/// Fold like the host's `find::fold` (lowercase, whitespace runs to one space).
const fold = (q) => q.toLowerCase().replace(/\s+/g, ' ');

/// v0.5.14 (spec §2.5): every match of `query` in document order (none
/// across pages), at most MAX_MATCHES, answered with `find-result`. A
/// document replaced meanwhile gets no answer (the host's deadline does).
export async function find(req, version, query) {
  if (pending === version) { pendingReqs.push({ version, run: () => find(req, version, query) }); return; }
  if (!st || st.version !== version) return;
  const s = st;
  const want = fold(String(query).trim());
  const len = Array.from(want).length;
  const matches = [];
  let truncated = false;
  for (let i = 0; want && i < s.pages.length && !truncated; i++) {
    const t = await pageText(s, i);
    if (st !== s) return;
    if (!t) continue;
    for (let at = t.text.indexOf(want); at >= 0; at = t.text.indexOf(want, at + want.length)) {
      if (matches.length === MAX_MATCHES) { truncated = true; break; }
      const a = t.cp[at], z = a + len - 1;
      const lo = Math.max(0, a - EXCERPT_CONTEXT), hi = Math.min(t.chars.length, z + 1 + EXCERPT_CONTEXT);
      const excerpt = (lo > 0 ? '…' : '') + t.chars.slice(lo, hi).join('') + (hi < t.chars.length ? '…' : '');
      matches.push({ page: i + 1, excerpt, start: { item: t.map[a][0], offset: t.map[a][1] }, end: { item: t.map[z][0], offset: t.map[z][1] + t.map[z][2] } });
    }
  }
  post({ kind: 'find-result', req, version, matches, truncated });
}

/// v0.5.14 (spec §2.6): the bookmarks, depth first, each with the page its
/// destination resolves to (null when it does not), as `outline-result`.
export async function outline(req, version) {
  if (pending === version) { pendingReqs.push({ version, run: () => outline(req, version) }); return; }
  if (!st || st.version !== version) return;
  const s = st;
  let tree = null;
  try { tree = await s.doc.getOutline(); } catch (e) { tree = null; } // unreadable bookmarks: none
  if (st !== s) return;
  const items = [];
  const walk = async (nodes, level) => {
    for (const n of nodes || []) {
      if (st !== s) return;
      const page = await destPage(s, n.dest);
      items.push({ level: Math.min(255, level), title: String(n.title || ''), page });
      await walk(n.items, level + 1);
    }
  };
  await walk(tree, 1);
  if (st !== s) return;
  post({ kind: 'outline-result', req, version, items });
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
