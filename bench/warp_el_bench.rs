// SPDX-FileCopyrightText: Copyright (c) 2026 Qiusheng Wu and Terrio contributors
// SPDX-License-Identifier: MIT

//! Branch-vs-main harness for warp footprint elision: one public-API operation on a real input,
//! timed `--iters` times after one warm-up run, printing the median and minimum wall time and a
//! digest of the decoded output (sample bits per band; never compressed bytes). The same source
//! is compiled against upstream main and against each variant.
//!
//! ```sh
//! warp_el_bench warp --file dem_utm.tif --epsg 3857 --resampling bilinear --kv 3.12 --threads 8
//! warp_el_bench pmtiles --file rgba.tif        # the ras2fim viewer's depth PMTiles write
//! warp_el_bench depthcog --file depth.tif      # depth to EPSG:3857, written as a COG
//! ```

use std::hash::{Hash, Hasher};
use std::time::Instant;

use terrio::formats::RasterDriver;
use terrio::ops::Resampling;
use terrio::ops::warp::{KernelVersion, WarpOptions, warp};
use terrio::{RasterDataset, RasterWriteOptions, Window, WindowOptions};

struct Args {
    op: String,
    file: String,
    threads: usize,
    iters: usize,
    dump: Option<String>,
    epsg: u32,
    resampling: String,
    kv: String,
}

fn parse() -> Args {
    let mut a = Args {
        op: String::new(),
        file: String::new(),
        threads: 8,
        iters: 5,
        dump: None,
        epsg: 3857,
        resampling: "bilinear".into(),
        kv: "3.12".into(),
    };
    let v: Vec<String> = std::env::args().skip(1).collect();
    a.op = v.first().cloned().expect("op");
    let mut i = 1;
    while i < v.len() {
        let val = v.get(i + 1).cloned().unwrap_or_default();
        match v[i].as_str() {
            "--file" => a.file = val,
            "--threads" => a.threads = val.parse().unwrap(),
            "--iters" => a.iters = val.parse().unwrap(),
            "--dump" => a.dump = Some(val),
            "--epsg" => a.epsg = val.parse().unwrap(),
            "--resampling" => a.resampling = val,
            "--kv" => a.kv = val,
            o => panic!("unknown argument {o}"),
        }
        i += 2;
    }
    a
}

/// 64-bit FNV-1a, fed through `Hasher`.
struct Fnv(u64);
impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= *b as u64;
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }
}
fn fnv() -> Fnv {
    Fnv(0xcbf2_9ce4_8422_2325)
}

/// Per band: every decoded sample's bits (NaN as one class), with the size, type, nodata and
/// geotransform. Returns the digest of the whole and a text line per band with its own digest.
fn raster_digest(ds: &RasterDataset) -> (u64, String) {
    let mut h = fnv();
    let r = &ds.raster;
    (r.cols, r.rows, r.bands, format!("{:?}", r.data_type)).hash(&mut h);
    ds.nodata().map(f64::to_bits).hash(&mut h);
    ds.geo_transform().map(f64::to_bits).hash(&mut h);
    let mut summary = format!("size={}x{}x{} type={:?} gt={:?}\n", r.cols, r.rows, r.bands, r.data_type, ds.geo_transform());
    for b in 0..r.bands {
        let mut hb = fnv();
        let vals = r.band_to_vec_f64(b);
        let (mut sum, mut n, mut nan) = (0.0f64, 0usize, 0usize);
        for v in &vals {
            if v.is_nan() {
                nan += 1;
                u64::MAX.hash(&mut hb);
            } else {
                v.to_bits().hash(&mut hb);
                sum += v;
                n += 1;
            }
        }
        hb.0.hash(&mut h);
        summary.push_str(&format!("band{b} digest={:016x} n={n} nan={nan} sum={sum:.9e}\n", hb.0));
    }
    (h.0, summary)
}

