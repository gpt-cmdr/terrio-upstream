// SPDX-FileCopyrightText: Copyright (c) 2003, Frank Warmerdam <warmerdam@pobox.com>
// SPDX-FileCopyrightText: Copyright (c) 2007-2013, Even Rouault <even dot rouault at spatialys.com>
// SPDX-FileCopyrightText: Copyright (c) 2026 Qiusheng Wu and Terrio contributors
// SPDX-License-Identifier: MIT
//
// Derived from (translated to Rust and modified), through `Kernel::bilinear_unmasked` and
// `Kernel::cubic_unmasked`:
//   GDAL v3.13.3:
//     alg/gdalwarpkernel.cpp (`GWKBilinearResample4Sample`, `GWKCubicResample4Sample`)

//! The four-tap bilinear and cubic kernels of a source window without validity planes
//! ([`Kernel::bilinear_unmasked`], [`Kernel::cubic_unmasked`]) for a row's interior pixels at
//! once, four pixels to an AVX2 vector (x86-64, detected at run time).
//!
//! Each lane is computed with the scalar kernel's operations in the scalar kernel's order:
//! products and sums of `f64` lanes (`vmulpd`, `vaddpd`, `vsubpd`, `vdivpd`), never fused (the
//! functions enable `avx2` only, not `fma`, so no `vfmadd*` can be emitted). Each lane rounds as
//! the scalar code rounds, so its value has the scalar value's bits. A pixel with a NaN in any
//! band is computed again by the scalar kernel: which NaN a sum of two NaNs gives depends on its
//! operands' order, which the compiler may swap in either code.

use super::{Kernel, Sink, WarpOut};
use crate::pixel::Pixel;

/// A pixel a row defers to [`bilinear`] or [`cubic`]: its column in the row and its source point
/// in the window.
pub(super) type Pending = (u32, f64, f64);

/// Whether the batched kernels run in AVX2 on this CPU (else they are the scalar kernels).
pub(super) fn available() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        static AVX2: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *AVX2.get_or_init(|| std::arch::is_x86_feature_detected!("avx2"))
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

/// Whether [`Kernel::bilinear_unmasked`] reads all four taps of `(sx, sy)` inside the window
/// (its first branch), and [`Kernel::cubic_unmasked`] (`cubic`) all sixteen of a window that is
/// not periodic: the points [`bilinear`] and [`cubic`] batch.
#[inline(always)]
pub(super) fn interior<T: Pixel>(k: &Kernel<T>, sx: f64, sy: f64, cubic: bool) -> bool {
    let (w, h) = (k.win.sw as i64, k.win.sh as i64);
    if cubic {
        if k.periodic_x || !(sx.is_finite() && sy.is_finite()) {
            return false;
        }
        let ix = super::floor_i(sx - 0.5);
        let iy = (sy - 0.5) as i64;
        // As `cubic_unmasked`'s test, written so that nothing overflows.
        ix >= 1 && ix < w - 2 && iy >= 1 && iy < h - 2
    } else {
        let (xa, ya) = (sx - 0.5, sy - 0.5);
        xa >= 0.0 && ya >= 0.0 && xa < (w - 1) as f64 && ya < (h - 1) as f64
    }
}

/// [`Kernel::bilinear_unmasked`] of every pending point (each [`interior`]), storing every band.
pub(super) fn bilinear<T: Pixel, O: WarpOut>(k: &Kernel<T>, sink: &Sink, pending: &[Pending], bands: &mut [&mut [O]]) {
    #[cfg(target_arch = "x86_64")]
    if available() {
        // SAFETY: `available()` found AVX2 on this CPU.
        unsafe { bilinear_avx2(k, sink, pending, bands) };
        return;
    }
    for &(i, fx, fy) in pending {
        k.bilinear_unmasked(fx, fy, sink, bands, i as usize);
    }
}

/// [`Kernel::cubic_unmasked`] of every pending point (each [`interior`]), storing every band.
pub(super) fn cubic<T: Pixel, O: WarpOut>(k: &Kernel<T>, sink: &Sink, pending: &[Pending], bands: &mut [&mut [O]]) {
    #[cfg(target_arch = "x86_64")]
    if available() {
        // SAFETY: `available()` found AVX2 on this CPU.
        unsafe { cubic_avx2(k, sink, pending, bands) };
        return;
    }
    for &(i, fx, fy) in pending {
        k.cubic_unmasked(fx, fy, sink, bands, i as usize);
    }
}

/// Stores `v`, band `b`'s value, as the unmasked kernels store it.
#[inline(always)]
fn store<O: WarpOut>(sink: &Sink, direct: bool, v: f64, b: usize) -> O {
    if direct { O::warp_round_from(v) } else { O::from_sink(sink.value(v, b)) }
}

/// Four `f64` from an array, and back.
#[cfg(target_arch = "x86_64")]
mod lanes {
    use std::arch::x86_64::*;

