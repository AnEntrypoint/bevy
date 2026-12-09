'use strict';

async function closeBlankPages(context) {
  let closed = 0;
  for (const page of context.pages()) {
    if (page.url() === 'about:blank') {
      await page.close();
      closed += 1;
    }
  }
  return closed;
}

module.exports = { closeBlankPages };