fn time<R>(iters: usize, mut f: impl FnMut() -> R) -> (R, f64, f64) {
    let mut last = f(); // warm-up, not timed
    let mut t = Vec::with_capacity(iters);
    for _ in 0..iters {
        drop(last);
        let t0 = Instant::now();
        last = f();
        t.push(t0.elapsed().as_secs_f64() * 1e3);
    }
    t.sort_by(f64::total_cmp);
    (last, t[t.len() / 2], t[0])
}

fn report(a: &Args, median: f64, min: f64, digest: u64, dump: &str, extra: &str) {
    println!("RESULT op={} median_ms={median:.3} min_ms={min:.3} digest={digest:016x} threads={} iters={} {extra}", a.op, a.threads, a.iters);
    if let Some(p) = &a.dump {
        std::fs::write(p, dump).expect("dump");
    }
}

fn resampling(s: &str) -> Resampling {
    match s {
        "bilinear" => Resampling::Bilinear,
        "cubic" => Resampling::Cubic,
        r => panic!("resampling {r}"),
    }
}

fn main() {
    let a = parse();
    terrio::set_max_threads(a.threads).expect("set_max_threads");
    match a.op.as_str() {
        "warp" => {
            // The whole source (every band, its own nodata) to `--epsg` on GDAL's suggested grid,
            // with the default options otherwise (stable sampling, error threshold 0.125).
            let ds = terrio::open_raster(&a.file).expect("open");
            let o = WarpOptions {
                dst_srs: Some(terrio::crs::SpatialRef::from_epsg(a.epsg).expect("epsg")),
                resampling: resampling(&a.resampling),
                kernel_version: KernelVersion::parse(&a.kv).expect("kv"),
                ..Default::default()
            };
            let (out, med, min) = time(a.iters, || warp(&[&ds], &o).expect("warp"));
            let (d, s) = raster_digest(&out);
            let extra = format!("bands={} dst={}x{} resampling={} kv={}", ds.raster.bands, out.raster.cols, out.raster.rows, a.resampling, a.kv);
            report(&a, med, min, d, &s, &extra);
        }
        "pmtiles" => {
            // `terrio.open_raster(rgba, lazy=True).write(dst, driver="PMTiles", options=...)` of
            // ras2fim-viewer-wasm pipeline/fim1d/depth_pmtiles.py, with its options: the lazy
            // tile-archive stream (`write_with_options` takes it for a PMTiles destination).
            let (minzoom, maxzoom) = zooms_for(&a.file);
            let co: Vec<(String, String)> = [
                ("TILE_FORMAT", "PNG".to_string()),
                ("MINZOOM", minzoom.to_string()),
                ("MAXZOOM", maxzoom.to_string()),
                ("ZOOM_LEVEL_STRATEGY", "AUTO".to_string()),
                ("RESAMPLING", "BILINEAR".to_string()),
                // depth_pmtiles.py also passes OVERVIEW_RESAMPLING=AVERAGE, which upstream main's
                // tile writer refuses ("unknown creation option ... for tile archives"): left out.
                ("NAME", "depth".to_string()),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
            let o = RasterWriteOptions { driver: Some(RasterDriver::PMTiles), creation_options: co, ..Default::default() };
            let dst = std::env::temp_dir().join(format!("warp_el_{}.pmtiles", std::process::id()));
            let dst = dst.to_str().unwrap().to_string();
            let (_, med, min) = time(a.iters, || {
                let _ = std::fs::remove_file(&dst);
                let mut lazy = terrio::open_raster_lazy(&a.file).expect("lazy");
                assert!(lazy.can_stream_tile_archive(&dst, &o), "the PMTiles write streams");
                lazy.write(&dst, &o).expect("write");
            });
            // Every tile of every zoom, decoded (PNG to samples), in (z, x, y) order.
            let mut archive = terrio::tiles::TileArchive::open(&dst).expect("reopen");
            let (z0, z1) = archive.zoom_range();
            let mut h = fnv();
            let mut s = String::new();
            let mut count = 0;
            for z in z0..=z1 {
                let mut tiles = archive.tiles_at_zoom(z).expect("tiles");
                tiles.sort();
                for (x, y) in tiles {
                    let bytes = archive.tile(z, x, y).expect("tile").expect("present");
                    let tile = terrio::memory::open_raster_bytes(bytes, "t.png").expect("decode");
                    let (d, _) = raster_digest(&tile);
                    (z, x, y, d).hash(&mut h);
                    s.push_str(&format!("{z}/{x}/{y} {d:016x}\n"));
                    count += 1;
                }
            }
            let _ = std::fs::remove_file(&dst);
            report(&a, med, min, h.0, &s, &format!("zooms={z0}-{z1} tiles={count}"));
        }
        "depthcog" => {
            // A depth grid (Float32, nodata) warped to Web Mercator by bilinear and written as a
            // DEFLATE COG with overviews, in memory; the digest covers every level, decoded.
            let ds = terrio::open_raster(&a.file).expect("open");
            let wo = WarpOptions {
                dst_srs: Some(terrio::crs::SpatialRef::from_epsg(a.epsg).expect("epsg")),
                resampling: resampling(&a.resampling),
                kernel_version: KernelVersion::parse(&a.kv).expect("kv"),
                ..Default::default()
            };
            let o = RasterWriteOptions {
                driver: Some(RasterDriver::Cog),
                compression: Some("DEFLATE".into()),
                tile_size: Some(512),
                creation_options: vec![("OVERVIEW_RESAMPLING".into(), "AVERAGE".into())],
                ..Default::default()
            };
            let (bytes, med, min) =
                time(a.iters, || terrio::memory::write_raster_bytes(&warp(&[&ds], &wo).expect("warp"), "out.tif", &o).expect("write"));
            let path = std::env::temp_dir().join(format!("warp_el_{}.tif", std::process::id()));
            std::fs::write(&path, &bytes).unwrap();
            let mut lazy = terrio::open_raster_lazy(path.to_str().unwrap()).expect("lazy");
            let full = lazy.read_window(Window::full(lazy.width(), lazy.height()), &WindowOptions::default()).expect("read");
            let (d0, mut s) = raster_digest(&full);
            let mut h = fnv();
            d0.hash(&mut h);
            for (i, &(w, hgt)) in lazy.overviews().iter().enumerate() {
                let ov = lazy.read_window(Window::full(w, hgt), &WindowOptions { overview: Some(i), ..Default::default() }).expect("overview");
                let (od, os) = raster_digest(&ov);
                od.hash(&mut h);
                s.push_str(&format!("ovr{i} {os}"));
            }
            let _ = std::fs::remove_file(&path);
            report(&a, med, min, h.0, &s, &format!("bytes={}", bytes.len()));
        }
        o => panic!("unknown op {o}"),
    }
}

/// `depth_pmtiles.py`'s zoom range for a raster: the base zoom from its resolution in Web
/// Mercator (GDAL's suggested warp), the least as `_minimum_tile_zoom` takes it (with overview
/// factors up to 32).
fn zooms_for(path: &str) -> (u32, u32) {
    let ds = terrio::open_raster(path).expect("open");
    let dst = terrio::crs::SpatialRef::from_epsg(3857).unwrap();
    let (gt, w, h) = terrio::ops::warp::suggested_grid(ds.raster.cols, ds.raster.rows, ds.geo_transform(), &ds.crs(), &dst).expect("grid");
    let resolution = gt[1].abs();
    const R0: f64 = 156_543.033_928_040_97;
    let maximum = ((R0 / resolution).log2() + 0.5).floor().clamp(0.0, 30.0) as u32;
    let base = R0 / 2f64.powi(maximum as i32);
    let (width, height) = (w as f64 * resolution / base, h as f64 * gt[5].abs() / base);
    let mut minimum = maximum;
    for step in 1..=maximum.min(5) {
        minimum = maximum - step;
        let f = 2f64.powi(step as i32);
        if (0.5 + width / f).floor() < 256.0 && (0.5 + height / f).floor() < 256.0 {
            break;
        }
    }
    (minimum, maximum)
}
