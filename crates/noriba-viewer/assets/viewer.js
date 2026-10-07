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
  const lineOf = (node, edge) => {
    for (let n = node && node.nodeType === 1 ? node : node && node.parentElement; n; n = n.parentElement) {
      if (mode === 'raw' && n.dataset && n.dataset.line) return +n.dataset.line;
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
    return { text: s.toString(), start_line: lineOf(r.startContainer, 'start'), end_line: lineOf(r.endContainer, 'end'), mode };
  };
  const sendCopy = () => { const sel = selection(); if (sel) post({ kind: 'copy', ...sel }); return !!sel; };
  window.noriba = {
    setDocument({ html, raw, mode: m, scroll, version }) {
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
    setMode(m) { mode = m; $('doc').hidden = m !== 'preview'; $('raw').hidden = m !== 'raw'; },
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
