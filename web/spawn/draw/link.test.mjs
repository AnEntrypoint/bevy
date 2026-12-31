import test from 'node:test';
import assert from 'node:assert/strict';
import { World } from './link.mjs';

const types = (item) => item.params.map((p) => p.type).join();

test('two library files that say one function name keep their own, and the listed one is what others get', () => {
  for (const order of [['edges', 'light'], ['light', 'edges']]) {
    const world = new World({ accessor: () => null });
    const files = {
      edges: () => world.add('lib/frame/edges.js', ['fn edged_(at: vec2i, by: f32) -> vec4f { return vec4f(by); }'], { listed: ['edged_'] }),
      light: () => world.add('lib/light/light.js', ['fn edged_(a: vec3f, b: vec3f) -> vec3f { return a + b; } fn lights_(a: vec3f) -> vec3f { return edged_(a, a); }']),
    };
    const made = Object.fromEntries(order.map((name) => [name, files[name]()]));
    const frame = world.add('lib/frame/frame.js', ['fn finished_(at: vec2i) -> vec4f { return edged_(at, 1.0); }']);
    assert.equal(types(world.findOf('edged_', frame, null)), 'vec2i,f32', order.join());
    assert.equal(types(world.findOf('edged_', made.light, null)), 'vec3f,vec3f', order.join());
  }
});

test('a word of the game replaces a listed library word only when it takes the same things', () => {
  for (const [mine, wanted] of [['fn edged_(a: vec3f, b: vec3f) -> vec3f { return a + b; }', 'lib/frame/edges.js'], ['fn edged_(at: vec2i, by: f32) -> vec4f { return vec4f(); }', 'light/light.js']]) {
    const world = new World({ accessor: () => null });
    world.add('lib/frame/edges.js', ['fn edged_(at: vec2i, by: f32) -> vec4f { return vec4f(by); }'], { listed: ['edged_'] });
    const light = world.add('light/light.js', [mine]);
    const frame = world.add('lib/frame/frame.js', ['fn finished_(at: vec2i) -> vec4f { return edged_(at, 1.0); }']);
    assert.equal(world.findOf('edged_', frame, null).file.path, wanted);
    assert.equal(world.findOf('edged_', light, null).file.path, 'light/light.js');
  }
});
