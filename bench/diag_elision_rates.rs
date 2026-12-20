// Ignored diagnostic test, pasted into ops::warp::tests to count certified rows (not committed to the PR branches).
    #[test]
    #[ignore]
    fn diag_elision_rates() {
        let utm = SpatialRef::from_epsg(26913).unwrap();
        let gt = [327_000.0, 30.0, 0.0, 4_430_000.0, 0.0, -30.0];
        for epsg in [3857, 4326] {
            let dst = SpatialRef::from_epsg(epsg).unwrap();
            let (native, w, h) = suggested_grid(2937, 3760, gt, &utm, &dst).unwrap();
            for version in [KernelVersion::Gdal312, KernelVersion::Gdal313] {
                let rw = RegionWarp::new((2937, 3760), gt, &utm, &dst, native, Resampling::Bilinear, 0.125, DataType::F32, vec![None], None)
                    .unwrap().with_kernel_version(version).with_grid_invariance(true);
                let ctx = rw.context();
                let spans = ctx.row_spans(0, w);
                let (mut rows, mut lines, mut none, mut spans_cert, mut spans_n) = (0, 0, 0, 0, 0);
                let mut top = ctx.corner_lines(&spans, 0);
                for row in (0..h).step_by(7) {
                    let bottom = ctx.corner_lines(&spans, row + 1);
                    if ctx.row_certified(0, &spans, &top, &bottom) { rows += 1; }
                    for (k, sp) in spans.iter().enumerate() {
                        lines += 1;
                        if bottom.lines[k].is_none() { none += 1; }
                        if sp.pixels.is_empty() { continue; }
                        spans_n += 1;
                        if let (Some(t), Some(b)) = (&top.lines[k], &bottom.lines[k]) && ctx.certified_four(0, &sp.pixels, t, b) { spans_cert += 1; }
                    }
                    top = ctx.corner_lines(&spans, row + 8);
                }
                let full = ctx.pixel_scales_row(0, h / 2, w);
                let ext = full.iter().fold((9.0f64, 9.0f64), |m, s| (m.0.min(s.0), m.1.min(s.1)));
                eprintln!("DIAG {epsg} {version:?} {w}x{h} rows_cert={rows}/{} lines_none={none}/{lines} spans_cert={spans_cert}/{spans_n} min_scales={ext:?}", (h + 6) / 7);
            }
        }
    }

