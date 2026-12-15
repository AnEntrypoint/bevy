# Planet sky, palette and purchase audit (2026-12-15)

Checked by reading both sides; no code changed.

- Sky constants (spoint packages/mapspinner/src/tsl/sky-tsl.js vs bevy assets/shaders/planet/atmosphere_sky.wgsl and atmosphere_core.wgsl): SKY_TINT, SKY_EXPOSURE_HIGH_SUN 14, LOW_SUN 48, SKY_SATURATION 1.3, HALO_COLOR, halo gain 0.03, sun disc gain 6, MARCH_STEPS 8, ATM_MIE_G 0.8, ATM_SCAT_K 1.4, ATM_HORIZON_BLEND_MU 0.006, ATM_SUN_ANGULAR_RADIUS 0.004675, ATM_RHO_MAX. All match.
- Mie phase: bevy uses g2 = g^2 = 0.64 and 2g = 1.6 for g = 0.8, the same Cornette-Shanks form as spoint. Match.
- Terrain palette: bevy assets/shaders/planet/terrain_material.wesl BC_LOWLAND, BC_GRASS match spoint terrain-defaults bcLowland, bcGrass exactly. The albedo is not the source of the -15 green.
- The sky-to-horizon gap is therefore not in the constants. It is in the scattering lookup-table bake or the aerial-perspective path on distant terrain; not yet isolated.
- Purchases: bevy's engine (crates/engine/src/api_items.rs) queues an Acquire request and applies only a verdict supplied by a host. The moba and bota replays contain no buy or trade records (grep count 0), so the pack witness never exercises a purchase. The oscraft Lua store (scenarios/moba/store.lua) decides the verdict; its denials are no-item, out-of-reach, cannot-afford or a price. The probe's last_refusal of Cooldown was stale.
