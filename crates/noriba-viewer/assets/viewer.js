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
  const lineOf = (node, edge) => {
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
      if (args.kind === 'pdf') { this.setPdfDocument(args, pdfReq); return; }
      if (pdf) pdf.close();
      if (args.kind === 'code') { this.setCodeDocument(args); return; }
      const { html, raw, mode: m, scroll, version } = args;
      const keep = scroll ?? scrollRatio();
      docVersion = version ?? null;
      $('doc').innerHTML = html;
      $('raw').innerHTML = '';
      raw.split('\n').forEach((line, i) => { const e = document.createElement('span'); e.className = 'l'; e.dataset.line = i + 1; e.textContent = line; $('raw').appendChild(e); });
      document.querySelectorAll('#doc pre code').forEach((c) => window.hljs && hljs.highlightElement(c));
      this.setMode(m);
      $('status').hidden = true;
      // Restore now (reading scrollHeight lays the new content out): a
      // restore deferred to the next frame would undo a scroll made before it.
      setScrollRatio(keep);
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
    },
    async setPdfDocument({ version, position }, req) {
      docVersion = version ?? null;
      // Leaving a Markdown document: do not leave its text under the PDF.
      // With no PDF shown the body says 「読み込み中…」 until one opens
      // (spec §4.2; pdf-view.js puts the same placeholder up on a switch).
      if (!isPdf()) {
        const d = document.createElement('div'); d.id = 'pdf-loading'; d.textContent = '読み込み中…';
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
    },
    /// Test seam (inert until called): hidden test windows get no animation
    /// frames, which stalls pdf.js's rendering; a timer stands in for them.
    testPolyfillRaf() { window.requestAnimationFrame = (cb) => setTimeout(() => cb(performance.now()), 16); },
    setMode(m) { if (inCode()) return; mode = m; $('doc').hidden = m !== 'preview'; $('raw').hidden = m !== 'raw'; },
    setTheme(vars) { for (const [k, v] of Object.entries(vars)) document.documentElement.style.setProperty(k, v); },
    setStatus(text) { $('status').textContent = text; $('status').hidden = !text; },
    requestCopy() { sendCopy(); },
  };
  const scrollRatio = () => { const h = document.documentElement.scrollHeight - innerHeight; return h > 0 ? scrollY / h : 0; };
  const setScrollRatio = (r) => { const h = document.documentElement.scrollHeight - innerHeight; scrollTo(0, Math.max(0, h) * r); };
  let scrollTimer = 0;
  addEventListener('scroll', () => { clearTimeout(scrollTimer); scrollTimer = setTimeout(() => post({ kind: 'scroll', ratio: scrollRatio(), version: docVersion }), 150); });
  addEventListener('mouseup', (e) => { if (e.button === 0) post({ kind: 'select-done' }); });
  addEventListener('copy', (e) => { if (sendCopy()) e.preventDefault(); });
  addEventListener('keydown', (e) => { if (e.key === 'Escape') post({ kind: 'focus-terminal' }); });
  addEventListener('click', (e) => {
    const a = e.target.closest && e.target.closest('a[href]');
    if (!a) return;
    const href = a.getAttribute('href');
    if (href.startsWith('#')) return;
    e.preventDefault();
    post({ kind: 'link', href });
  });
  addEventListener('contextmenu', (e) => e.preventDefault());
  addEventListener('dragover', (e) => e.preventDefault());
  addEventListener('drop', (e) => e.preventDefault());
  addEventListener('DOMContentLoaded', () => post({ kind: 'ready' }));
})();
