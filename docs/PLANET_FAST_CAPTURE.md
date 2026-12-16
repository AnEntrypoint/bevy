# Planet fast capture: runs and timings

- Run 1 (artifact fc417d2, ticket planet-fast): wall 601 s, peak 1687 MB, rc=1. The NVIDIA batch failed on its first pose (the stats read timed out, so JSON.parse threw). The AMD batch and the scoring never ran, and the scripts' pipefail on a zero grep count ended the run early. This run produced one NVIDIA screenshot and no scores. The 602 s and 1125 MB figures reported earlier are from this run and are not valid cap evidence; the earlier 1125 MB figure does not match this run's 1687 MB peak either.
- Fixed: the planet batch keeps going on a stats timeout (recording the raw output), and a zero grep count no longer ends the capture.
- Run 2 (planet-fast2): the valid timing and scores are recorded below once it finishes.
