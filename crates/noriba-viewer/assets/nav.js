// v0.5.14 (spec §3.1): source lines to DOM ranges, folded text search inside a
// range, centring a rect and the lines on screen. Pure DOM helpers, all
// synchronous (the macOS test page gets no animation frames).
(() => {
  // Tags comrak gives a `data-sourcepos` that cover part of a line only.
  const INLINE = new Set(['A', 'ABBR', 'B', 'BR', 'CODE', 'DEL', 'EM', 'I', 'IMG', 'INS', 'MARK', 'S', 'SPAN', 'STRONG', 'SUB', 'SUP', 'U']);
  const isBlock = (el) => !INLINE.has(el.tagName) || (el.tagName === 'CODE' && el.parentElement && el.parentElement.tagName === 'PRE');
  // [start, end] lines of an element; an end at column 0 is the line before.
  const span = (el) => {
    const [a, b] = el.dataset.sourcepos.split('-');
    const s = +a.split(':')[0];
    const [el2, ec] = b.split(':');
    return [s, Math.max(s, +ec === 0 ? +el2 - 1 : +el2)];
  };
  const blocksIn = (root) => [...root.querySelectorAll('[data-sourcepos]')].filter(isBlock);

  // The `[node, offset]` bounds of line `k` (0-based) of `el`'s own text: a
  // "\n" in a text node ends a line; text inside nested sourcepos blocks is
  // another element's. `null` when a container has only whitespace there.
  // CommonMark renders a line ending inside an inline code span as a space,
  // so an own `<code>` whose sourcepos crosses lines adds one virtual break per
  // swallowed line ending at its end, and every line from its second to its
  // last starts at the code (a line inside the span selects the whole span).
  const lineBounds = (el, k, blocks) => {
    const own = (t) => { for (let n = t.parentElement; n && n !== el; n = n.parentElement) if (blocks.has(n)) return false; return true; };
    const texts = [];
    const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    for (let t = w.nextNode(); t; t = w.nextNode()) if (own(t)) texts.push(t);
    const all = texts.map((t) => t.data).join('');
    // Breaks in `all`: a line ends at `at`, the next starts at `next`.
    const breaks = [];
    for (let i = all.indexOf('\n'); i >= 0; i = all.indexOf('\n', i + 1)) breaks.push({ at: i, next: i + 1 });
    for (const code of el.querySelectorAll('code[data-sourcepos]')) {
      if (isBlock(code) || !own(code)) continue;
      const [a, b] = code.dataset.sourcepos.split('-');
      const n = +b.split(':')[0] - +a.split(':')[0];
      if (!(n > 0)) continue;
      let base = 0, end = -1;
      for (const t of texts) { base += t.data.length; if (code.contains(t)) end = base; }
      if (end < 0) continue;
      for (let j = 0; j < n; j++) breaks.push({ at: end, next: end, code });
    }
    // A real "\n" at the code's end comes after the code's virtual breaks.
    breaks.sort((x, y) => x.at - y.at || (x.code ? 0 : 1) - (y.code ? 0 : 1));
    k = Math.max(0, Math.min(k, breaks.length));
    // The text node holding char `x` of `all`, and the offset in it.
    const at = (x) => {
      for (let i = 0, base = 0; i < texts.length; base += texts[i].data.length, i++) {
        if (x < base + texts[i].data.length) return [texts[i], x - base];
      }
      return [el, el.childNodes.length];
    };
    // The crossing code span line `k` continues, if any.
    const prev = k > 0 ? breaks[k - 1] : null;
    const inside = prev && prev.code;
    const from = k === 0 ? 0 : prev.next, to = k < breaks.length ? breaks[k].at : all.length;
    const container = [...blocks].some((b) => b !== el && el.contains(b));
    if (!inside && container && !all.slice(from, to).trim()) return null;
    const start = inside ? [inside, 0] : k === 0 ? [el, 0] : ((p) => [p[0], p[1] + 1])(at(prev.at));
    const next = k < breaks.length ? breaks[k] : null;
    const end = !next ? [el, el.childNodes.length] : next.code ? [next.code, next.code.childNodes.length] : at(next.at);
    return [start, end];
  };

  // The bounds of source line `l` in the Markdown preview, or `null` when no
  // element maps it (a blank line, an omitted raw HTML line).
  const mapLine = (blocks, set, l) => {
    const cover = blocks.filter((b) => { const [s, e] = span(b); return s <= l && l <= e; });
    const leaves = cover.filter((c) => !cover.some((d) => d !== c && c.contains(d)));
    if (!leaves.length) return null;
    if (leaves.length > 1) { const z = leaves[leaves.length - 1]; return [[leaves[0], 0], [z, z.childNodes.length]]; }
    const el = leaves[0];
    let k = l - span(el)[0];
    if (el.tagName === 'PRE') {
      // A fenced block's first source line is the fence, not code.
      const [s, e] = span(el);
      if (e - s + 1 > el.textContent.split('\n').length - 1) k--;
    }
    return lineBounds(el, k, set);
  };

  // D17: an unmappable start moves to the next element, an unmappable end to
  // the previous one; with nothing that way, the other way.
  const previewLine = (blocks, set, l, dir) => {
    const hop = (d) => {
      const lines = blocks.map(span).map(([s, e]) => (d > 0 ? s : e)).filter((x) => (d > 0 ? x > l : x < l));
      return lines.length ? mapLine(blocks, set, d > 0 ? Math.min(...lines) : Math.max(...lines)) : null;
    };
    return mapLine(blocks, set, l) || hop(dir) || hop(-dir);
  };

  const rangeForLines = (root, first, last) => {
    const r = document.createRange();
    const ls = root.querySelectorAll('span.l[data-line]');
    if (ls.length || root.id !== 'doc') {
      if (!ls.length) return null;
      const at = (n) => ls[Math.max(1, Math.min(n, ls.length)) - 1];
      const a = at(first), b = at(last);
      r.setStart(a, 0); r.setEnd(b, b.childNodes.length);
      return r;
    }
    const blocks = blocksIn(root);
    if (!blocks.length) return null;
    const set = new Set(blocks);
    const a = previewLine(blocks, set, first, 1), b = previewLine(blocks, set, last, -1);
    if (!a || !b) return null;
    r.setStart(...a[0]); r.setEnd(...b[1]);
    // A range of blank lines only: its start moved past its end.
    if (r.collapsed && (a[0][0] !== b[1][0] || a[0][1] !== b[1][1])) { r.setStart(...a[0]); r.setEnd(...a[1]); }
    return r;
  };

  // Fold like the host (lowercase, whitespace runs to one space).
  const fold = (s) => s.toLowerCase().replace(/\s+/g, ' ');
  // Shrink `range` to the first match of the folded `text` in its folded
  // text (a line break between `span.l` lines counts as a space); the range
  // is left as is when there is none.
  const shrinkToText = (range, text) => {
    const want = fold(text);
    if (!want) return range;
    const units = [], map = [];
    let space = false, lastLine = null;
    const push = (ch, node, s, e) => {
      if (/\s/.test(ch)) { if (space) return; space = true; units.push(' '); map.push([node, s, e]); return; }
      space = false;
      for (const u of ch.toLowerCase()) for (let j = 0; j < u.length; j++) { units.push(u[j]); map.push([node, s, e]); }
    };
    const root = range.commonAncestorContainer;
    const w = document.createTreeWalker(root.nodeType === 3 ? root.parentNode : root, NodeFilter.SHOW_TEXT);
    for (let t = w.nextNode(); t; t = w.nextNode()) {
      if (!range.intersectsNode(t)) continue;
      const line = t.parentElement && t.parentElement.closest('span.l');
      if (line !== lastLine && lastLine) push(' ', t, 0, 0);
      lastLine = line;
      const from = t === range.startContainer ? range.startOffset : 0;
      const to = t === range.endContainer ? range.endOffset : t.data.length;
      for (let i = from; i < to;) {
        const ch = String.fromCodePoint(t.data.codePointAt(i));
        push(ch, t, i, i + ch.length);
        i += ch.length;
      }
    }
    const at = units.join('').indexOf(want);
    if (at < 0) return range;
    const a = map[at], b = map[at + want.length - 1];
    const r = document.createRange();
    r.setStart(a[0], a[1]); r.setEnd(b[0], b[2]);
    return r;
  };

  const lineHeight = () => parseFloat(getComputedStyle(document.body).lineHeight) || 20;
  // Put the rect's centre at the viewport's; a rect taller than the viewport
  // starts one line below the viewport top.
  const centerRect = (rect) => {
    const y = rect.height > innerHeight ? scrollY + rect.top - lineHeight() : scrollY + rect.top + rect.height / 2 - innerHeight / 2;
    const max = Math.max(0, document.documentElement.scrollHeight - innerHeight);
    scrollTo(0, Math.max(0, Math.min(max, y)));
  };

  // A range's rect; a collapsed range in an empty element (a rule, an empty
  // code line) has none, so its element's.
  const rangeRect = (r) => {
    const b = r.getBoundingClientRect();
    if (b.width || b.height) return b;
    const n = r.startContainer;
    return (n.nodeType === 1 ? n : n.parentElement).getBoundingClientRect();
  };

  // The lowest index whose element satisfies `pred` (false...true in order).
  const search = (list, pred) => {
    let lo = 0, hi = list.length;
    while (lo < hi) { const m = (lo + hi) >> 1; if (pred(list[m])) hi = m; else lo = m + 1; }
    return lo;
  };
  const rectOf = (el) => el.getBoundingClientRect();
  const visibleTop = (e) => rectOf(e).bottom > 0;
  const belowBottom = (e) => rectOf(e).top >= innerHeight;
  // Block children with a sourcepos (through one wrapper without one, such as
  // a table's `thead`), in document order = vertical order.
  const kids = (el) => [...el.querySelectorAll(':scope > [data-sourcepos], :scope > :not([data-sourcepos]) > [data-sourcepos]')].filter(isBlock);
  // A line inside a multi-line block cut by the viewport edge at `y`.
  const lineAt = (el, y) => {
    const [s, e] = span(el), r = rectOf(el);
    return r.height > 0 ? Math.max(s, Math.min(e, s + Math.floor(((y - r.top) / r.height) * (e - s + 1)))) : s;
  };
  // [first, last] source lines on screen, or `null`: a binary search per
  // level, never a walk over the whole document.
  const linesOnScreen = (root) => {
    if (!root || root.hidden) return null;
    const ls = root.querySelectorAll('span.l[data-line]');
    if (ls.length) {
      const a = search(ls, visibleTop), b = search(ls, belowBottom) - 1;
      return a < ls.length && b >= a ? [+ls[a].dataset.line, +ls[b].dataset.line] : null;
    }
    if (root.id !== 'doc') return null;
    let top = null, bottom = null;
    for (let list = kids(root); list.length;) {
      const i = search(list, visibleTop);
      if (i >= list.length || belowBottom(list[i])) break;
      top = list[i];
      if (rectOf(top).top >= 0) break;
      list = kids(top);
    }
    for (let list = kids(root); list.length;) {
      const i = search(list, belowBottom) - 1;
      if (i < 0 || !visibleTop(list[i])) break;
      bottom = list[i];
      if (rectOf(bottom).bottom <= innerHeight) break;
      list = kids(bottom);
    }
    if (!top || !bottom) return null;
    const first = rectOf(top).top < 0 ? lineAt(top, 0) : span(top)[0];
    const last = rectOf(bottom).bottom > innerHeight ? lineAt(bottom, innerHeight) : span(bottom)[1];
    return [Math.min(first, last), Math.max(first, last)];
  };

  window.noribaNav = { rangeForLines, shrinkToText, centerRect, rangeRect, linesOnScreen };
})();
