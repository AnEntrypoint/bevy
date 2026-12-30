# Where each API the corpus games use is provided

Written by `node scripts/spawn/support.mjs <game dir>...`; do not edit it by hand. An API is an import from outside the game's own files, or a name of Spawn's reference that a reached game script reads as a global or as a member of one (of `ctx` on Spawn 6). native: bevy's runtime provides it. library: only Spawn's library, copied from the game's download, provides it. shim: only code of the converter names it. away: it needs Spawn's own servers. missing: nothing provides it. Members are matched by name, so native says the runtime names it, not that its behaviour was compared with Spawn.

Games: game-25 (Spawn 6), game-28 (Spawn 6), bush-doof (Spawn 6), game-68 (Spawn 7), game-70 (Spawn 7), game-71 (Spawn 7), wild-walkers (Spawn 7).

| Spawn | native | library | shim | away | missing | all |
|---|---|---|---|---|---|---|
| 7 | 61 | 119 | 0 | 0 | 0 | 180 |
| 6 | 153 | 0 | 0 | 0 | 0 | 153 |

| Spawn | API | Class | Games |
|---|---|---|---|
| 7 | avatar/acts.js act | library | wild-walkers |
| 7 | avatar/corner.js SENDS | library | game-70 |
| 7 | avatar/crowd.js takes | library | game-70 |
| 7 | avatar/dressed.js SAYS | library | game-70 |
| 7 | avatar/fewer.js fewer | library | game-70 |
| 7 | avatar/firsts.js firstMade | library | game-70 |
| 7 | avatar/font.js blocksOf | library | game-70 |
| 7 | avatar/inks.js aparts | library | game-70 |
| 7 | avatar/inks.js CLOTH | library | game-70 |
| 7 | avatar/inks.js GLOW | library | game-70 |
| 7 | avatar/inks.js HAIR | library | game-70 |
| 7 | avatar/inks.js listed | library | game-70 |
| 7 | avatar/inks.js NODARK | library | game-70 |
| 7 | avatar/inks.js NODEEP | library | game-70 |
| 7 | avatar/inks.js NOLIGHT | library | game-70 |
| 7 | avatar/inks.js pixelLab | library | game-70 |
| 7 | avatar/inks.js pixelRgb | library | game-70 |
| 7 | avatar/inks.js pixelTone | library | game-70 |
| 7 | avatar/inks.js SKIN | library | game-70 |
| 7 | avatar/layers.js person | library | game-70 |
| 7 | avatar/limbof.js jointOf | library | game-70 |
| 7 | avatar/marks.js markAt | library | game-70 |
| 7 | avatar/marks.js markInSquares | library | game-70 |
| 7 | avatar/marks.js markTakes | library | game-70 |
| 7 | avatar/marksquares.js markSquare | library | game-70 |
| 7 | avatar/marksquares.js markSquares | library | game-70 |
| 7 | avatar/motion.js PERSON | library | wild-walkers |
| 7 | avatar/person.js * | library | game-70 |
| 7 | avatar/person.js BI | library | game-70 |
| 7 | avatar/person.js BONES | library | game-70 |
| 7 | avatar/person.js FACE_BIT | library | game-70 |
| 7 | avatar/person.js faceBlock | library | game-70 |
| 7 | avatar/person.js FI | library | game-70 |
| 7 | avatar/person.js HANGS | library | game-70 |
| 7 | avatar/person.js MARK_ON | library | game-70 |
| 7 | avatar/person.js MATTER | library | game-70 |
| 7 | avatar/person.js MAW | library | game-70 |
| 7 | avatar/person.js NB | library | game-70 |
| 7 | avatar/person.js PRINTS | library | game-70 |
| 7 | avatar/person.js read | library | game-70 |
| 7 | avatar/person.js shares | library | game-70 |
| 7 | avatar/person.js TALL | library | game-70 |
| 7 | avatar/person.js toneOn | library | game-70 |
| 7 | avatar/person.js TRIM | library | game-70 |
| 7 | avatar/plans.js stoodIn | library | game-70 |
| 7 | avatar/prints.js avatarBlot | library | game-70 |
| 7 | avatar/prints.js avatarFlower | library | game-70 |
| 7 | avatar/prints.js avatarHash | library | game-70 |
| 7 | avatar/prints.js avatarHeart | library | game-70 |
| 7 | avatar/prints.js avatarPlain | library | game-70 |
| 7 | avatar/prints.js avatarPrint | library | game-70 |
| 7 | avatar/prints.js avatarStar | library | game-70 |
| 7 | avatar/soft.js hangsOn | library | game-70 |
| 7 | avatar/soft.js RIGGED | library | game-70 |
| 7 | avatar/soft.js softens | library | game-70 |
| 7 | avatar/words.js * | library | game-70 |
| 7 | avatar/words.js beardOf | library | game-70 |
| 7 | avatar/words.js FACED | library | game-70 |
| 7 | frame/surfaces.js * | library | game-70 |
| 7 | gloss/gloss.js * | library | game-70 |
| 7 | gloss/grain.js * | library | game-70 |
| 7 | hands/hands.js hand | library | wild-walkers |
| 7 | land/land.js height | library | game-70 |
| 7 | land/words.js LAND | library | game-70 |
| 7 | lib/lens.mjs boxOf | library | game-70 |
| 7 | lib/lens.mjs lensOf | library | game-70 |
| 7 | lib/lens.mjs lookOf | library | game-70 |
| 7 | lib/viewer.mjs bent | library | game-70 |
| 7 | lib/viewer.mjs own | library | game-70 |
| 7 | light/now.js affords | library | game-70 |
| 7 | light/now.js BOXES | library | game-70 |
| 7 | light/now.js dear | library | game-70 |
| 7 | light/now.js FARS | library | game-70 |
| 7 | light/now.js FOLLOWED | library | game-70 |
| 7 | light/now.js gathers | library | game-70 |
| 7 | light/now.js linear | library | game-70 |
| 7 | light/now.js OVERS | library | game-70 |
| 7 | light/now.js plane | library | game-70 |
| 7 | light/now.js ringNow | library | game-70 |
| 7 | light/now.js SHADES | library | game-70 |
| 7 | light/now.js shone | library | game-70 |
| 7 | light/now.js shortLine | library | game-70 |
| 7 | light/now.js SKIES | library | game-70 |
| 7 | light/now.js SUNS | library | game-70 |
| 7 | light/now.js through | library | game-70 |
| 7 | light/now.js TOPS | library | game-70 |
| 7 | light/now.js WORDS | library | game-70 |
| 7 | light/skies.js DISC | library | game-70 |
| 7 | light/stirred.js ABOVE | library | game-70 |
| 7 | light/stirred.js DEEP | library | game-70 |
| 7 | light/stirred.js FOOT | library | game-70 |
| 7 | light/stirred.js inDepth | library | game-70 |
| 7 | light/stirred.js MOVES | library | game-70 |
| 7 | light/stirred.js OVER | library | game-70 |
| 7 | light/stirred.js OVER_MORE | library | game-70 |
| 7 | light/stirred.js OVER_PX | library | game-70 |
| 7 | light/stirred.js partsText | library | game-70 |
| 7 | light/stirred.js restsText | library | game-70 |
| 7 | light/stirred.js SQUARE | library | game-70 |
| 7 | light/stirred.js squareText | library | game-70 |
| 7 | light/stirred.js WIDES | library | game-70 |
| 7 | mesh/mesh.js build | library | game-70, wild-walkers |
| 7 | mesh/mesh.js material | library | wild-walkers |
| 7 | motion/motion.js counts | library | game-70 |
| 7 | motion/motion.js footsteps | library | wild-walkers |
| 7 | motion/motion.js motion | library | wild-walkers |
| 7 | motion/motion.js play | library | wild-walkers |
| 7 | motion/motion.js pose | library | game-70, wild-walkers |
| 7 | motion/motion.js stop | library | wild-walkers |
| 7 | motion/move.js move | library | game-70, game-71 |
| 7 | motion/skin.js * | library | game-70 |
| 7 | motion/skin.js home | library | game-70 |
| 7 | motion/skin.js listed | library | game-70 |
| 7 | physics/share.js own | library | game-71 |
| 7 | ray/ray.js raycast | library | game-71 |
| 7 | sound/core.js context | library | game-71 |
| 7 | sound/core.js output | library | game-71 |
| 7 | sound/sound.js sound | library | game-70, wild-walkers |
| 7 | sound/sound.js speaker | library | game-70 |
| 7 | AudioContext | native | game-68 |
| 7 | avatar/person.js clamp | native | game-70 |
| 7 | avatar/person.js hashOf | native | game-70 |
| 7 | avatar/person.js pack8 | native | game-70 |
| 7 | avatar/person.js smooth | native | game-70 |
| 7 | avatar/person.js unpack8 | native | game-70 |
| 7 | canvas | native | game-68, game-70, game-71, wild-walkers |
| 7 | canvas.height | native | game-68, game-70, game-71, wild-walkers |
| 7 | canvas.safeArea | native | game-68, game-70, wild-walkers |
| 7 | canvas.style | native | game-68 |
| 7 | canvas.width | native | game-68, game-70, game-71, wild-walkers |
| 7 | changed | native | game-70, wild-walkers |
| 7 | Date | native | game-68, game-70, game-71, wild-walkers |
| 7 | Date.now | native | game-68, game-70, game-71, wild-walkers |
| 7 | destroy | native | game-68, game-70, game-71, wild-walkers |
| 7 | detail | native | game-70, wild-walkers |
| 7 | files | native | game-68, game-71 |
| 7 | files.bytes | native | game-68, game-71 |
| 7 | files.list | native | game-68 |
| 7 | files.open | native | game-68 |
| 7 | files.save | native | game-68 |
| 7 | Float64Array | native | game-70, game-71, wild-walkers |
| 7 | gone | native | game-70 |
| 7 | gpu | native | game-68, game-70, game-71, wild-walkers |
| 7 | gpu.readBuffer | native | game-71 |
| 7 | gpu.writeBuffer | native | game-70, game-71, wild-walkers |
| 7 | gpu.writeTexture | native | game-68 |
| 7 | haptic | native | game-70 |
| 7 | having | native | game-68, game-70, game-71, wild-walkers |
| 7 | lib/sentence.mjs sentence | native | game-70 |
| 7 | mainCamera | native | game-70, game-71, wild-walkers |
| 7 | mainCamera.at | native | game-70, wild-walkers |
| 7 | mainCamera.rotation | native | game-70, game-71, wild-walkers |
| 7 | me | native | game-68, game-70, game-71, wild-walkers |
| 7 | me.builds | native | game-68, game-70, wild-walkers |
| 7 | me.fov | native | game-70, wild-walkers |
| 7 | me.god | native | game-70 |
| 7 | me.reduceMotion | native | game-70, wild-walkers |
| 7 | near | native | game-70 |
| 7 | noise/noise.js noise2 | native | game-70, wild-walkers |
| 7 | on | native | game-68, game-70, game-71, wild-walkers |
| 7 | page | native | game-70, wild-walkers |
| 7 | page.moment | native | game-70, wild-walkers |
| 7 | pointer | native | game-68, game-70, game-71, wild-walkers |
| 7 | pointer.buttons | native | game-68, game-71 |
| 7 | pointer.down | native | game-68, game-71 |
| 7 | pointer.dx | native | game-68, game-70, game-71 |
| 7 | pointer.dy | native | game-68, game-70, game-71 |
| 7 | pointer.touch | native | game-68, game-70, game-71, wild-walkers |
| 7 | pointer.wheel | native | game-68, wild-walkers |
| 7 | pointers | native | game-68, game-71 |
| 7 | pointers.length | native | game-68, game-71 |
| 7 | room | native | game-68, game-70 |
| 7 | room.build | native | game-68, game-70 |
| 7 | spawn | native | game-68, game-70, game-71, wild-walkers |
| 7 | time | native | game-68, game-70, wild-walkers |
| 7 | time.now | native | game-68, game-70, wild-walkers |
| 7 | WeakMap | native | game-68, game-70, wild-walkers |
| 7 | WeakSet | native | wild-walkers |
| 7 | Worker | native | game-70, wild-walkers |
| 7 | worldPosition | native | game-70 |
| 6 | builtin/lighting sunDirection | native | game-25, game-28 |
| 6 | builtin/lighting sunRadiance | native | game-25, game-28 |
| 6 | builtin/math stepAngle | native | bush-doof, game-25, game-28 |
| 6 | builtin/postfx chromaticAberration | native | bush-doof |
| 6 | builtin/postfx grade | native | bush-doof, game-25, game-28 |
| 6 | builtin/postfx grain | native | game-25, game-28 |
| 6 | builtin/postfx vignette | native | bush-doof, game-25, game-28 |
| 6 | builtin/three AdditiveBlending | native | bush-doof |
| 6 | builtin/three DoubleSide | native | bush-doof |
| 6 | builtin/three FrontSide | native | bush-doof |
| 6 | builtin/three MeshBasicNodeMaterial | native | bush-doof |
| 6 | builtin/three MeshStandardNodeMaterial | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl abs | native | bush-doof, game-25 |
| 6 | builtin/tsl atan | native | bush-doof |
| 6 | builtin/tsl atan2 | native | bush-doof |
| 6 | builtin/tsl attribute | native | bush-doof |
| 6 | builtin/tsl audioLevel | native | bush-doof |
| 6 | builtin/tsl audioSpectrum | native | bush-doof |
| 6 | builtin/tsl cameraPosition | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl cameraViewMatrix | native | bush-doof |
| 6 | builtin/tsl clamp | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl color | native | game-28 |
| 6 | builtin/tsl cos | native | bush-doof |
| 6 | builtin/tsl cross | native | bush-doof, game-25 |
| 6 | builtin/tsl dot | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl exp | native | bush-doof |
| 6 | builtin/tsl float | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl floor | native | bush-doof |
| 6 | builtin/tsl fract | native | bush-doof |
| 6 | builtin/tsl fwidth | native | bush-doof |
| 6 | builtin/tsl hash | native | game-25, game-28 |
| 6 | builtin/tsl If | native | bush-doof |
| 6 | builtin/tsl length | native | bush-doof |
| 6 | builtin/tsl log | native | bush-doof |
| 6 | builtin/tsl Loop | native | bush-doof |
| 6 | builtin/tsl max | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl min | native | bush-doof |
| 6 | builtin/tsl mix | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl modelWorldMatrix | native | bush-doof, game-25 |
| 6 | builtin/tsl mx_noise_float | native | bush-doof |
| 6 | builtin/tsl mx_worley_noise_float | native | bush-doof |
| 6 | builtin/tsl normalize | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl normalLocal | native | bush-doof |
| 6 | builtin/tsl normalView | native | bush-doof |
| 6 | builtin/tsl normalWorld | native | bush-doof |
| 6 | builtin/tsl oneMinus | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl PI | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl positionGeometry | native | bush-doof |
| 6 | builtin/tsl positionLocal | native | bush-doof, game-25 |
| 6 | builtin/tsl positionView | native | bush-doof |
| 6 | builtin/tsl positionWorld | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl pow | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl round | native | game-25 |
| 6 | builtin/tsl sceneDepth | native | bush-doof |
| 6 | builtin/tsl select | native | bush-doof, game-25 |
| 6 | builtin/tsl sin | native | bush-doof |
| 6 | builtin/tsl smoothstep | native | bush-doof |
| 6 | builtin/tsl step | native | bush-doof |
| 6 | builtin/tsl time | native | bush-doof |
| 6 | builtin/tsl uv | native | bush-doof, game-25 |
| 6 | builtin/tsl varying | native | bush-doof |
| 6 | builtin/tsl vec2 | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl vec3 | native | bush-doof, game-25, game-28 |
| 6 | builtin/tsl vec4 | native | bush-doof, game-25 |
| 6 | builtin/tween animate | native | bush-doof |
| 6 | ctx.after | native | bush-doof |
| 6 | ctx.albedo | native | bush-doof, game-25 |
| 6 | ctx.attribute | native | bush-doof |
| 6 | ctx.cancel | native | bush-doof |
| 6 | ctx.canvas | native | game-25 |
| 6 | ctx.color | native | bush-doof, game-25, game-28 |
| 6 | ctx.destroy | native | bush-doof |
| 6 | ctx.device | native | bush-doof |
| 6 | ctx.device.class | native | bush-doof |
| 6 | ctx.device.coarse | native | bush-doof |
| 6 | ctx.device.quality | native | bush-doof |
| 6 | ctx.emissive | native | bush-doof, game-25 |
| 6 | ctx.emit | native | bush-doof |
| 6 | ctx.files | native | bush-doof, game-25 |
| 6 | ctx.files.read | native | bush-doof, game-25 |
| 6 | ctx.getObject | native | bush-doof |
| 6 | ctx.instance | native | bush-doof |
| 6 | ctx.instances | native | bush-doof |
| 6 | ctx.log | native | bush-doof |
| 6 | ctx.metalness | native | bush-doof, game-25 |
| 6 | ctx.notifyDm | native | game-25 |
| 6 | ctx.now | native | bush-doof, game-25 |
| 6 | ctx.on | native | bush-doof |
| 6 | ctx.param | native | bush-doof, game-25 |
| 6 | ctx.params.kind | native | game-25 |
| 6 | ctx.params.layer | native | bush-doof |
| 6 | ctx.params.parts | native | bush-doof |
| 6 | ctx.params.sides | native | bush-doof |
| 6 | ctx.place | native | bush-doof, game-25, game-28 |
| 6 | ctx.place.atmosphere | native | bush-doof |
| 6 | ctx.place.defaultSpawnPoint | native | game-25 |
| 6 | ctx.place.gravity | native | bush-doof, game-25, game-28 |
| 6 | ctx.place.id | native | game-25 |
| 6 | ctx.place.objects | native | bush-doof, game-25 |
| 6 | ctx.place.players | native | bush-doof, game-25 |
| 6 | ctx.place.state | native | bush-doof, game-25 |
| 6 | ctx.place.terrain | native | bush-doof, game-25 |
| 6 | ctx.player | native | bush-doof, game-25, game-28 |
| 6 | ctx.player.id | native | bush-doof, game-25, game-28 |
| 6 | ctx.proposePurchase | native | bush-doof |
| 6 | ctx.quality | native | bush-doof, game-25 |
| 6 | ctx.query | native | bush-doof, game-25 |
| 6 | ctx.random | native | bush-doof, game-25, game-28 |
| 6 | ctx.roughness | native | bush-doof, game-25 |
| 6 | ctx.scatter | native | game-25, game-28 |
| 6 | ctx.scatter.far | native | game-28 |
| 6 | ctx.scatter.position | native | game-25, game-28 |
| 6 | ctx.scene | native | bush-doof, game-25, game-28 |
| 6 | ctx.self | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.anim | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.bones | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.children | native | bush-doof |
| 6 | ctx.self.controller | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.effectiveScale | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.feetPosition | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.grounded | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.hideLocalPlayer | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.id | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.liquid | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.mixer | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.model | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.parent | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.physics | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.rotation | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.session | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.sprite | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.state | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.target | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.velocity | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.view | native | bush-doof, game-25, game-28 |
| 6 | ctx.self.worldFeetPosition | native | bush-doof |
| 6 | ctx.self.yaw | native | bush-doof, game-25, game-28 |
| 6 | ctx.session | native | game-25 |
| 6 | ctx.sleep | native | bush-doof, game-25, game-28 |
| 6 | ctx.smooth | native | bush-doof, game-25 |
| 6 | ctx.spawn | native | bush-doof |
| 6 | ctx.state | native | bush-doof |
| 6 | ctx.terrain | native | bush-doof |
| 6 | ctx.terrain.heightAt | native | bush-doof |
| 6 | ctx.texture | native | game-25 |
| 6 | ctx.view | native | bush-doof |
| 6 | ctx.view.fps | native | bush-doof |
| 6 | ctx.world | native | bush-doof, game-25, game-28 |
| 6 | ctx.world.assets | native | bush-doof, game-25, game-28 |
| 6 | ctx.world.camera | native | game-25 |
| 6 | ctx.world.files | native | game-25 |
| 6 | ctx.world.places | native | game-25 |
| 6 | ctx.world.state | native | bush-doof, game-25 |
