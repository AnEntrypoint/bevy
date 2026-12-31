const LABEL = 'position:fixed;right:8px;bottom:8px;z-index:2147483646;pointer-events:none;padding:4px 8px;background:#06090fcc;color:#9aa4b8;font:12px system-ui,sans-serif';
const ERROR = 'position:fixed;left:0;right:0;top:0;z-index:2147483647;pointer-events:none;padding:16px 24px;background:#b3121f;color:#fff;border-bottom:4px solid #ffd21f;font:700 20px system-ui,sans-serif;text-align:center';

function shown(page, id, role, style, text) {
  if (!page?.body) return;
  let node = page.getElementById(id);
  if (!text) {
    node?.remove();
    return;
  }
  if (!node) {
    node = page.createElement('div');
    node.id = id;
    node.setAttribute('role', role);
    node.style.cssText = style;
    page.body.append(node);
  }
  if (node.textContent !== text) node.textContent = text;
}

export const showTransport = (page, text) => shown(page, 'room-transport', 'status', LABEL, text);

export const showRoomError = (page, text) => shown(page, 'room-server-error', 'alert', ERROR, text);
