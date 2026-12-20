# Warp footprint elision (fork PR #81) on current upstream terrio: measured

**Verdict: neither variant clears the bar. Do not rebuild #81 as an upstream PR in this form.**
V1 (elision, scalar) geomean **1.008** on the warp set, **1.020** without nodata; V2 (+ AVX2 four-tap
batches) **1.015** / **1.012**. Both are slower than main by 4-12% on UTM to EPSG:3857 at one thread,
well outside the A/A band there. Output is bit-identical to main in every case.

## Branches

- `perf/warp-footprint-elision` (V1) and `perf/warp-footprint-elision-avx2` (V2) hold only the code; this
  file and `bench/` are committed on `perf/warp-footprint-elision-results` (V2 + 1 commit), to be
  dropped before any PR. Nothing was pushed.

## Setup

- **Base**: upstream `opengeos/terrio` main **`e1fe123d1f46f3165856b43174cec1e60af2db3c`** (2026-12-20,
  "perf(warp): nearest samples a row's pixels in fewer instructions (#2110)"; main moved on from
  3808795e when fetched). Local branch `warp-el/base` in `D:\terrio-upstream-work`.
- **V1** `perf/warp-footprint-elision` = base + 1 commit (`ee1cf360`); **V2**
  `perf/warp-footprint-elision-avx2` = V1 + 1 commit (`f5db9a4e`). Worktree
  `D:\upstream-prs\warp-elision`. The binaries measured were built from `ef1514ec` / `863bc286`;
  the current heads differ from them only by a test-only lock (see Tests).
- **Node**: clb13-slurm (Xeon W-1370P, 8 CPUs), whole node (`--exclusive`), one worker job (121037)
  ran every build, bench and test in sequence. rustc 1.100.1, release, no `target-cpu` flags.
- **Harness**: `bench/warp_el_bench.rs`, compiled against each tree (public API only). One warm-up,
  then `--iters` timed runs per process (7 at 8 threads, 3 at 1 thread), median per process; rounds
  interleave main and variant (main first in odd rounds, variant first in even ones); the value per
  case is the median over rounds. Slurm scripts in `bench/slurm/` (adapted from `D:\cand-bench` and
  `D:\upstream-prs\_job`); job dir `/mnt/fim-nas/jobs/ras-commander/warp-elision-20261220`; code
  shipped as a git bundle. Raw `runs.tsv`, per-case dumps and summaries are in `bench/out/`.
- **Equivalence**: digest of the decoded output, per band: every sample's bits (NaN as one class),
  size, type, nodata and geotransform; PMTiles: every tile of every zoom decoded from PNG to samples;
  COG: full resolution and every overview decoded. Never compressed bytes. Every case, every round,
  both variants: **identical** to main.

### Inputs (made on the node by `bench/slurm/prep.sh`)

| file | what |
|---|---|
| dem_utm.tif | USGS 1" DEM n40w107 warped to UTM 13N (EPSG:26913), 30 m, 2937 x 3760, Float32, nodata -9999 (collar) |
| dem_utm_3b.tif | 3 Float32 bands (A, A/2+100, 3000-A), nodata -9999 |
| u8_utm.tif, u8_utm_3b.tif | Byte classes 1..255 of the same, nodata 0; 1 and 3 bands |
| *_nond.tif | the four above with no nodata value (so whole-source windows take the unmasked kernels) |
| polar.tif | the DEM's samples on a 1 km EPSG:3413 grid centred on the north pole (3612^2), to EPSG:4326 |
| depth_4326.tif | a real ras2fim viewer depth COG (`src/viewer-1d/cogs/12090301_2277_ble_260901/50009_ALUM_026/depth_071.tif`, EPSG:4326, 1788 x 3639, Float32, nodata -9999) |
| depth_utm.tif | depth-like UTM grid: valley floors of dem_utm below 2300 m wet, (2300-A)/4 ft, else -9999 |
| rgba_*.tif | those two colourised exactly as `depth_pmtiles.py::colourise` (blues ramp, 4 Byte bands, alpha = wet) |

