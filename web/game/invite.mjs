import { showNotice } from './renderer.mjs';

const BUTTON_STYLE = 'margin-left:12px;padding:6px 12px;font:inherit;cursor:pointer';

export const ROOM_IS_OPEN = 'Your room is open. Send this link to the players who should join: ';

export function showInvite(address, message = 'The browser did not allow copying. Copy this link yourself: ') {
  const note = showNotice('invite-link', message);
  const field = document.createElement('input');
  field.readOnly = true;
  field.value = address;
  field.setAttribute('aria-label', 'Invite link');
  field.style.cssText = 'width:min(60vw,720px);padding:6px;font:14px ui-monospace,monospace;user-select:all';
  field.addEventListener('focus', () => field.select());
  const close = document.createElement('button');
  close.textContent = 'Close';
  close.style.cssText = BUTTON_STYLE;
  close.addEventListener('click', () => note.remove());
  note.append(field, close);
  field.focus();
}

export function dropInviteOnMatch(body, Observer = globalThis.MutationObserver) {
  new Observer(() => {
    if (body.dataset.appState === 'Match') body.ownerDocument.getElementById('invite-link')?.remove();
  }).observe(body, { attributes: true, attributeFilter: ['data-app-state'] });
}

export async function copyInvite(address, { clipboard = globalThis.navigator.clipboard, copied, refused = (link) => showInvite(link) }) {
  try {
    await clipboard.writeText(address);
  } catch {
    refused(address);
    return false;
  }
  globalThis.document?.getElementById('invite-link')?.remove();
  copied();
  return true;
}
