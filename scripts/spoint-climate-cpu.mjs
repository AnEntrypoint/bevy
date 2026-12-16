import path from 'node:path';

const src = process.env.SPOINT_SRC || '/workspace/spoint/packages/mapspinner/src';
const { createAnchorField } = await import(path.join(src, 'anchor-field.js'));
const dir = JSON.parse(process.argv[2]);
const seed = Number(process.argv[3] || 1337);
const af = createAnchorField({ seed });
const norm = Math.hypot(dir[0], dir[1], dir[2]);
const d = dir.map((c) => c / norm);
const { face, fu, fv } = af.dirToFaceUV(d);
const s = af.sampleUV(face, fu, fv, 7);
process.stdout.write(JSON.stringify({ face, fu, fv, temp: s.temp, humidity: s.humidity, seaBias: s.seaBias, elevAmp: s.elevAmp }) + '\n');
