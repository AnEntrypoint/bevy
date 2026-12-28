'use strict';

const { execFileSync } = require('node:child_process');
const { createHash } = require('node:crypto');
const fs = require('node:fs');
const https = require('node:https');
const os = require('node:os');
const path = require('node:path');
const zlib = require('node:zlib');

const SLOW_BYTES_PER_S = 40000;
const LARGEST = 300000;
const MEDIA = /(^|\/)media\//;
const NAMED_BY_CONTENT = /(^|\/)media\/[0-9a-f]{24}\.\w+$/;
const KEPT_HEADERS = ['content-type', 'content-encoding', 'cache-control', 'etag', 'last-modified', 'vary', 'access-control-allow-origin'];
const ONE_DEPLOY_S = 120;
const SILENT_MS = 60000;
const TRIES = 3;

const pause = (ms) => new Promise((done) => setTimeout(done, ms));
const deployOf = (said) => parseInt(/"([0-9a-f]{8})-[0-9a-f]+"$/.exec(said?.headers.etag ?? '')?.[1], 16);
const nameOf = (address) => createHash('sha256').update(address).digest('hex').slice(0, 32);

class SiteMirror {
  constructor(address, folder, { bytesPerSecond = SLOW_BYTES_PER_S, largest = LARGEST, say = console.log } = {}) {
    this.site = new URL(/\/$|\.html$/.test(new URL(address).pathname) ? address : address + '/');
    this.root = new URL('.', this.site).pathname;
    this.folder = path.resolve(folder);
    Object.assign(this, { bytesPerSecond, largest, say });
    this.agent = new https.Agent({ keepAlive: true, maxSockets: 1, autoSelectFamilyAttemptTimeout: 5000 });
    this.line = Promise.resolve();
    this.asked = new Map();
    this.checked = new Set();
    this.whole = new Set();
    this.refused = new Set();
    this.failed = new Map();
    this.fetchedBytes = 0;
    this.answered = 0;
    fs.mkdirSync(this.folder, { recursive: true });
  }

  files(address) {
    const name = path.join(this.folder, nameOf(address));
    return { head: name + '.json', body: name + '.body' };
  }

  kept(address) {
    const { head, body } = this.files(address);
    if (!fs.existsSync(head)) return null;
    const said = JSON.parse(fs.readFileSync(head, 'utf8'));
    return said.status === 200 ? { ...said, bytes: fs.readFileSync(body) } : said;
  }

  keep(address, said, bytes) {
    const { head, body } = this.files(address);
    if (bytes) fs.writeFileSync(body, bytes);
    fs.writeFileSync(head, JSON.stringify(said));
  }

  request(address, known) {
    return new Promise((done, refuse) => {
      const headers = { 'accept-encoding': 'gzip', 'user-agent': 'site-mirror' };
      if (known?.headers.etag) headers['if-none-match'] = known.headers.etag;
      const asked = https.get(address, { agent: this.agent, headers }, (answer) => {
        const { statusCode: status } = answer;
        const said = { address, status, headers: Object.fromEntries(KEPT_HEADERS.filter((name) => answer.headers[name]).map((name) => [name, answer.headers[name]])) };
        const long = Number(answer.headers['content-length'] ?? 0), rel = this.relative(address), parts = [];
        const isTooLarge = (bytes) => status === 200 && bytes > this.largest && MEDIA.test(rel);
        let got = 0;
        const stop = () => {
          asked.destroy();
          done({ said: { address, status: 403, headers: {}, long: long || got } });
        };
        if (isTooLarge(long)) return stop();
        const began = Date.now();
        answer.on('data', (part) => {
          got += part.length;
          this.fetchedBytes += part.length;
          if (isTooLarge(got)) return stop();
          parts.push(part);
          const early = got / this.bytesPerSecond * 1000 - (Date.now() - began);
          if (early > 0) {
            answer.pause();
            setTimeout(() => answer.resume(), early);
          }
          return undefined;
        });
        answer.on('end', () => done({ said, bytes: Buffer.concat(parts) }));
        answer.on('error', refuse);
        return undefined;
      });
      asked.setTimeout(SILENT_MS, () => asked.destroy(new Error('silent for ' + SILENT_MS / 1000 + ' s')));
      asked.on('error', refuse);
    });
  }

  relative(address) {
    const { pathname } = new URL(address);
    return pathname.startsWith(this.root) ? decodeURIComponent(pathname.slice(this.root.length)) : pathname;
  }

  held(address) {
    const rel = this.relative(address);
    if (this.whole.has(rel)) {
      this.refused.add(rel);
      return { status: 403, headers: {} };
    }
    const known = this.kept(address);
    if (known && (known.status === 403 || NAMED_BY_CONTENT.test(rel) || Math.abs(deployOf(known) - this.deploy) < ONE_DEPLOY_S)) return this.count(rel, known);
    return null;
  }

