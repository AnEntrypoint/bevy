'use strict';
const { serve, fnv1a64 } = require('./platform-server.cjs');

let clockAt = 1000000;
const clock = () => clockAt;
const results = [];
const check = (name, cond) => { results.push([name, !!cond]); };

(async () => {
  const { server, port } = await serve(0, clock);
  const base = 'http://127.0.0.1:' + port;
  const call = async (method, path, body) => {
    const res = await fetch(base + path, { method, headers: { 'content-type': 'application/json' }, body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: res.status, body: await res.json() };
  };
  try {
    const ana = await call('POST', '/accounts', { name: 'ana' });
    check('account created', ana.status === 201 && ana.body.name === 'ana');
    check('duplicate name refused', (await call('POST', '/accounts', { name: 'ana' })).status === 409);
    check('bad name refused', (await call('POST', '/accounts', { name: 'x' })).status === 400);
    await call('POST', '/accounts', { name: 'ben' });
    await call('POST', '/accounts', { name: 'guestx', guest: true });
    check('guest flag kept', (await call('GET', '/accounts/guestx')).body.guest === true);

    await call('POST', '/accounts/ana/grant', { amount: 40 });
    const bought = await call('POST', '/purchases', { player: 'ana', item: 'hat' });
    check('purchase takes credits and shows in owns', bought.status === 200 && bought.body.credits === 10 && bought.body.owns.includes('hat'));
    check('once item cannot be bought twice', (await call('POST', '/purchases', { player: 'ana', item: 'hat' })).status === 409);
    check('poor buyer refused', (await call('POST', '/purchases', { player: 'ben', item: 'potion' })).status === 402);
    check('unknown item refused', (await call('POST', '/purchases', { player: 'ana', item: 'crown' })).status === 404);

    await call('POST', '/friends/invite', { from: 'ana', to: 'ben' });
    await call('POST', '/friends/accept', { from: 'ana', to: 'ben' });
    check('friends are mutual', (await call('GET', '/accounts/ben')).body.friends.includes('ana'));

    await call('POST', '/presence', { name: 'ana' });
    check('a player online after presence', (await call('GET', '/online')).body.online.includes('ana'));
    clockAt += 61000;
    check('presence expires after a minute', !(await call('GET', '/online')).body.online.includes('ana'));
    clockAt -= 61000;

    const m1 = await call('POST', '/chat', { channel: 'lobby', from: 'ana', text: 'hello' });
    await call('POST', '/chat', { channel: 'lobby', from: 'ben', text: 'hi' });
    check('say lands in its channel', m1.status === 201 && (await call('GET', '/chat/lobby')).body.messages.length === 2);
    check('channels are listed', (await call('GET', '/channels')).body.channels.includes('lobby'));
    check('only the author can unsay', (await call('POST', '/chat/lobby/unsay', { from: 'ben', id: m1.body.id })).status === 403);
    check('author unsays their message', (await call('POST', '/chat/lobby/unsay', { from: 'ana', id: m1.body.id })).status === 200);
    check('an empty message is refused', (await call('POST', '/chat', { channel: 'lobby', from: 'ana', text: '' })).status === 400);

    await call('POST', '/waiting', { from: 'ana', to: 'ben', text: 'see you at the gate' });
    await call('POST', '/notifications', { to: 'ben', text: 'ana invited you' });
    check('a server notification reaches the player', (await call('GET', '/notifications/ben')).body.notifications[0] === 'ana invited you');

    const mom = await call('POST', '/moments', { player: 'ana', clip: 'win-replay' });
    check('a moment is shared', mom.status === 201 && (await call('GET', '/moments')).body.moments.some((x) => x.id === mom.body.id));

    await call('POST', '/scores', { player: 'ana', board: 'race', score: 40, direction: 'lower' });
    await call('POST', '/scores', { player: 'ana', board: 'race', score: 55, direction: 'lower' });
    await call('POST', '/scores', { player: 'ben', board: 'race', score: 30, direction: 'lower' });
    const race = await call('GET', '/boards/race');
    check('score board keeps the best and sorts by direction', race.body.rows[0].player === 'ben' && race.body.rows[1].score === 40);

    await call('POST', '/achievements', { player: 'ben', id: 'first-win' });
    check('achievement is recorded on the account', (await call('GET', '/accounts/ben')).body.achievements.includes('first-win'));

    await call('POST', '/worlds', { world: 'castle', ageRating: 12 });
    check('publish refused without a cover', (await call('POST', '/worlds/castle/publish')).status === 422);
    await call('POST', '/worlds', { world: 'castle2', cover: 'cover.png', ageRating: 12 });
    const pub = await call('POST', '/worlds/castle2/publish');
    check('publish changes status and lists the mod', pub.body.status === 'published' && (await call('GET', '/mods')).body.mods.some((w) => w.name === 'castle2'));
    check('a published world cannot be published again', (await call('POST', '/worlds/castle2/publish')).status === 409);
    check('unpublish changes status', (await call('POST', '/worlds/castle2/unpublish')).body.status === 'unpublished');
    check('archive and unarchive', (await call('POST', '/worlds/castle2/archive')).body.status === 'archived' && (await call('POST', '/worlds/castle2/unarchive')).body.status === 'unpublished');
    const v = await call('POST', '/worlds/castle2/version', { note: 'new gate' });
    check('versions are numbered', v.body.versions.length === 2 && v.body.versions[1].n === 2);
    check('a review is rated 1-5', (await call('POST', '/worlds/castle2/review', { player: 'ana', stars: 9 })).status === 400);
    await call('POST', '/worlds/castle2/review', { player: 'ana', stars: 4 });
    await call('POST', '/worlds/castle2/review', { player: 'ben', stars: 2 });
    await call('POST', '/worlds/castle2/like', { player: 'ana' });
    const liked = await call('POST', '/worlds/castle2/like', { player: 'ana' });
    check('reviews average and likes count once per player', liked.body.likes === 1 && liked.body.rating === 3);

    await call('POST', '/accounts', { name: 'cy' });
    check('rename moves the account', (await call('POST', '/accounts/cy/rename', { to: 'cyrus' })).status === 200 && (await call('GET', '/accounts/cyrus')).status === 200);
    check('rename to a taken name refused', (await call('POST', '/accounts/cyrus/rename', { to: 'ana' })).status === 409);
    check('friends follow a rename', (await call('POST', '/accounts/ben/rename', { to: 'benny' })).status === 200 && (await call('GET', '/accounts/ana')).body.friends.includes('benny'));
    const party = await call('POST', '/party', { leader: 'ana' });
    await call('POST', '/party/' + party.body.id + '/join', { player: 'benny' });
    await call('POST', '/party/' + party.body.id + '/leave', { player: 'benny' });
    check('a party holds its members and loses one who leaves', (await call('GET', '/party/' + party.body.id)).body.members.join() === 'ana');
    await call('POST', '/guilds', { name: 'owls', leader: 'ana' });
    check('a guild takes a new member', (await call('POST', '/guilds/owls/join', { player: 'benny' })).body.members.join() === 'ana,benny');
    check('a second guild with the same name is refused', (await call('POST', '/guilds', { name: 'owls', leader: 'benny' })).status === 409);
    await call('POST', '/trophies', { player: 'ana', id: 'first-win', tier: 'gold' });
    check('a trophy is recorded with its tier on the account', (await call('GET', '/accounts/ana')).body.trophies['first-win'] === 'gold');
    await call('POST', '/worlds/castle2/design', { text: 'gate first' });
    await call('POST', '/worlds/castle2/design', { text: 'gate and moat' });
    const hist = await call('GET', '/worlds/castle2/history');
    check('design edits keep a numbered history', hist.body.history.length === 2 && hist.body.history[1].text === 'gate and moat');
    const back = await call('POST', '/presence', { name: 'benny' });
    check('a waiting note is delivered when its player comes online', back.body.waiting.length === 1 && back.body.waiting[0].text === 'see you at the gate');
    check('a delivered note is not delivered twice', (await call('POST', '/presence', { name: 'benny' })).body.waiting.length === 0);
    const vox = await call('POST', '/trophies', { player: 'ana', id: 'crown', tier: 'gold', voxels: ['.##.', '####', '.##.'] });
    check('a voxel trophy file is stored', vox.status === 201);
    check('a voxel trophy with ragged rows is refused', (await call('POST', '/trophies', { player: 'ana', id: 'bad', voxels: ['##', '#'] })).status === 400);
    check('a voxel trophy file reads back its rows', (await call('GET', '/trophies/ana/crown')).body.voxels.length === 3);
    const cdnBytes = Buffer.from('tree-model-bytes');
    const cdnName = fnv1a64(cdnBytes) + '.glb';
    const up = await call('POST', '/cdn', { name: cdnName, data: cdnBytes.toString('base64') });
    check('an asset is uploaded under its content hash', up.status === 201 && up.body.bytes === cdnBytes.length);
    const down = await call('GET', '/cdn/' + cdnName);
    check('the CDN returns the uploaded bytes', Buffer.from(down.body.data, 'base64').equals(cdnBytes));
    check('an asset whose bytes do not match its name is refused', (await call('POST', '/cdn', { name: cdnName, data: Buffer.from('other').toString('base64') })).status === 422);
    check('an asset with a disallowed extension is refused', (await call('POST', '/cdn', { name: cdnName.replace('.glb', '.exe'), data: cdnBytes.toString('base64') })).status === 400);
  } finally {
    server.close();
  }
  const failed = results.filter(([, ok]) => !ok);
  for (const [name, ok] of results) process.stdout.write((ok ? 'PASS ' : 'FAIL ') + name + '\n');
  process.stdout.write(failed.length === 0 ? 'PLATFORM_SERVER_PASS ' + results.length + '\n' : 'PLATFORM_SERVER_FAIL ' + failed.length + '\n');
  process.exit(failed.length === 0 ? 0 : 1);
})().catch((e) => { process.stdout.write('PLATFORM_SERVER_FAIL ' + e.stack + '\n'); process.exit(1); });
