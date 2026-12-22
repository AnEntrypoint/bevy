import { showNotice } from './renderer.mjs';

const BUTTON_STYLE = 'margin-left:12px;padding:6px 12px;font:inherit;cursor:pointer';

export function showInvite(address) {
  const note = showNotice('invite-link', 'The browser did not allow copying. Copy this link yourself: ');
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

export async function copyInvite(address, { clipboard = globalThis.navigator.clipboard, copied, refused = showInvite }) {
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
