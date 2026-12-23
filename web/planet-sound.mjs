const VOICES_MAX = 48
const FIRE_TICK_S = 0.12

export function createPlanetSound(scope = globalThis) {
  let context = null
  let master = null
  let noise = null
  let voices = 0
  let hearth = null

  const open = () => {
    if (context) {
      if (context.state === 'suspended') context.resume().catch(() => {})
      return
    }
    const Context = scope.AudioContext || scope.webkitAudioContext
    if (!Context) return
    context = new Context()
    const limiter = context.createDynamicsCompressor()
    limiter.threshold.value = -14
    limiter.ratio.value = 6
    limiter.release.value = 0.18
    master = context.createGain()
    master.gain.value = 0.8
    master.connect(limiter).connect(context.destination)
    noise = context.createBuffer(1, context.sampleRate * 2, context.sampleRate)
    const data = noise.getChannelData(0)
    for (let i = 0; i < data.length; i++) data[i] = Math.random() * 2 - 1
  }

  const awake = () => context !== null && context.state === 'running'

  const seat = (pan, length, distance) => {
    const gain = context.createGain()
    const air = context.createBiquadFilter()
    air.type = 'lowpass'
    air.frequency.value = 900 + 15000 * distance
    gain.connect(air)
    if (context.createStereoPanner) {
      const side = context.createStereoPanner()
      side.pan.value = pan
      air.connect(side).connect(master)
    } else {
      air.connect(master)
    }
    voices += 1
    setTimeout(() => {
      voices -= 1
      air.disconnect()
      gain.disconnect()
    }, (length + 0.4) * 1000)
    return gain
  }

  const shaped = (at, attack, length, level) => {
    const gain = context.createGain()
    gain.gain.setValueAtTime(0.0001, at)
    gain.gain.exponentialRampToValueAtTime(Math.max(level, 0.0002), at + attack)
    gain.gain.exponentialRampToValueAtTime(0.0001, at + attack + length)
    return gain
  }

  const burst = (out, at, length, frequency, q, level, type = 'bandpass', sweep = 1) => {
    const source = context.createBufferSource()
    const filter = context.createBiquadFilter()
    const gain = shaped(at, 0.0012, length, level)
    source.buffer = noise
    source.playbackRate.value = 0.85 + Math.random() * 0.3
    filter.type = type
    filter.frequency.setValueAtTime(frequency, at)
    filter.frequency.exponentialRampToValueAtTime(Math.max(30, frequency * sweep), at + length)
    filter.Q.value = q
    source.connect(filter).connect(gain).connect(out)
    source.start(at, Math.random() * 1.5, length + 0.05)
  }

  const tone = (out, at, frequency, length, level, drop = 1) => {
    const source = context.createOscillator()
    const gain = shaped(at, 0.0015, length, level)
    source.frequency.setValueAtTime(frequency, at)
    source.frequency.exponentialRampToValueAtTime(Math.max(20, frequency * drop), at + length)
    source.connect(gain).connect(out)
    source.start(at)
    source.stop(at + length + 0.05)
  }

  const WOOD_MODES = [[1, 1], [2.57, 0.5], [4.95, 0.24], [7.9, 0.1]]
  const STONE_MODES = [[1, 1], [2.76, 0.6], [5.4, 0.34], [8.93, 0.2]]

  const strike = (out, at, body) => {
    const hard = Math.min(1, body.toughness / 170)
    const spread = 0.94 + Math.random() * 0.12
    burst(out, at, 0.012, 2600 + 3600 * hard, 0.8, 0.5, 'highpass')
    burst(out, at, 0.05 + 0.05 * (1 - hard), 700 + 2300 * hard, 1.1, 0.5)
    if (body.fibre) {
      const root = (110 + body.density * 0.14) * spread
      for (const [ratio, level] of WOOD_MODES) tone(out, at, root * ratio, 0.13 / Math.sqrt(ratio), 0.36 * level, 0.82)
      burst(out, at + 0.01, 0.1, 380 * spread, 2.4, 0.4)
      if (body.fibrous > 0.6) burst(out, at + 0.03, 0.12, 2100, 0.7, 0.07)
    } else {
      const root = (540 + 760 * body.brittle) * spread
      for (const [ratio, level] of STONE_MODES) tone(out, at, root * ratio * (0.995 + Math.random() * 0.01), 0.09 + 0.11 * body.brittle, 0.13 * level)
      for (let i = 0; i < 5; i++) burst(out, at + 0.05 + Math.random() * 0.35, 0.012, 2600 + Math.random() * 3800, 5, 0.09 * Math.random())
    }
  }

  const crack = (out, at, body) => {
    const count = body.fibre ? 26 : 16
    for (let i = 0; i < count; i++) {
      const when = at + Math.random() * Math.random() * 0.6
      if (body.fibre) {
        burst(out, when, 0.01 + Math.random() * 0.035, 650 + Math.random() * 2600, 3.5, 0.1 + 0.45 * Math.random())
        if (i % 5 === 0) tone(out, when, 95 + Math.random() * 130, 0.15, 0.2, 0.7)
      } else {
        burst(out, when, 0.015 + Math.random() * 0.05, 1200 + Math.random() * 3900, 2, 0.08 + 0.32 * Math.random())
      }
    }
    burst(out, at, 0.35, 170, 0.7, 0.6, 'lowpass')
  }

  const creak = (out, at, body) => {
    const length = 1.1 + Math.random() * 0.5
    let when = at
    let gap = 0.05
    while (when < at + length) {
      const run = (when - at) / length
      burst(out, when, 0.018, (320 + 420 * run) * (0.95 + Math.random() * 0.1), 14, 0.16 + 0.3 * run)
      burst(out, when, 0.012, (980 + 900 * run) * (0.95 + Math.random() * 0.1), 11, 0.05 + 0.14 * run)
      when += gap
      gap = 0.05 - 0.038 * run + Math.random() * 0.012
    }
    if (body.fibrous > 0.5) burst(out, at + length * 0.6, 0.5, 1700, 0.8, 0.05, 'bandpass', 0.5)
  }

  const crash = (out, at, body) => {
    tone(out, at, 66, 0.42, 0.62, 0.55)
    burst(out, at, 0.55, 230, 0.6, 0.75, 'lowpass', 0.45)
    if (body.fibre) {
      burst(out, at + 0.02, 0.9, 3100, 0.5, 0.17, 'bandpass', 0.6)
      for (let i = 0; i < 12; i++) burst(out, at + 0.03 + Math.random() * 0.55, 0.02, 900 + Math.random() * 2600, 4, 0.16 * Math.random())
      tone(out, at + 0.19, 82, 0.2, 0.25, 0.7)
    } else {
      for (let i = 0; i < 18; i++) burst(out, at + Math.random() * 0.8, 0.02 + Math.random() * 0.03, 700 + Math.random() * 3000, 3, 0.25 * Math.random())
    }
  }

  const hiss = (out, at) => {
    burst(out, at, 1.7, 5200, 0.4, 0.3, 'highpass', 0.6)
    burst(out, at, 0.6, 1900, 0.7, 0.2, 'bandpass', 0.6)
  }

  const RECIPES = { strike: [strike, 0.7], crack: [crack, 1.2], creak: [creak, 2], crash: [crash, 1.6], hiss: [hiss, 2] }

  const play = (kind, toughness, brittle, fibrous, density, fibre, level, pan) => {
    const recipe = RECIPES[kind]
    if (!recipe || !awake() || voices >= VOICES_MAX || level < 0.02) return false
    const [make, length] = recipe
    const out = seat(pan, length, level)
    out.gain.value = level
    make(out, context.currentTime + 0.005, { toughness, brittle, fibrous, density, fibre: fibre > 0.5 })
    return true
  }

  const quiet = () => {
    if (!hearth) return
    clearInterval(hearth.timer)
    hearth.gain.gain.setTargetAtTime(0, context.currentTime, 0.25)
    const { sources, gain } = hearth
    hearth = null
    setTimeout(() => {
      sources.forEach((source) => source.stop())
      gain.disconnect()
    }, 1500)
  }

  const crackle = () => {
    if (!hearth || !awake()) return
    const now = context.currentTime
    hearth.next = Math.max(hearth.next, now)
    while (hearth.next < now + FIRE_TICK_S * 1.5) {
      const loud = Math.random() ** 4
      burst(hearth.gain, hearth.next, 0.003 + Math.random() * 0.012, 1400 + Math.random() * 5200, 2.6, 0.12 + 1.1 * loud, 'highpass')
      if (loud > 0.4) tone(hearth.gain, hearth.next, 180 + Math.random() * 220, 0.04, 0.4 * loud, 0.6)
      hearth.next += -Math.log(1 - Math.random()) * 0.09 / (0.35 + hearth.level)
    }
  }

  const kindle = () => {
    const gain = context.createGain()
    gain.gain.value = 0
    const side = context.createStereoPanner ? context.createStereoPanner() : null
    if (side) gain.connect(side).connect(master)
    else gain.connect(master)
    const sources = [[210, 0.55, 0.31], [620, 0.16, 0.77]].map(([frequency, level, rate]) => {
      const source = context.createBufferSource()
      const filter = context.createBiquadFilter()
      const swell = context.createGain()
      const drift = context.createOscillator()
      const depth = context.createGain()
      source.buffer = noise
      source.loop = true
      filter.type = 'lowpass'
      filter.frequency.value = frequency
      swell.gain.value = level
      drift.frequency.value = rate
      depth.gain.value = level * 0.35
      drift.connect(depth).connect(swell.gain)
      source.connect(filter).connect(swell).connect(gain)
      source.start()
      drift.start()
      return { stop: () => { source.stop(); drift.stop() } }
    })
    hearth = { gain, side, sources, level: 0, next: context.currentTime, timer: setInterval(crackle, FIRE_TICK_S * 1000) }
  }

  const fire = (level, pan) => {
    if (level <= 0.01 || !awake()) {
      quiet()
      return
    }
    if (!hearth) kindle()
    hearth.level = level
    hearth.gain.gain.setTargetAtTime(Math.min(0.55, level * 0.55), context.currentTime, 0.3)
    if (hearth.side) hearth.side.pan.setTargetAtTime(pan, context.currentTime, 0.2)
  }

  const listen = () => {
    const wake = () => open()
    for (const kind of ['pointerdown', 'keydown', 'touchend']) scope.addEventListener(kind, wake, { passive: true })
    return () => {
      for (const kind of ['pointerdown', 'keydown', 'touchend']) scope.removeEventListener(kind, wake)
    }
  }

  return { play, fire, open, listen }
}

export function installPlanetSound(scope = globalThis) {
  if (!scope.__planetSound) {
    const sound = createPlanetSound(scope)
    sound.listen()
    scope.__planetSound = sound
  }
  return scope.__planetSound
}
