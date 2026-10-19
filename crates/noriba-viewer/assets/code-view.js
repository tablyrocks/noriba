(() => {
  const escapeHtml = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  // Split highlighted HTML into lines. A token span that crosses a line end is
  // closed there and re-opened on the next line, so every line is well formed.
  const splitLines = (html) => {
    const lines = [];
    const open = [];
    let cur = '';
    const re = /<span[^>]*>|<\/span>|\n/g;
    let last = 0;
    let m;
    while ((m = re.exec(html)) !== null) {
      cur += html.slice(last, m.index);
      last = m.index + m[0].length;
      if (m[0] === '\n') {
        lines.push(cur + '</span>'.repeat(open.length));
        cur = open.join('');
      } else if (m[0] === '</span>') {
        open.pop();
        cur += m[0];
      } else {
        open.push(m[0]);
        cur += m[0];
      }
    }
    lines.push(cur + html.slice(last));
    return lines;
  };
  window.noribaCode = {
    render(pre, text, language, highlight) {
      let html;
      if (highlight && window.hljs && window.hljs.getLanguage(language)) {
        html = window.hljs.highlight(text, { language, ignoreIllegals: true }).value;
      } else {
        html = escapeHtml(text);
      }
      const lines = splitLines(html);
      // A trailing newline ends the last line; it does not start another.
      if (text.endsWith('\n')) lines.pop();
      pre.innerHTML = lines.map((l, i) => '<span class="l" data-line="' + (i + 1) + '">' + l + '</span>').join('');
      pre.style.setProperty('--gutter', String(lines.length).length + 'ch');
    },
  };
})();