Warp cases use `WarpOptions` defaults (stable grid, error threshold 0.125, GDAL 3.12 kernels, which is
main's default) plus `dst_srs` and resampling; four cases use GDAL 3.13 kernels (`_kv313`).

### Downstream workload

The ras2fim viewer writes depth PMTiles through
`terrio.open_raster(rgba, lazy=True).write(dst, driver="PMTiles", options={TILE_FORMAT: PNG, MINZOOM,
MAXZOOM, ZOOM_LEVEL_STRATEGY: AUTO, RESAMPLING: BILINEAR, OVERVIEW_RESAMPLING: AVERAGE, NAME})`
(`H:\CLB-Repos\ras2fim-viewer-wasm\pipeline\fim1d\depth_pmtiles.py`). The `pmtiles` op does the same in
Rust (`open_raster_lazy` + `LazyRaster::write`, the streaming path `write_with_options` takes), zooms
computed as the pipeline computes them. **Finding**: upstream main refuses `OVERVIEW_RESAMPLING` for
tile archives (`InvalidArgument("unknown creation option 'OVERVIEW_RESAMPLING' for tile archives")`),
so the pipeline's call as written fails against main; the bench leaves that one option out. The
`depthcog` op warps a depth grid to EPSG:3857 (bilinear) and writes a DEFLATE COG with overviews.

## Does upstream already cover it?

**Partly.** Since #1914 and #2003 (2026-12-15/16) main's stable bilinear/cubic row loop gives a row
one shared kernel at scales (1, 1) when all its pixels take the four-tap kernel, and with GDAL 3.13
kernels skips computing the row's scales entirely when every footprint edge is under 1.98 pixels
(`short_edges`). GDAL 3.12's axis-range scales are computed without a call per pixel. What main
still does that #81 elides: transform two rows of corners per output row (`corner_row`) and, for 3.12,
the per-pixel axis ranges. The unmasked four-tap kernels (`bilinear_unmasked`, `cubic_unmasked`,
`convolve_4x4`) and the lean loop are also new since #81's base. So the elision was ported (V1)
rather than reported as covered.

## What was ported

- **V1** (no new `unsafe`): `Approx::line` / `Approx::span_line` / `SpanLine`, `row_spans`,
  `corner_lines`, `materialize`, `certified_four` (with #81's NaN/inf fix) and `four_box` from #81,
  wired into main's row loop: a row whose every span is certified shares the (1, 1) kernel without its
  corners; any other row gets its corners (from the lines where it has them, else transformed) and
  main's logic unchanged. Not ported: #81's per-span mixing inside a row, and its store-back
  `warp_round` change (main's direct typed-output path supersedes most of it).
- **V2**: V1 + `ops/warp/four.rs`: the lean loop of a window without validity planes defers interior
  four-tap pixels and samples them four to an AVX2 vector, repeating `bilinear_unmasked` /
  `cubic_unmasked` (`convolve_4x4` split sums or `convolve_2d_seq` sequential sums, as main chooses)
  operation for operation, separate mul/add, NaN lanes redone by the scalar kernel. Masked windows
  keep main's per-pixel kernels (#81 batched the masked kernels, which were the only ones at its base).

## Results

Ratio = variant time / main time (below 1 is faster), median over rounds.

### Summary against the bar

| | warp (nodata) geomean | warp (no nodata) geomean | downstream geomean | worst case (1 thread) | ≥15%? | none >2% slower? | unsafe Δ | bit-identical |
|---|---|---|---|---|---|---|---|---|
| **V1** | 1.008 | 1.020 | 0.981 | nond cubic UTM→3857 **1.115**; depthcog UTM 1.059 | **no** | **no** | **0** (218 in 26 files, = main) | yes, every case |
| **V2** | 1.015 | 1.012 | 0.971 | nond f32 bilinear UTM→3857 **1.119**; kv313 cubic 1.060 | **no** | **no** | **+4** (222 in 27 files; allow-listed) | yes, every case |
| A/A | 0.996 | 1.009 | 0.995 | 1.032 (nodata set), 1.023 (no-nodata set) | | | | yes |

**V1: FAIL** (geomean not faster on warps, no case near -15%, several cases 4-11% slower).
**V2: FAIL** (same, and adds unsafe).

### Noise floor (A/A, main against itself)

- 1-thread cases: 0.983-1.032 (nodata set), 0.994-1.023 (no-nodata set), 0.988-1.002 (downstream).
- 8-thread cases of 70-460 ms: 0.909-1.090. The 2% gate cannot be resolved on them at 3-5 rounds; read
  the 1-thread rows. Round-to-round spread on 8-thread cases is often 10-20%.
- The V1/V2 slowdowns on UTM→3857 at one thread (1.04-1.12, with spreads of 1-3%) are outside the
  1-thread A/A band and consistent across the nodata, no-nodata and downstream sets: real.

### Warp, sources with nodata (5 rounds V1/V2, 3 rounds A/A)

| case | main ms (V1 run) | V1 ratio | V2 ratio | A/A ratio | digests |
|---|---:|---:|---:|---:|---|
| f32_1b_bilinear_3857_8t | 137.2 | 1.033 | 1.021 | 1.003 | identical |
| f32_3b_bilinear_3857_8t | 266.6 | 1.024 | 1.034 | 0.909 | identical |
| u8_1b_bilinear_3857_8t | 136.8 | 1.053 | 1.037 | 0.975 | identical |
| u8_3b_bilinear_3857_8t | 265.1 | 0.988 | 1.018 | 0.976 | identical |
| f32_1b_bilinear_3857_1t | 653.9 | 1.037 | 1.055 | 0.990 | identical |
| f32_3b_bilinear_3857_1t | 1191.8 | 1.014 | 1.022 | 1.025 | identical |
| u8_1b_bilinear_3857_1t | 669.5 | 1.051 | 1.058 | 0.983 | identical |
| u8_3b_bilinear_3857_1t | 1224.6 | 1.002 | 1.015 | 1.006 | identical |
| f32_1b_bilinear_4326_8t | 159.9 | 0.976 | 1.087 | 0.990 | identical |
| f32_3b_bilinear_4326_8t | 352.1 | 0.990 | 0.908 | 1.007 | identical |
| u8_1b_bilinear_4326_8t | 173.3 | 0.884 | 0.981 | 1.090 | identical |
| u8_3b_bilinear_4326_8t | 331.6 | 0.994 | 0.898 | 0.924 | identical |
| f32_1b_bilinear_4326_1t | 777.2 | 0.976 | 0.980 | 1.007 | identical |
| f32_3b_bilinear_4326_1t | 1664.0 | 0.989 | 1.006 | 1.006 | identical |
| u8_1b_bilinear_4326_1t | 792.7 | 0.958 | 0.971 | 0.989 | identical |
| u8_3b_bilinear_4326_1t | 1627.9 | 1.008 | 0.997 | 1.032 | identical |
| f32_1b_cubic_3857_8t | 168.7 | 1.013 | 1.120 | 0.988 | identical |
| f32_3b_cubic_3857_8t | 359.6 | 1.006 | 1.003 | 1.001 | identical |
| u8_1b_cubic_3857_8t | 166.2 | 1.019 | 1.034 | 1.002 | identical |
| u8_3b_cubic_3857_8t | 352.7 | 1.016 | 1.023 | 0.922 | identical |
| f32_1b_cubic_3857_1t | 813.2 | 1.042 | 1.037 | 0.997 | identical |
| f32_3b_cubic_3857_1t | 1699.7 | 1.026 | 1.036 | 1.002 | identical |
| u8_1b_cubic_3857_1t | 844.5 | 1.020 | 1.051 | 0.986 | identical |
| u8_3b_cubic_3857_1t | 1750.4 | 1.017 | 1.009 | 1.012 | identical |
| f32_1b_cubic_4326_8t | 197.8 | 0.971 | 0.991 | 0.999 | identical |
| f32_3b_cubic_4326_8t | 454.9 | 1.008 | 0.985 | 0.996 | identical |
| u8_1b_cubic_4326_8t | 191.7 | 1.081 | 0.974 | 0.941 | identical |
| u8_3b_cubic_4326_8t | 438.6 | 1.004 | 1.019 | 1.060 | identical |
| f32_1b_cubic_4326_1t | 997.7 | 0.997 | 1.003 | 0.985 | identical |
| f32_3b_cubic_4326_1t | 2268.5 | 0.998 | 1.006 | 0.995 | identical |
| u8_1b_cubic_4326_1t | 979.0 | 0.992 | 1.020 | 0.987 | identical |
| u8_3b_cubic_4326_1t | 2251.0 | 1.002 | 1.027 | 1.001 | identical |
| polar_bilinear_4326_8t | 73.4 | 1.012 | 1.031 | 1.020 | identical |
| polar_bilinear_4326_1t | 347.2 | 0.989 | 1.006 | 1.008 | identical |
| polar_cubic_4326_8t | 143.0 | 0.976 | 1.006 | 1.064 | identical |
| polar_cubic_4326_1t | 712.2 | 0.999 | 1.017 | 1.001 | identical |
| f32_1b_bilinear_3857_8t_kv313 | 123.7 | 1.044 | 0.981 | 1.002 | identical |
| f32_1b_cubic_3857_8t_kv313 | 150.7 | 1.041 | 1.040 | 0.996 | identical |
| f32_1b_bilinear_3857_1t_kv313 | 561.4 | 1.047 | 1.054 | 1.007 | identical |
| f32_1b_cubic_3857_1t_kv313 | 727.7 | 1.050 | 1.060 | 0.994 | identical |

- **V1**: geomean 1.008 (1 thread 1.010), worst u8_1b_cubic_4326_8t 1.081, best 0.884
- **V2**: geomean 1.015 (1 thread 1.021), worst f32_1b_cubic_3857_8t 1.120, best 0.898
- **A/A**: geomean 0.996 (1 thread 1.001), worst u8_1b_bilinear_4326_8t 1.090, best 0.909

### Warp, the same sources without a nodata value (3 rounds)

| case | main ms (V1 run) | V1 ratio | V2 ratio | A/A ratio | digests |
|---|---:|---:|---:|---:|---|
| nond_dem_utm_bilinear_3857_1t | 444.4 | 1.060 | 1.119 | 1.003 | identical |
| nond_u8_utm_bilinear_3857_1t | 465.9 | 1.077 | 1.068 | 0.997 | identical |
| nond_dem_utm_3b_bilinear_3857_1t | 694.8 | 1.057 | 1.041 | 1.007 | identical |
| nond_u8_utm_3b_bilinear_3857_1t | 718.9 | 1.056 | 1.051 | 1.023 | identical |
| nond_dem_utm_bilinear_3857_8t | 102.2 | 1.059 | 1.069 | 0.998 | identical |
| nond_dem_utm_bilinear_4326_1t | 588.1 | 0.971 | 0.991 | 1.005 | identical |
| nond_u8_utm_bilinear_4326_1t | 699.2 | 0.961 | 0.963 | 1.012 | identical |
| nond_dem_utm_3b_bilinear_4326_1t | 927.1 | 0.996 | 0.999 | 0.999 | identical |
| nond_u8_utm_3b_bilinear_4326_1t | 1091.0 | 0.962 | 0.974 | 0.999 | identical |
| nond_dem_utm_bilinear_4326_8t | 125.7 | 0.970 | 0.976 | 1.066 | identical |
| nond_dem_utm_cubic_3857_1t | 542.9 | 1.115 | 1.015 | 0.997 | identical |
| nond_u8_utm_cubic_3857_1t | 582.4 | 1.046 | 0.959 | 1.001 | identical |
| nond_dem_utm_3b_cubic_3857_1t | 894.7 | 1.078 | 1.022 | 1.001 | identical |
| nond_u8_utm_3b_cubic_3857_1t | 991.6 | 1.041 | 1.037 | 0.999 | identical |
| nond_dem_utm_cubic_3857_8t | 119.6 | 1.044 | 1.003 | 1.002 | identical |
| nond_dem_utm_cubic_4326_1t | 788.8 | 0.984 | 1.019 | 1.010 | identical |
| nond_u8_utm_cubic_4326_1t | 822.1 | 0.986 | 0.991 | 0.994 | identical |
| nond_dem_utm_3b_cubic_4326_1t | 1274.7 | 1.000 | 0.986 | 1.009 | identical |
| nond_u8_utm_3b_cubic_4326_1t | 1327.3 | 0.984 | 0.976 | 1.008 | identical |
| nond_dem_utm_cubic_4326_8t | 179.3 | 0.982 | 0.989 | 1.050 | identical |

- **V1**: geomean 1.020 (1 thread 1.022), worst nond_dem_utm_cubic_3857_1t 1.115, best 0.961
- **V2**: geomean 1.012 (1 thread 1.012), worst nond_dem_utm_bilinear_3857_1t 1.119, best 0.959
- **A/A**: geomean 1.009 (1 thread 1.004), worst nond_dem_utm_bilinear_4326_8t 1.066, best 0.994

### Downstream: ras2fim depth PMTiles write and depth COG (5 rounds V1/V2, 3 rounds A/A)

| case | main ms (V1 run) | V1 ratio | V2 ratio | A/A ratio | digests |
|---|---:|---:|---:|---:|---|
| pmtiles_ras2fim4326_8t | 477.7 | 0.981 | 0.982 | 1.027 | identical |
| pmtiles_utm_8t | 865.6 | 0.968 | 0.961 | 1.019 | identical |
| depthcog_ras2fim4326_8t | 61.5 | 1.003 | 0.981 | 0.958 | identical |
| depthcog_utm_8t | 145.2 | 1.017 | 0.998 | 0.976 | identical |
| pmtiles_ras2fim4326_1t | 812.6 | 0.936 | 0.925 | 1.002 | identical |
| pmtiles_utm_1t | 1576.0 | 0.933 | 0.929 | 0.988 | identical |
| depthcog_ras2fim4326_1t | 232.9 | 0.959 | 0.956 | 0.998 | identical |
| depthcog_utm_1t | 576.4 | 1.059 | 1.045 | 0.993 | identical |

- **V1**: geomean 0.981 (1 thread 0.971), worst depthcog_utm_1t 1.059, best 0.933
- **V2**: geomean 0.971 (1 thread 0.963), worst depthcog_utm_1t 1.045, best 0.925
- **A/A**: geomean 0.995 (1 thread 0.995), worst pmtiles_ras2fim4326_8t 1.027, best 0.958


## Why it does not pay any more

A diagnostic test (`bench/diag_elision_rates.rs`, an ignored test pasted into `ops::warp::tests`) on a
grid shaped like dem_utm (EPSG:26913, 30 m, 2937 x 3760), every 7th row:

| target | kernels | rows certified | span lines `None` | spans certified |
|---|---|---|---|---|
| EPSG:3857 | 3.12 | 0 / 545 | 3815 / 3815 | 0 / 3815 |
| EPSG:3857 | 3.13 | 0 / 545 | 3815 / 3815 | 0 / 3815 |
| EPSG:4326 | 3.12 | 483 / 484 | 0 / 3872 | 3864 / 3872 |
| EPSG:4326 | 3.13 | 484 / 484 | 0 / 3872 | 3872 / 3872 |

1. **UTM to Web Mercator never certifies.** Over a 512-column span the approximate transformer's
   linear fit misses the middle by more than 0.125 px (or fails the aliasing probe), so `span_line`
   is `None` for every span and no row is elided. V1 then pays `span_line`'s three exact transforms
   and probe per span per row on top of `corner_row`, which repeats them: the 4-12% slowdown. This is
   the downstream's projection (State Plane/UTM to 3857), so it is the case that matters most.
2. **Where everything certifies (to 4326), the gain is 0-4%** (bilinear 1-4%, cubic 0-2% at one thread). That is the whole cost of corners and
   scales left on main after #1914/#2003; elision cannot give more than that. Certifying at the split
   transformer's leaves instead of 512-column spans would remove the 3857 penalty but its ceiling is
   the same few percent.
3. **AVX2 batching (V2) does not beat main's unmasked kernels.** With scalar gathers of the taps (as
   #81 did), four lanes of mul/add do not outrun main's per-pixel `convolve_4x4`/bilinear, which the
   compiler already schedules well. Against V1, V2 helps cubic to 3857 by 0-9% at one thread (no
   nodata) and is neutral or worse for bilinear. With nodata, whole resident sources have invalid
   pixels in their window, so main takes the masked per-band kernels and V2's batch never runs: V2's
   numbers on the nodata set are V1's within noise.
4. **Downstream**: the PMTiles writes are 6.5-7.5% faster at one thread with V1/V2 (8 threads 2-4%)
   and the 4326 depth COG ~4%, but the UTM depth COG is 4.5-6% slower. Geomean 0.98/0.97: short of
   15% and with a >2% loss. Tile and COG digests identical.

## Tests

- `python scripts/check_unsafe.py`: main 218 in 26 files; V1 218 in 26 (Δ 0); V2 222 in 27 (Δ +4,
  `ops/warp/four.rs`: two calls of the `avx2` functions, one unaligned load, one unaligned store;
  allow-listed in the V2 commit).
- FMA: in the V2 bench binary the `four::*_avx2` functions hold 2412 `vmulpd/vaddpd/vsubpd/vdivpd`
  and **0** `vfmadd*`/`vfnm*`. (main, V1 and V2 binaries each hold the same 267 FMA instructions
  elsewhere, from code this change does not touch.) No `mul_add` added.
- Release `cargo test -p terrio --lib -- ops::warp` on clb13: main 197 passed. V1 200 passed serially; V1 (200) and
  V2 (201) each had one failure in parallel: the ported falsifier test failed on `assert!(ctx.elides_footprints())`
  because the parity test sets the global `NO_ELISION` at the same time (a test race, not a
  certification fault: it passes alone and serially). Fixed by having it take `NO_ELISION_LOCK`
  (the current heads); parallel rerun on clb13, 3 times each: V1 `ee1cf360` 200 passed, V2 `f5db9a4e`
  201 passed, 0 failed.
- New tests: polar falsifier and UTM certification counts (`elision_never_certifies_…`), NaN/inf lines,
  `elided_bilinear_and_cubic_warps_keep_every_bit` (f32/u8 with nodata holes, NaN, sNaN, -0.0, step
  edges, a hole-free source, UTM→3857/4326 x0.5/1/3, both kernel versions, 1 vs many threads, polar
  3413↔4326), and in V2 `batched_four_tap_kernels_keep_every_bit` (f32/u8, 1 and 3 bands,
  f32/u8/f64 outputs, NaN, -0.0, inf, huge values).

## What was not measured / what the numbers do not prove

- Only one CPU (Xeon W-1370P, AVX2). No non-AVX2 x86, no aarch64, no Windows timings; V2's scalar
  fallback is exercised only by being the same function main calls.
- 8-thread ratios are inside a ±9% A/A band; they neither show nor exclude a few-percent effect.
- 3 rounds for the A/A, no-nodata and their V1/V2 runs; 5 for the main warp and downstream runs.
- Antimeridian crossing was not timed separately (the polar case's rays cross it in the output).
- Other CRS pairs (State Plane, which the task named, was not used: the real ras2fim COGs are
  EPSG:4326, and UTM stands in for a projected source), nearest/Lanczos/average (untouched by the
  change), warped VRT and window reads, memory.
- The downstream PMTiles case drops `OVERVIEW_RESAMPLING`, which main rejects; with it, the
  pipeline fails on main regardless of this change.
- Identical digests on these inputs and the unit tests support, but do not prove, bit-identity for
  all inputs; the certification argument (convexity of footprint extents along a linear span) is
  #81's and was not re-derived beyond the falsifier tests.