    #[inline(always)]
    pub(super) fn load(a: &[f64; 4]) -> __m256d {
        // SAFETY: the array holds four `f64`; the load is unaligned.
        unsafe { _mm256_loadu_pd(a.as_ptr()) }
    }

    #[inline(always)]
    pub(super) fn store(v: __m256d) -> [f64; 4] {
        let mut out = [0.0; 4];
        // SAFETY: the array holds four `f64`; the store is unaligned.
        unsafe { _mm256_storeu_pd(out.as_mut_ptr(), v) };
        out
    }
}

/// [`bilinear`] four points to a vector: [`Kernel::bilinear_unmasked`]'s first branch, operation
/// for operation.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn bilinear_avx2<T: Pixel, O: WarpOut>(k: &Kernel<T>, sink: &Sink, pending: &[Pending], bands: &mut [&mut [O]]) {
    use std::arch::x86_64::*;
    use lanes::{load, store as unload};
    let direct = sink.direct_out::<O>();
    let width = k.src.width;
    let (one, onehalf) = (_mm256_set1_pd(1.0), _mm256_set1_pd(1.5));
    let mut redo: Vec<Pending> = Vec::new();
    for group in pending.chunks(4) {
        let n = group.len();
        let (mut sx, mut sy, mut ixf, mut iyf) = ([1.0; 4], [1.0; 4], [0.0; 4], [0.0; 4]);
        let mut at = [0usize; 4];
        for (l, &(_, x, y)) in group.iter().enumerate() {
            let (ix, iy) = ((x - 0.5) as i64, (y - 0.5) as i64);
            (sx[l], sy[l], ixf[l], iyf[l]) = (x, y, ix as f64, iy as f64);
            at[l] = (k.win.sy + iy as usize - k.src.origin.1) * width + k.win.sx + ix as usize - k.src.origin.0;
        }
        // rx = 1.5 - (sx - ix), as `bilinear_unmasked`.
        let rx = _mm256_sub_pd(onehalf, _mm256_sub_pd(load(&sx), load(&ixf)));
        let ry = _mm256_sub_pd(onehalf, _mm256_sub_pd(load(&sy), load(&iyf)));
        let (sx1, sy1) = (_mm256_sub_pd(one, rx), _mm256_sub_pd(one, ry));
        let (w00, w10, w01, w11) = (_mm256_mul_pd(rx, ry), _mm256_mul_pd(sx1, ry), _mm256_mul_pd(rx, sy1), _mm256_mul_pd(sx1, sy1));
        let div = _mm256_add_pd(_mm256_add_pd(_mm256_add_pd(w00, w10), w01), w11);
        // Lanes with no weight store nothing, as the scalar kernel.
        let none = _mm256_movemask_pd(_mm256_cmp_pd::<_CMP_LT_OQ>(div, _mm256_set1_pd(0.00001)));
        let normalize = _mm256_cmp_pd::<_CMP_NEQ_UQ>(div, one);
        let mut nan = 0;
        for (b, o) in bands.iter_mut().enumerate() {
            let band = k.src.bands[b];
            let (mut t00, mut t10, mut t01, mut t11) = ([0.0; 4], [0.0; 4], [0.0; 4], [0.0; 4]);
            for l in 0..n {
                let (r0, r1) = (&band[at[l]..at[l] + 2], &band[at[l] + width..at[l] + width + 2]);
                (t00[l], t10[l], t01[l], t11[l]) = (r0[0].to_f64(), r0[1].to_f64(), r1[0].to_f64(), r1[1].to_f64());
            }
            let acc = _mm256_add_pd(
                _mm256_add_pd(_mm256_add_pd(_mm256_mul_pd(load(&t00), w00), _mm256_mul_pd(load(&t10), w10)), _mm256_mul_pd(load(&t01), w01)),
                _mm256_mul_pd(load(&t11), w11),
            );
            let v = _mm256_blendv_pd(acc, _mm256_div_pd(acc, div), normalize);
            nan |= _mm256_movemask_pd(_mm256_cmp_pd::<_CMP_UNORD_Q>(v, v));
            let v = unload(v);
            for (l, &(i, _, _)) in group.iter().enumerate() {
                if none & (1 << l) == 0 {
                    o[i as usize] = store(sink, direct, v[l], b);
                }
            }
        }
        redo.extend(group.iter().enumerate().filter(|(l, _)| nan & (1 << l) != 0).map(|(_, p)| *p));
    }
    for (i, fx, fy) in redo {
        k.bilinear_unmasked(fx, fy, sink, bands, i as usize);
    }
}