  take(address) {
    if (this.asked.has(address)) return this.asked.get(address);
    const held = this.held(address), taken = held ? Promise.resolve(held) : this.line.then(() => this.fetch(address));
    if (!held) this.line = taken.catch(() => null);
    this.asked.set(address, taken);
    taken.catch(() => this.asked.delete(address));
    return taken;
  }

  async fetch(address) {
    const rel = this.relative(address), known = this.kept(address);
    let last = null;
    for (let k = 0; k < TRIES; k += 1) {
      try {
        const { said, bytes } = await this.request(address, known?.status === 200 ? known : null);
        if (said.status === 304) return this.count(rel, known);
        if (said.status >= 500 || said.status === 429) throw new Error('HTTP ' + said.status);
        if (said.status === 200 || (said.status === 403 && said.long)) this.keep(address, said, bytes);
        return this.count(rel, { ...said, bytes });
      } catch (error) {
        last = error;
        await pause(3000 * (k + 1));
      }
    }
    this.failed.set(rel, last.code ?? last.message);
    throw last;
  }

  count(rel, said) {
    if (said.status === 403) this.refused.add(rel);
    else if (said.status !== 200) this.failed.set(rel, 'HTTP ' + said.status);
    return said;
  }

  async text(rel) {
    const said = await this.take(new URL(rel, this.site).href);
    if (said.status !== 200) throw new Error(rel + ': HTTP ' + said.status);
    return (said.headers['content-encoding'] === 'gzip' ? zlib.gunzipSync(said.bytes) : said.bytes).toString('utf8');
  }

  async plan() {
    this.deploy = deployOf(await this.take(this.site.href));
    const table = async (rel) => {
      const said = /^\s*export default\s*([\s\S]*?);?\s*$/.exec(await this.text(rel));
      if (!said) throw new Error(rel + ' is not one exported table');
      return JSON.parse(said[1]);
    };
    const smalls = [];
    for (const [full, small] of Object.entries(await table('game/previews.mjs'))) if (small.at && full !== small.at) {
      this.whole.add(full);
      smalls.push(small.at);
    }
    const stored = new Set(Object.values(await table('game/media.mjs'))), { first } = JSON.parse(await this.text('media.json'));
    return [...new Set([...first.code, ...first.media.filter((rel) => stored.has(rel) && !this.whole.has(rel)), ...smalls])];
  }

  async warm() {
    const list = await this.plan();
    for (const rel of list) await this.take(new URL(rel, this.site).href).catch(() => null);
    this.say('MIRROR ' + list.length + ' first files, ' + this.report());
  }

  report() {
    return Math.round(this.fetchedBytes / 1000) + ' KB came over the line, ' + this.refused.size + ' files refused' + (this.refused.size ? ' (' + [...this.refused].slice(0, 6).join(', ') + ')' : '') + ', ' + this.failed.size + ' failed' + (this.failed.size ? ': ' + [...this.failed].slice(0, 8).map((one) => one.join(' ')).join(', ') : '');
  }

  async open() {
    const held = fs.mkdtempSync(path.join(os.tmpdir(), 'site-mirror-'));
    const [key, cert] = ['key.pem', 'cert.pem'].map((name) => path.join(held, name));
    let pair;
    try {
      execFileSync('openssl', ['req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-days', '2', '-subj', '/CN=' + this.site.hostname, '-addext', 'subjectAltName=DNS:' + this.site.hostname, '-keyout', key, '-out', cert], { stdio: 'ignore' });
      pair = { key: fs.readFileSync(key), cert: fs.readFileSync(cert) };
    } finally {
      fs.rmSync(held, { recursive: true, force: true });
    }
    this.server = https.createServer(pair, (request, response) => this.answer(request, response));
    await new Promise((done) => this.server.listen(0, '127.0.0.1', done));
    return ['--host-resolver-rules=MAP ' + this.site.hostname + ':443 127.0.0.1:' + this.server.address().port, '--ignore-certificate-errors'];
  }

  async answer(request, response) {
    const address = new URL(request.url, this.site);
    address.search = '';
    try {
      const said = await this.take(address.href);
      this.answered += 1;
      const isSame = said.headers.etag && request.headers['if-none-match'] === said.headers.etag;
      response.writeHead(isSame && said.status === 200 ? 304 : said.status, said.headers);
      response.end(isSame ? undefined : said.bytes);
    } catch {
      response.writeHead(504);
      response.end();
    }
  }

  async close() {
    this.agent.destroy();
    this.server?.closeAllConnections();
    if (this.server) await new Promise((done) => this.server.close(done));
  }
}

module.exports = { SiteMirror };

if (require.main === module) {
  const [address, folder] = process.argv.slice(2);
  if (!/^https:/.test(address ?? '') || !folder) {
    console.error('usage: site-mirror.cjs <https address> <cache folder>');
    process.exit(2);
  }
  const mirror = new SiteMirror(address, folder);
  mirror.warm().then(() => process.exit(mirror.failed.size ? 1 : 0), (error) => {
    console.error('MIRROR FAIL ' + (error.code ?? error.message) + '; ' + mirror.report());
    process.exit(1);
  });
}
