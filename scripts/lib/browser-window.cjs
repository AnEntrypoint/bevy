'use strict';

const HEADLESS = Boolean(process.env.CI) || !process.env.DISPLAY;
const HEADLESS_ARGS = HEADLESS ? ['--headless=new'] : [];
const CHROMIUM = HEADLESS ? undefined : '/usr/bin/chromium';

module.exports = { CHROMIUM, HEADLESS, HEADLESS_ARGS };
