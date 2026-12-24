const LINES = 6, SHOWN_MS = 14000, LONGEST = 200;

export function makeChat({ over, send, opened, closed }) {
  const host = document.createElement('div'), list = document.createElement('div'), field = document.createElement('input');
  host.id = 'spawn6-chat';
  list.setAttribute('role', 'log');
  field.type = 'text';
  field.maxLength = LONGEST;
  field.placeholder = 'Say something';
  field.setAttribute('aria-label', 'Say something');
  field.enterKeyHint = 'send';
  field.hidden = true;
  host.append(list, field);
  over.append(host);
  const lines = [];
  let isOpen = false, dueAt = Infinity;

  function open() {
    if (isOpen) return;
    isOpen = true;
    host.dataset.open = '';
    field.hidden = false;
    opened();
    field.focus();
    for (const line of lines) line.el.hidden = false;
  }
  function close() {
    if (!isOpen) return;
    isOpen = false;
    delete host.dataset.open;
    field.hidden = true;
    field.value = '';
    dueAt = 0;
    closed();
  }
  field.addEventListener('keydown', (event) => {
    event.stopPropagation();
    if (event.isComposing) return;
    if (event.key === 'Escape') { event.preventDefault(); close(); return; }
    if (event.key !== 'Enter') return;
    event.preventDefault();
    const text = field.value.trim();
    close();
    if (text !== '') send(text);
  });
  field.addEventListener('blur', close);
  return {
    open, close,
    get isOpen() { return isOpen; },
    get count() { return lines.length; },
    line(name, text, scope) {
      const el = document.createElement('p'), who = document.createElement('b');
      who.textContent = name;
      if (name) el.append(who, ' ');
      el.append(String(text ?? '').slice(0, LONGEST));
      if (scope && scope !== 'say' && scope !== 'world') el.dataset.scope = scope;
      list.append(el);
      const until = performance.now() + SHOWN_MS;
      lines.push({ el, until });
      if (lines.length > LINES) lines.shift().el.remove();
      dueAt = Math.min(dueAt, until);
    },
    frame(ms) {
      if (isOpen || ms < dueAt) return;
      dueAt = Infinity;
      for (const line of lines) { const isOld = line.until <= ms; if (line.el.hidden !== isOld) line.el.hidden = isOld; if (!isOld) dueAt = Math.min(dueAt, line.until); }
    },
  };
}