/// [`cubic`] four points to a vector: [`Kernel::cubic_unmasked`]'s window branch (with
/// `convolve_4x4`'s or `convolve_2d_seq`'s sums, as it takes them), operation for operation.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn cubic_avx2<T: Pixel, O: WarpOut>(k: &Kernel<T>, sink: &Sink, pending: &[Pending], bands: &mut [&mut [O]]) {
    use std::arch::x86_64::*;
    use lanes::{load, store as unload};
    let direct = sink.direct_out::<O>();
    let split = !k.seq_accum && T::ALWAYS_FINITE && T::SIZE <= 4 && O::DATA_TYPE != super::DataType::F64;
    let stride = k.src.width;
    // `cubic_unmasked`'s weights, operation for operation.
    let weights = |x: __m256d| {
        let half = _mm256_mul_pd(_mm256_set1_pd(0.5), x);
        let three = _mm256_mul_pd(_mm256_set1_pd(3.0), x);
        let half2 = _mm256_mul_pd(half, x);
        let (one, minus_one) = (_mm256_set1_pd(1.0), _mm256_set1_pd(-1.0));
        [
            _mm256_mul_pd(half, _mm256_add_pd(minus_one, _mm256_mul_pd(x, _mm256_sub_pd(_mm256_set1_pd(2.0), x)))),
            _mm256_add_pd(one, _mm256_mul_pd(half2, _mm256_add_pd(_mm256_set1_pd(-5.0), three))),
            _mm256_mul_pd(half, _mm256_add_pd(one, _mm256_mul_pd(x, _mm256_sub_pd(_mm256_set1_pd(4.0), three)))),
            _mm256_mul_pd(half2, _mm256_add_pd(minus_one, x)),
        ]
    };
    let (half, zero) = (_mm256_set1_pd(0.5), _mm256_setzero_pd());
    let mut redo: Vec<Pending> = Vec::new();
    for group in pending.chunks(4) {
        let n = group.len();
        let (mut sx, mut sy, mut ixf, mut iyf) = ([1.0; 4], [1.0; 4], [0.0; 4], [0.0; 4]);
        let mut base = [0usize; 4];
        for (l, &(_, x, y)) in group.iter().enumerate() {
            let (ix, iy) = (super::floor_i(x - 0.5), (y - 0.5) as i64);
            (sx[l], sy[l], ixf[l], iyf[l]) = (x, y, ix as f64, iy as f64);
            base[l] = k.index((ix - 1) as usize, (iy - 1) as usize);
        }
        let cx = weights(_mm256_sub_pd(_mm256_sub_pd(load(&sx), half), load(&ixf)));
        let cy = weights(_mm256_sub_pd(_mm256_sub_pd(load(&sy), half), load(&iyf)));
        let mut nan = 0;
        for (b, o) in bands.iter_mut().enumerate() {
            let band = k.src.bands[b];
            // taps[j][i][lane]: tap (i, j) of each lane.
            let mut taps = [[[0.0; 4]; 4]; 4];
            for l in 0..n {
                for (j, row) in taps.iter_mut().enumerate() {
                    let at = base[l] + j * stride;
                    for (i, t) in band[at..at + 4].iter().enumerate() {
                        row[i][l] = t.to_f64();
                    }
                }
            }
            let tap = |i: usize, j: usize| _mm256_mul_pd(load(&taps[j][i]), cx[i]);
            let v = if split {
                // `convolve_4x4`: (dot4 * wy0 + dot4 * wy1) + (dot4 * wy2 + dot4 * wy3), each dot4
                // (t0 w0 + t1 w1) + (t2 w2 + t3 w3).
                let dot = |j: usize| _mm256_add_pd(_mm256_add_pd(tap(0, j), tap(1, j)), _mm256_add_pd(tap(2, j), tap(3, j)));
                _mm256_add_pd(
                    _mm256_add_pd(_mm256_mul_pd(dot(0), cy[0]), _mm256_mul_pd(dot(1), cy[1])),
                    _mm256_add_pd(_mm256_mul_pd(dot(2), cy[2]), _mm256_mul_pd(dot(3), cy[3])),
                )
            } else {
                // `convolve_2d_seq`: each sum from 0.0, tap after tap, row after row.
                let mut acc = zero;
                for (j, wy) in cy.iter().enumerate() {
                    let mut la = zero;
                    for i in 0..4 {
                        la = _mm256_add_pd(la, tap(i, j));
                    }
                    acc = _mm256_add_pd(acc, _mm256_mul_pd(la, *wy));
                }
                acc
            };
            nan |= _mm256_movemask_pd(_mm256_cmp_pd::<_CMP_UNORD_Q>(v, v));
            let v = unload(v);
            for (l, &(i, _, _)) in group.iter().enumerate() {
                o[i as usize] = store(sink, direct, v[l], b);
            }
        }
        redo.extend(group.iter().enumerate().filter(|(l, _)| nan & (1 << l) != 0).map(|(_, p)| *p));
    }
    for (i, fx, fy) in redo {
        k.cubic_unmasked(fx, fy, sink, bands, i as usize);
    }
}
