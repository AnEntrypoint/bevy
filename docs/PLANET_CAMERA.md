# spoint bookmark cameras (measured, NVIDIA RTX 3060)

Captured with scripts/gate-session-run.cjs camera (window.__camera, window.__spoint.where(), window.__terrain.frame) after each bookmark's boot relocation reported.

- Frame centre: frame.localToWorld(0,0,0) = (-40819.45, 16289.57, 46085.86). bevy CENSUS_ANCHOR is (-40815.60, 16288.03, 46081.51); the same point to within about 5 m.
- Local origin direction: frame.localToDir(0,0,0) = (-0.64098, 0.25579, 0.72368). The anchor direction matches it.
- Camera: fov 70, near 0.3, quaternion (0,1,0,0) for all three: it looks along world +Z in spoint's local frame.
- Follow offset: at out-5km and coast the camera minus the player position (where) is (-0.35, +1.1, -4.0). It is a follow camera 4 m behind and about 1 m above the player.
- camera.position is in spoint's floating-origin render space. out-20km's render position (2832, -436, 6) is shifted from its player position (20000, -3082, 0), so the render origin moved there. The absolute camera is the player position plus the follow offset.

Not yet mapped: the local-to-bevy tangent basis at each bookmark (which way "+Z" points on the sphere there). out-100km timed out in the runner and needs a rerun. forest did not teleport (boot error "teleport to timed out after 20000ms (no ack; server without relocation support or client not editor-authorised)"), so its camera is not a valid relocation yet.
