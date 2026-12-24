const LEAST_MS = 5000;
const BYTES_PER_MS = 20;
const PIECE_CHARS = 12000;
const IN_FLIGHT_BYTES = 24000;

const throughStream = async (bytes, stream) => new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(stream)).arrayBuffer());
const pack = (bytes) => throughStream(bytes, new CompressionStream('gzip'));
const unpack = (bytes) => throughStream(bytes, new DecompressionStream('gzip'));

const toText = (bytes) => {
  let text = '';
  for (let from = 0; from < bytes.length; from += 32768) text += String.fromCharCode(...bytes.subarray(from, from + 32768));
  return btoa(text);
};
const fromText = (text) => Uint8Array.from(atob(text), (letter) => letter.charCodeAt(0));

export class TablesForHeir {
  constructor(world, faulted) {
    Object.assign(this, { world, faulted });
    this.sent = { link: null, version: 0 };
    this.parcel = null;
    this.packing = false;
    this.nextAt = 0;
    this.pieces = [];
    this.taken = Promise.resolve();
  }

  async pack(link, version, bytes, now) {
    this.packing = true;
    try {
      const text = toText(await pack(bytes));
      this.nextAt = now + Math.max(LEAST_MS, text.length / BYTES_PER_MS);
      this.parcel = { link, version, text, at: 0 };
    } catch (error) {
      this.nextAt = Infinity;
      this.faulted(error);
    } finally {
      this.packing = false;
    }
  }

  send(link, now) {
    if (this.parcel && this.parcel.link !== link) this.parcel = null;
    if (link === null || !link.ready) return;
    if (this.parcel) {
      this.sendPiece(link);
      return;
    }
    const version = this.world.tablesVersion ?? 0;
    const known = this.sent.link === link ? this.sent.version : 0;
    if (this.packing || version === known || (now < this.nextAt && this.sent.link === link)) return;
    const bytes = this.world.tables();
    if (bytes !== null) this.pack(link, version, bytes, now);
  }

  sendPiece(link) {
    if (link.queue.length > 0 || link.inFlight > IN_FLIGHT_BYTES) return;
    const { parcel } = this;
    const piece = parcel.text.slice(parcel.at, parcel.at + PIECE_CHARS);
    link.say(JSON.stringify(['q', parcel.at, parcel.text.length, piece]));
    parcel.at += piece.length;
    if (parcel.at < parcel.text.length) return;
    this.sent = { link, version: parcel.version };
    this.parcel = null;
  }

  hear(at, length, piece) {
    if (at === 0) this.pieces.length = 0;
    this.pieces.push(piece);
    if (at + piece.length < length) return;
    const text = this.pieces.splice(0).join('');
    if (text.length !== length) return;
    this.taken = this.taken.then(() => unpack(fromText(text))).then((bytes) => { this.world.takeTables(bytes); }).catch(this.faulted);
  }
}
