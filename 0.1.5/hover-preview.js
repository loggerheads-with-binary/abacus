// Hover/focus preview for internal links in doc content: title + first paragraph of the target page,
// or heading + following paragraph for #anchor links. Plain links without JS; no dependencies.
(() => {
  const LINKS = '.prose a[href]';
  const cache = new Map();
  let card, timer, current;

  const trimSlash = (p) => p.replace(/\/+$/, '') || '/';

  // Returns the URL to preview, or null for external, new-tab, download and same-page links.
  function targetOf(a) {
    if (a.target === '_blank' || a.hasAttribute('download')) return null;
    let u;
    try {
      u = new URL(a.href, location.href);
    } catch {
      return null;
    }
    if (u.origin !== location.origin || trimSlash(u.pathname) === trimSlash(location.pathname)) return null;
    return u;
  }

  function load(path) {
    if (!cache.has(path)) {
      cache.set(
        path,
        fetch(path)
          .then((r) => (r.ok ? r.text() : Promise.reject(new Error(r.status))))
          .then((html) => new DOMParser().parseFromString(html, 'text/html')),
      );
    }
    return cache.get(path);
  }

  function excerpt(doc, hash) {
    const body = doc.querySelector('.prose');
    if (!body) return null;
    const title = doc.querySelector('h1')?.textContent.trim() || doc.title;
    const heading = hash && doc.getElementById(decodeURIComponent(hash.slice(1)));
    if (heading && body.contains(heading)) {
      let n = heading.nextElementSibling;
      while (n && !n.matches('p, ul, ol, h1, h2, h3, h4, h5, h6')) n = n.nextElementSibling;
      const text = n && n.matches('p, ul, ol') ? n.textContent.trim() : '';
      // Fumadocs headings hold the text in a link, plus a "copy anchor" button whose label we must not include
      const label = heading.querySelector('a[data-card]') || heading;
      return { title, heading: label.textContent.trim(), text };
    }
    return { title, text: body.querySelector(':scope > p')?.textContent.trim() || '' };
  }

  function ensureCard() {
    if (card) return card;
    card = document.createElement('div');
    card.id = 'link-preview';
    card.setAttribute('role', 'tooltip');
    card.hidden = true;
    card.addEventListener('mouseenter', () => clearTimeout(timer));
    card.addEventListener('mouseleave', hide);
    document.body.appendChild(card);
    return card;
  }

  function place(a) {
    const r = a.getBoundingClientRect();
    card.style.left = '0px';
    card.style.top = '0px';
    const { offsetWidth: w, offsetHeight: h } = card;
    const x = Math.min(Math.max(8, r.left), innerWidth - w - 8);
    let y = r.bottom + 6;
    if (y + h > innerHeight - 8 && r.top - h - 6 > 8) y = r.top - h - 6;
    card.style.left = `${x}px`;
    card.style.top = `${y}px`;
  }

  async function show(a, u) {
    current = a;
    let ex;
    try {
      ex = excerpt(await load(u.pathname), u.hash);
    } catch {
      return; // offline / 404: the plain link still works
    }
    if (current !== a || !ex || !(ex.text || ex.heading)) return;
    const c = ensureCard();
    c.replaceChildren();
    const t = document.createElement('div');
    t.className = 'lp-title';
    t.textContent = ex.heading ? `${ex.title} › ${ex.heading}` : ex.title;
    const p = document.createElement('div');
    p.className = 'lp-text';
    p.textContent = ex.text.length > 300 ? `${ex.text.slice(0, 297)}…` : ex.text;
    c.append(t, p);
    c.hidden = false;
    place(a);
    a.setAttribute('aria-describedby', 'link-preview');
  }

  function hide() {
    clearTimeout(timer);
    if (card) card.hidden = true;
    current?.removeAttribute('aria-describedby');
    current = null;
  }

  function schedule(a) {
    clearTimeout(timer);
    const u = targetOf(a);
    if (!u) return;
    current = a; // set now so a scroll that happens before the card shows can tell what is pending
    timer = setTimeout(() => show(a, u), 200);
  }

  const linkAt = (e) => e.target.closest?.(LINKS);
  document.addEventListener('mouseover', (e) => {
    const a = linkAt(e);
    if (a) schedule(a);
  });
  document.addEventListener('mouseout', (e) => {
    if (linkAt(e)) {
      clearTimeout(timer);
      timer = setTimeout(hide, 150); // grace period so the pointer can move onto the card
    }
  });
  document.addEventListener('focusin', (e) => {
    const a = linkAt(e);
    if (a) schedule(a);
  });
  document.addEventListener('focusout', (e) => {
    if (linkAt(e)) hide();
  });
  document.addEventListener('keydown', (e) => e.key === 'Escape' && hide());
  addEventListener(
    'scroll',
    () => {
      // focusing a link can scroll it into view: keep its card (and move it) instead of cancelling it
      if (current && current === document.activeElement) {
        if (card && !card.hidden) place(current);
      } else hide();
    },
    { passive: true, capture: true },
  );
})();
