const ANIMATION = /(?:^|;)\s*animation(?:-name)?\s*:\s*([^;]+)/i;
const animationOf = (style) => ANIMATION.exec(style ?? '')?.[1].trim() ?? '';

function attributes(from, to) {
  const { style } = from;
  for (const { name } of [...from.attributes]) if (name !== 'style' && !to.hasAttribute(name) && !(name === 'open' && /^(DETAILS|DIALOG)$/.test(from.nodeName))) from.removeAttribute(name);
  for (const { name, value, namespaceURI } of [...to.attributes]) {
    if (name === 'style') continue;
    if (from.getAttribute(name) !== value) { if (namespaceURI) from.setAttributeNS(namespaceURI, name, value); else from.setAttribute(name, value); if (name === 'value' && 'value' in from && from.ownerDocument.activeElement !== from) from.value = value; }
  }
  if ('checked' in from && from.checked !== to.hasAttribute('checked') && from.ownerDocument.activeElement !== from) from.checked = to.hasAttribute('checked');
  const said = to.getAttribute('style'), had = from.saidStyle === undefined ? from.getAttribute('style') : from.saidStyle || null;
  if (said === had) return;
  const isNew = animationOf(said) !== animationOf(had) && animationOf(had) !== '' && animationOf(said) !== '';
  if (isNew) { style.animation = 'none'; void from.offsetWidth; }
  if (said === null) from.removeAttribute('style'); else from.setAttribute('style', said);
  from.saidStyle = undefined;
  from.placedAt = undefined;
}

const alike = (a, b) => a.nodeType === b.nodeType && a.nodeName === b.nodeName && a.namespaceURI === b.namespaceURI;
const idOf = (node) => (node.nodeType === 1 && node.id !== '' ? node.id : null);

function put(parent, node, before) { if (node.isConnected && node.parentNode === parent && parent.moveBefore) parent.moveBefore(node, before); else parent.insertBefore(node, before); }

function children(from, to, changed) {
  const named = new Map(), wanted = new Set();
  for (const node of from.childNodes) { const id = idOf(node); if (id !== null) named.set(id, node); }
  for (const node of to.childNodes) { const id = idOf(node); if (id !== null) wanted.add(id); }
  let here = from.firstChild;
  for (let next = to.firstChild; next !== null;) {
    const after = next.nextSibling, id = idOf(next);
    let match = null;
    if (id !== null) { const its = named.get(id); if (its !== undefined && alike(its, next)) { match = its; named.delete(id); } }
    else {
      while (here !== null && idOf(here) !== null && !wanted.has(idOf(here))) { const gone = here; here = here.nextSibling; gone.remove(); changed.gone = true; }
      if (here !== null && idOf(here) === null && alike(here, next)) match = here;
    }
    if (match !== null) {
      if (match === here) here = here.nextSibling; else put(from, match, here);
      node(match, next, changed);
    } else { from.insertBefore(from.ownerDocument.adoptNode(next), here); changed.made = true; }
    next = after;
  }
  while (here !== null) { const gone = here; here = here.nextSibling; gone.remove(); changed.gone = true; }
}

function node(from, to, changed) {
  if (from.nodeType !== 1) { if (from.nodeValue !== to.nodeValue) from.nodeValue = to.nodeValue; return; }
  if (from.isEqualNode(to)) return;
  attributes(from, to);
  if (from.nodeName === 'TEXTAREA') { if (from.ownerDocument.activeElement !== from && from.value !== to.value) from.value = to.value; return; }
  if (from.nodeName === 'STYLE') { if (from.textContent !== to.textContent) from.textContent = to.textContent; return; }
  children(from, to, changed);
}

export function morph(root, html) {
  const sheet = root.ownerDocument.createElement('template'), changed = { made: false, gone: false };
  sheet.innerHTML = html;
  children(root, sheet.content, changed);
  return changed;
}
