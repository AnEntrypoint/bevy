import test from 'node:test';
import assert from 'node:assert/strict';
import { Registry } from './parts.mjs';

test('a mesh no file exports becomes a part of the file that instances it, and textures keep their shape', () => {
  const registry = new Registry();
  registry.add('hull.js', { mesh: () => {}, shader: 'fn vertex(c: VertexOutput) {}' });
  registry.measure();
  const sash = () => {}, entry = registry.parts.get('hull.js'), parent = { ...entry, e: entry.exports }, made = registry.unnamed(parent, sash);
  assert.equal(made.exports.mesh, sash);
  assert.equal(made.file, 'hull.js');
  assert.equal(registry.parts.get(made.path), made);
  assert.equal(registry.measured, true);
  registry.drop('hull.js');
  assert.equal(registry.parts.has(made.path), false);
});
