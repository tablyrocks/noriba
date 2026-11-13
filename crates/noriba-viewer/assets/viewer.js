(() => {
  const post = (m) => {
    const s = JSON.stringify(m);
    if (window.chrome && chrome.webview) chrome.webview.postMessage(s);
    else if (window.webkit && webkit.messageHandlers && webkit.messageHandlers.noriba) webkit.messageHandlers.noriba.postMessage(s);
  };
  let mode = 'preview';
  // The document version the host pushed (null while a document loads):
  // echoed in scroll messages so a late one cannot land on another document.
  let docVersion = null;
  const $ = (id) => document.getElementById(id);
  let pdf = null;         // the pdf-view module once imported
  let pdfImport = null;   // the import in flight
  let pdfReq = 0;         // bumped by every setDocument: a PDF push superseded while importing gives up
  const isPdf = () => !!(pdf && document.getElementById('pdf-root'));
  const inCode = () => !!document.getElementById('code');
  // v0.5.26: an image (or its decode notice) is shown; it has no text or lines.
  // v0.5.34: a standalone Mermaid diagram also uses image-view.
  const inImage = () => docKind === 'image' || docKind === 'mermaid';
  let docKind = null;     // the pushed document's kind ('pdf', 'code', 'image', 'mermaid' or Markdown)
  let mermaidReady = null;
  const isDarkTheme = () => {
    const bg = getComputedStyle(document.documentElement).getPropertyValue('--bg').trim();
    if (!bg) return true;
    if (bg.startsWith('#')) {
      const hex = bg.slice(1);
      const r = parseInt(hex.length === 3 ? hex[0] + hex[0] : hex.slice(0, 2), 16) || 0;
      const g = parseInt(hex.length === 3 ? hex[1] + hex[1] : hex.slice(2, 4), 16) || 0;
      const b = parseInt(hex.length === 3 ? hex[2] + hex[2] : hex.slice(4, 6), 16) || 0;
      return (0.2126 * r + 0.7152 * g + 0.0722 * b) < 128;
    }
    const m = bg.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/);
    if (m) {
      const r = +m[1], g = +m[2], b = +m[3];
      return (0.2126 * r + 0.7152 * g + 0.0722 * b) < 128;
    }
    return true;
  };
  const ensureMermaid = () => {
    if (window.mermaid) return Promise.resolve(window.mermaid);
    if (mermaidReady) return mermaidReady;
    mermaidReady = new Promise((resolve, reject) => {
      const s = document.createElement('script');
      s.src = 'mermaid.min.js';
      s.onload = () => {
        try {
          window.mermaid.initialize({
            startOnLoad: false,
            securityLevel: 'strict',
            theme: isDarkTheme() ? 'dark' : 'default',
          });
          resolve(window.mermaid);
        } catch (e) {
          reject(e);
        }
      };
      s.onerror = (e) => reject(new Error('Failed to load mermaid.min.js: ' + (e && e.message || e)));
      document.head.appendChild(s);
    });
    return mermaidReady;
  };
  // v0.5.14: PDF-bound jumps and requests wait here (with their version)
  // until the module is imported and shows that version (spec §3.1).
  let pendingPdfJump = null;
  let pendingPdfFind = [];
  let pendingPdfOutline = [];
  let pdfOpened = null;   // the version the module was last opened with
  const flushPdf = () => {
    if (!pdf || pdfOpened === null || pdfOpened !== docVersion) return;
    const v = docVersion;
    if (pendingPdfJump && typeof pdf.jumpTo === 'function') {
      const j = pendingPdfJump; pendingPdfJump = null;
      if (j.version === v) pdf.jumpTo(j.target);
    }
    if (typeof pdf.find === 'function') {
      const q = pendingPdfFind; pendingPdfFind = [];
      q.forEach((a) => { if (a.version === v) pdf.find(a.req, a.version, a.query); });
    }
    if (typeof pdf.outline === 'function') {
      const q = pendingPdfOutline; pendingPdfOutline = [];
      q.forEach((a) => { if (a.version === v) pdf.outline(a.req, a.version); });
    }
  };
  // The element whose lines a jump or a scroll report counts.
  const navRoot = () => (inCode() ? $('code') : mode === 'raw' ? $('raw') : $('doc'));
  const lineOf = (node, edge) => {
    if (inImage()) return null;
    if (isPdf()) return pdf.pageOf(node);
    for (let n = node && node.nodeType === 1 ? node : node && node.parentElement; n; n = n.parentElement) {
      if ((mode === 'raw' || inCode()) && n.dataset && n.dataset.line) return +n.dataset.line;
      if (n.dataset && n.dataset.sourcepos) {
        const [a, b] = n.dataset.sourcepos.split('-');
        return +(edge === 'start' ? a : b).split(':')[0];
      }
    }
    return 0;
  };
  const selection = () => {
    if (inImage()) return null;
    const s = window.getSelection();
    if (!s || s.isCollapsed) return null;
    const r = s.getRangeAt(0);
    const page = isPdf();
    let a = lineOf(r.startContainer, 'start'), b = lineOf(r.endContainer, 'end');
    if (page) { if (!a) a = b; if (!b) b = a; }
    return { text: s.toString(), start_line: a, end_line: b, mode: inCode() ? 'code' : mode, unit: page ? 'page' : 'line' };
  };
  // A PDF copy names the version it came from: the host drops one that
  // reaches it after a switch to another terminal (v0.5.8).
  const sendCopy = () => {
    const sel = selection();
    if (sel) post(sel.unit === 'page' ? { kind: 'copy', ...sel, version: docVersion } : { kind: 'copy', ...sel });
    return !!sel;
  };
  window.noriba = {
    setDocument(args) {
      pdfReq++;
      docKind = args.kind ?? null;
      // Requests for another document are dropped.
      const same = (a) => a.version === (args.version ?? null);
      if (pendingPdfJump && !same(pendingPdfJump)) pendingPdfJump = null;
      pendingPdfFind = pendingPdfFind.filter(same);
      pendingPdfOutline = pendingPdfOutline.filter(same);
      // Any other kind of document leaves image mode (a PDF included).
      if (args.kind !== 'image' && args.kind !== 'mermaid' && window.noribaImage.shown()) noribaImage.close();
      if (args.kind === 'pdf') { this.setPdfDocument(args, pdfReq); return; }
      if (pdf) pdf.close();
      pdfOpened = null;
      if (args.kind === 'code') { this.setCodeDocument(args); return; }
      if (args.kind === 'image') { this.setImageDocument(args); return; }
      if (args.kind === 'mermaid') { this.setMermaidDocument(args); return; }
      const { html, raw, mode: m, scroll, version } = args;
      const keep = scroll ?? scrollRatio();
      docVersion = version ?? null;
      $('doc').innerHTML = html;
      noribaCode.render($('raw'), raw, 'markdown', true);
      document.querySelectorAll('#doc pre code').forEach((c) => window.hljs && hljs.highlightElement(c));
      this.renderMermaidDiagrams(version);
      this.setMode(m);
      $('status').hidden = true;
      // Restore now (reading scrollHeight lays the new content out): a
      // restore deferred to the next frame would undo a scroll made before it.
      setScrollRatio(keep);
      postScroll();
    },
    setCodeDocument({ text, language, highlight, scroll, version }) {
      const keep = scroll ?? scrollRatio();
      docVersion = version ?? null;
      const pre = document.createElement('pre');
      pre.id = 'code';
      noribaCode.render(pre, text, language, highlight);
      $('doc').replaceChildren(pre);
      $('raw').innerHTML = '';
      $('doc').hidden = false; $('raw').hidden = true;
      $('status').hidden = true;
      setScrollRatio(keep);
      postScroll();
    },
    /// v0.5.26 (spec §3.1): `position` null = a reload of the shown image.
    setImageDocument({ version, mime, position }) {
      docVersion = version ?? null;
      $('raw').innerHTML = '';
      $('doc').hidden = false; $('raw').hidden = true;
      $('status').hidden = true;
      noribaImage.open({ version, mime, position: position || null, host: $('doc'), post });
      postScroll();
    },
    renderMermaidDiagrams(version) {
      const blocks = Array.from(document.querySelectorAll('#doc pre code.language-mermaid'));
      if (blocks.length === 0) return;
      ensureMermaid().then(async (m) => {
        if (docVersion !== version) return;
        m.initialize({
          startOnLoad: false,
          securityLevel: 'strict',
          theme: isDarkTheme() ? 'dark' : 'default',
        });
        let index = 0;
        for (const code of Array.from(document.querySelectorAll('#doc pre code.language-mermaid'))) {
          if (docVersion !== version) return;
          const pre = code.closest('pre');
          if (!pre) continue;
          const text = code.textContent;
          const id = 'mermaid-md-' + Date.now() + '-' + (index++);
          try {
            const { svg } = await m.render(id, text);
            if (docVersion !== version) return;
            const div = document.createElement('div');
            div.className = 'mermaid-diagram';
            div.innerHTML = svg;
            const svgEl = div.querySelector('svg');
            if (svgEl) {
              let w = 0;
              const vb = svgEl.getAttribute('viewBox');
              if (vb) {
                const parts = vb.trim().split(/[\s,]+/);
                if (parts.length >= 4) w = parseFloat(parts[2]);
              }
              if (!w && svgEl.style && svgEl.style.maxWidth) {
                w = parseFloat(svgEl.style.maxWidth);
              }
              if (w > 0) {
                div.style.setProperty('--natural-width', w + 'px');
              }
            }
            div.title = 'Click to view full size';
            div.addEventListener('click', (e) => {
              if (e.target.closest && e.target.closest('a')) return;
              div.classList.toggle('expanded');
              div.title = div.classList.contains('expanded') ? 'Click to fit container' : 'Click to view full size';
              postScroll();
            });
            pre.replaceWith(div);
          } catch (err) {
            if (docVersion !== version) return;
            const errDiv = document.createElement('div');
            errDiv.className = 'mermaid-error';
            const banner = document.createElement('div');
            banner.className = 'mermaid-error-banner';
            banner.textContent = 'Mermaid syntax error: ' + (err.message || String(err));
            errDiv.appendChild(banner);
            pre.replaceWith(errDiv);
            errDiv.appendChild(pre);
            const stray = document.getElementById('d' + id) || document.getElementById(id);
            if (stray) stray.remove();
          }
        }
        postScroll();
      }).catch((e) => {
        console.error('Failed to render Mermaid diagrams', e);
      });
    },
    /// v0.5.34: standalone .mmd / .mermaid file rendered via image-view
    async setMermaidDocument({ text, version }) {
      docVersion = version ?? null;
      $('raw').innerHTML = '';
      $('doc').replaceChildren();
      $('doc').hidden = false; $('raw').hidden = true;
      $('status').hidden = true;
      const id = 'mermaid-standalone-' + Date.now();
      try {
        const m = await ensureMermaid();
        if (docVersion !== version) return;
        m.initialize({
          startOnLoad: false,
          securityLevel: 'strict',
          theme: isDarkTheme() ? 'dark' : 'default',
        });
        const { svg } = await m.render(id, text);
        if (docVersion !== version) return;
        const dataUrl = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);
        noribaImage.open({ version, mime: 'image/svg+xml', src: dataUrl, position: null, host: $('doc'), post });
      } catch (err) {
        if (docVersion !== version) return;
        const errDiv = document.createElement('div');
        errDiv.className = 'mermaid-error';
        const banner = document.createElement('div');
        banner.className = 'mermaid-error-banner';
        banner.textContent = 'Mermaid syntax error: ' + (err.message || String(err));
        errDiv.appendChild(banner);
        const pre = document.createElement('pre');
        pre.textContent = text;
        errDiv.appendChild(pre);
        $('doc').replaceChildren(errDiv);
        const stray = document.getElementById('d' + id) || document.getElementById(id);
        if (stray) stray.remove();
        postScroll();
      }
    },
    async setPdfDocument({ version, position }, req) {
      docVersion = version ?? null;
      // Leaving a Markdown document: do not leave its text under the PDF.
      // With no PDF shown the body says "Loading…" until one opens
      // (spec §4.2; pdf-view.js puts the same placeholder up on a switch).
      if (!isPdf()) {
        const d = document.createElement('div'); d.id = 'pdf-loading'; d.textContent = 'Loading…';
        $('doc').replaceChildren(d);
      }
      $('raw').innerHTML = '';
      this.setMode('preview');
      $('status').hidden = true;
      if (!pdf) {
        if (!pdfImport) {
          pdfImport = import('./pdf-view.js').catch((e) => {
            post({ kind: 'pdf-error', version, error: 'unsupported', message: String(e && e.message || e) });
            pdfImport = null;
            return null;
          });
        }
        const m = await pdfImport;
        if (!m) { if (req === pdfReq) $('doc').replaceChildren(); return; }
        if (!pdf) pdf = m;
        if (req !== pdfReq) return;
      }
      pdf.open({ version, position: position || null, host: $('doc'), post });
      pdfOpened = version ?? null;
      flushPdf();
    },
    /// v0.5.14 (spec §3.1): jump to a target of the shown version. Lines are
    /// selected and centred synchronously (no animation frame); the page
    /// never takes focus, touches `location.hash` or calls `window.find()`.
    jumpTo({ version, target }) {
      if (version !== docVersion || !target) return;
      if (target.kind === 'page' || target.kind === 'pdf-match') { pendingPdfJump = { version, target }; flushPdf(); return; }
      if (target.kind !== 'lines' || docKind === 'pdf') return;
      let r = noribaNav.rangeForLines(navRoot(), target.first, target.last);
      if (r) {
        if (target.text) r = noribaNav.shrinkToText(r, target.text);
        const s = getSelection();
        s.removeAllRanges(); s.addRange(r);
        noribaNav.centerRect(noribaNav.rangeRect(r));
      }
      postScroll();
    },
    findInPdf(args) {
      if (args.version !== docVersion || docKind !== 'pdf') return;
      pendingPdfFind.push(args); flushPdf();
    },
    requestOutline(args) {
      if (args.version !== docVersion || docKind !== 'pdf') return;
      pendingPdfOutline.push(args); flushPdf();
    },
    /// Test seam (inert until called): hidden test windows get no animation
    /// frames, which stalls pdf.js's rendering; a timer stands in for them.
    testPolyfillRaf() { window.requestAnimationFrame = (cb) => setTimeout(() => cb(performance.now()), 16); },
    setMode(m) { if (inCode() || inImage()) return; mode = m; $('doc').hidden = m !== 'preview'; $('raw').hidden = m !== 'raw'; },
    setTheme(vars) { for (const [k, v] of Object.entries(vars)) document.documentElement.style.setProperty(k, v); },
    setStatus(text) { $('status').textContent = text; $('status').hidden = !text; },
    requestCopy() { sendCopy(); },
  };
  const scrollRatio = () => { const h = document.documentElement.scrollHeight - innerHeight; return h > 0 ? scrollY / h : 0; };
  const setScrollRatio = (r) => { const h = document.documentElement.scrollHeight - innerHeight; scrollTo(0, Math.max(0, h) * r); };
  // A scroll report, with the source lines on screen (none for a PDF or an image).
  const postScroll = () => {
    const l = docKind === 'pdf' || inImage() ? null : noribaNav.linesOnScreen(navRoot());
    post({ kind: 'scroll', ratio: scrollRatio(), version: docVersion, first_line: l ? l[0] : null, last_line: l ? l[1] : null });
  };
  let scrollTimer = 0;
  addEventListener('scroll', () => { clearTimeout(scrollTimer); scrollTimer = setTimeout(postScroll, 150); });
  addEventListener('mouseup', (e) => { if (e.button === 0) post({ kind: 'select-done' }); });
  addEventListener('copy', (e) => { if (sendCopy()) e.preventDefault(); });
  addEventListener('keydown', (e) => { if (e.key === 'Escape') post({ kind: 'focus-terminal' }); });
  addEventListener('click', (e) => {
    // #169: an external link annotation of a PDF (pdf-view.js keeps its URL in
    // a data attribute instead of an href, so the page never navigates).
    const pa = e.target.closest && e.target.closest('a[data-noriba-url]');
    if (pa) {
      e.preventDefault();
      post({ kind: 'link', href: pa.dataset.noribaUrl, source: 'pdf' });
      return;
    }
    const a = e.target.closest && e.target.closest('a[href]');
    if (!a) return;
    const href = a.getAttribute('href');
    e.preventDefault();
    if (href.startsWith('#')) {
      // #29: a heading link names the slug, the heading's id carries `h-`;
      // a footnote id is used as is. Top-aligned, no selection, no hash.
      let id = href.slice(1);
      try { id = decodeURIComponent(id); } catch (_) { /* keep the raw id */ }
      // Only inside the document: `#status` must not scroll to the shell.
      const inDoc = (n) => (n && n !== $('doc') && $('doc').contains(n) ? n : null);
      const el = inDoc(document.getElementById('h-' + id)) || inDoc(document.getElementById(id));
      if (el) { scrollTo(0, scrollY + el.getBoundingClientRect().top); postScroll(); }
      return;
    }
    // #169: the link's visible text (trimmed, whitespace folded, at most 2,048
    // characters); an image-only link has none and sends no `text`.
    // Cut by code points, never inside a surrogate pair (a lone surrogate would
    // make the message undecodable).
    const text = Array.from(a.textContent.replace(/\s+/g, ' ').trim()).slice(0, 2048).join('');
    post(text ? { kind: 'link', href, text, source: 'markdown' } : { kind: 'link', href, source: 'markdown' });
  });
  addEventListener('contextmenu', (e) => e.preventDefault());
  addEventListener('dragover', (e) => e.preventDefault());
  addEventListener('drop', (e) => e.preventDefault());
  addEventListener('DOMContentLoaded', () => post({ kind: 'ready' }));
})();
