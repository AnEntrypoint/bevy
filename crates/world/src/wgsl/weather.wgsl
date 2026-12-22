const WEATHER_BANK_M: f32 = 2600.0;
const WEATHER_SHRED_M: f32 = 620.0;
const WEATHER_BANK_SHARE: f32 = 0.7;
const WEATHER_CLOUD_SPREAD: f32 = 0.35;
const WEATHER_RAIN_FROM: f32 = 0.25;
const WEATHER_RAIN_FULL: f32 = 0.65;
const WEATHER_SALT_OFFSET: i32 = 16;

struct WeatherPhases {
  turn: mat3x3<f32>,
  bank: FieldPhase,
  shred: FieldPhase,
}

struct WeatherSky {
  cloud: f32,
  rain: f32,
  haze: f32,
  gust: f32,
}

fn weather_sky(phases: WeatherPhases, offset_m: vec3<f32>, salt: i32, front: WeatherSky) -> WeatherSky {
  let offset = phases.turn * offset_m;
  let bank = field_noise(phases.bank, offset / WEATHER_BANK_M, salt + WEATHER_SALT_OFFSET) * WEATHER_BANK_SHARE
    + field_noise(phases.shred, offset / WEATHER_SHRED_M, salt + WEATHER_SALT_OFFSET + 1) * (1.0 - WEATHER_BANK_SHARE);
  return WeatherSky(
    clamp(front.cloud + WEATHER_CLOUD_SPREAD * (2.0 * bank - 1.0), 0.0, 1.0),
    front.rain * smoothstep(WEATHER_RAIN_FROM, WEATHER_RAIN_FULL, bank),
    clamp(front.haze * (0.8 + 0.4 * bank), 0.0, 1.0),
    front.gust * (0.7 + 0.6 * bank)
  );
}
