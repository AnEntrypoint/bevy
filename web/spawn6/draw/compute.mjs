import * as THREE from "./three.mjs";
import { desk, tell, dropId } from "./desk.mjs";
import { Buffer, Texture, bufferRow, viewRow, makeGroup, compute } from "./gpu.mjs";
import { shared, readyOwns, refreshOwns, BASE_AT } from "./materials.mjs";
import { weaveCount, storedFormat } from "./weave.mjs";

const stores = new WeakMap();
const padded = (attribute) => {
  const { array, itemSize } = attribute;
  if (itemSize !== 3) return array;
  const many = array.length / 3, out = new array.constructor(4 * many);
  for (let i = 0; i < many; i++) { out[4 * i] = array[3 * i]; out[4 * i + 1] = array[3 * i + 1]; out[4 * i + 2] = array[3 * i + 2]; }
  return out;
};
export function storeOf(attribute) {
  let its = stores.get(attribute);
  if (!its) { const data = padded(attribute); stores.set(attribute, (its = { buffer: new Buffer(data.byteLength, data), version: attribute.version ?? 0, users: 0 })); }
  else if (its.version !== (attribute.version ?? 0)) { its.version = attribute.version; its.buffer.write(0, padded(attribute)); }
  return its;
}
export function letStore(attribute) { const its = stores.get(attribute); if (its && --its.users <= 0) { its.buffer.drop(); stores.delete(attribute); } }

export function storedPicture(texture) {
  const had = texture.userData.gpu, { width = 1, height = 1, depth = 1 } = texture.image, isDeep = texture.is3DTexture === true || texture.isData3DTexture === true, layers = isDeep ? depth : 1;
  if (had && had.wide === width && had.high === height && had.layers === layers) return had;
  const facts = { wide: width, high: height, layers, format: storedFormat(texture), solid: isDeep, stores: true, mips: !isDeep && texture.minFilter === THREE.LinearMipmapLinearFilter ? 1 + Math.floor(Math.log2(Math.max(width, height))) : 1 };
  if (had) had.make(facts); else texture.userData.gpu = new Texture(facts);
  shared.gen++;
  return texture.userData.gpu;
}

export function groupsOf(pass, workgroups = pass.workgroupSize) {
  if (pass.dispatchSize) return [0, 1, 2].map((k) => pass.dispatchSize[k] ?? 1);
  const [x, y, z] = workgroups, most = desk.limits.maxComputeWorkgroupsPerDimension ?? 65535, whole = Math.ceil((pass.count ?? 1) / (x * y * z));
  return whole <= most ? [whole, 1, 1] : [most, Math.ceil(whole / most), 1];
}

const made = new WeakMap();
function entryOf(pass, where) {
  let its = made.get(pass);
  if (its) return its;
  made.set(pass, (its = { program: null, groups: new Map(), seen: -1 }));
  try {
    Object.assign(its, weaveCount(pass, { where }));
    readyOwns(its);
    for (const row of its.stores) { row.shared = storeOf(row.node.value); row.shared.users++; }
    for (const row of its.pictures) if (row.node.value.isStorageTexture) storedPicture(row.node.value);
  } catch (error) { tell(error, where); }
  return its;
}
const pictureOf = (row) => (row.node.value.isStorageTexture ? storedPicture(row.node.value) : row.node.value.userData?.gpu) ?? shared.blank;
function groupFor(its) {
  let gen = shared.gen;
  for (const row of its.pictures) gen += pictureOf(row).gen;
  for (const row of its.stores) gen += storeOf(row.node.value).buffer.gen;
  if (its.group && its.gen === gen) return its.group;
  const rows = [bufferRow(0, shared.things), bufferRow(2, shared.looks), bufferRow(4, shared.scene)];
  if (its.own) rows.push(bufferRow(10, its.own));
  for (const row of its.pictures) rows.push(viewRow(row.binding, pictureOf(row), row.dimension, 0, row.isWritten ? 1 : 0));
  for (const row of its.stores) rows.push(bufferRow(row.binding, row.shared.buffer));
  its.gen = gen;
  return (its.group = makeGroup(its.program, rows, its.group));
}

const ran = new Map();
export function runPasses(used, camera) {
  for (const { kind, look } of used) {
    if (!kind.passes || !look || ran.get(kind) === desk.frame) continue;
    ran.set(kind, desk.frame);
    for (const pass of kind.passes) {
      const its = entryOf(pass, kind.where);
      if (!its.program?.ready) continue;
      its.lookAt.value = look.from; its.thingAt.value = look.get(BASE_AT);
      refreshOwns(its, kind);
      compute(its.program, groupFor(its), ...groupsOf(pass), camera);
      for (const row of its.pictures) if (row.isWritten && row.node.value.userData.gpu.mips > 1) row.node.value.userData.gpu.shrink();
    }
  }
}
export function dropPasses(kind) {
  ran.delete(kind);
  for (const pass of kind.passes ?? []) { const its = made.get(pass); if (!its) continue; made.delete(pass); dropId("group", its.group); its.own?.drop(); for (const row of its.stores ?? []) letStore(row.node.value); }
}

let born = null;
export const note = (its) => { born?.push(its); return its; };
export function noting(make) { const before = born, mine = (born = []); try { return [make(), mine]; } finally { born = before; } }
export const storesNamed = (list) => new Map(list.filter((its) => its.name).map((its) => [its.name, its.isTexture ? its : its.value]));
export function fillStore(target, given) {
  if (target.isTexture) {
    const its = target.userData.gpu ?? (target.isStorageTexture ? storedPicture(target) : null);
    if (its) { its.write(ArrayBuffer.isView(given) ? given : new target.image.data.constructor(given), { row: given.length * (given.BYTES_PER_ELEMENT ?? target.image.data.BYTES_PER_ELEMENT) / (its.high * its.layers), layers: its.layers }); return; }
    target.image.data.set(given); target.needsUpdate = true; return;
  }
  if (given.length > target.array.length) throw new Error("a buffer of " + target.array.length + " numbers was given " + given.length);
  target.array.set(given); target.needsUpdate = true; storeOf(target);
}
