"""Summarize cand-bench runs: per case, the median over rounds of each run's median wall time,
the candidate/upstream ratio, the geometric mean, the worst case, and output equality (digests of
decoded output; where they differ, the largest numeric difference between the two dumps)."""
import csv, math, re, statistics, sys, json, pathlib

def nums(text):
    return [float(x) for x in re.findall(r'-?\d+\.?\d*(?:e[-+]?\d+)?', text)]

def main(out_dir):
    out = pathlib.Path(out_dir)
    rows = list(csv.DictReader(open(out / 'runs.tsv'), delimiter='\t'))
    cases = []
    for r in rows:
        if r['case'] not in cases:
            cases.append(r['case'])
    res = []
    for c in cases:
        b = [float(r['median_ms']) for r in rows if r['case'] == c and r['side'] == 'base']
        k = [float(r['median_ms']) for r in rows if r['case'] == c and r['side'] == 'cand']
        bd = {r['digest'] for r in rows if r['case'] == c and r['side'] == 'base'}
        kd = {r['digest'] for r in rows if r['case'] == c and r['side'] == 'cand'}
        mb, mk = statistics.median(b), statistics.median(k)
        spread = lambda v: (max(v) - min(v)) / statistics.median(v) if len(v) > 1 else 0.0
        eq = 'identical' if bd == kd and len(bd) == 1 else ('base-nondeterministic' if len(bd) > 1 else ('cand-nondeterministic' if len(kd) > 1 else 'DIFFERENT'))
        detail = ''
        if eq == 'DIFFERENT':
            try:
                tb = (out / 'dump' / f'{c}.base.txt').read_text()
                tk = (out / 'dump' / f'{c}.cand.txt').read_text()
                nb, nk = nums(tb), nums(tk)
                if len(nb) == len(nk):
                    worst = max((abs(x - y) / max(abs(x), abs(y), 1e-300) for x, y in zip(nb, nk) if x != y), default=0.0)
                    nd = sum(1 for x, y in zip(nb, nk) if x != y)
                    detail = f'dump numbers {len(nb)}, differing {nd}, worst rel diff {worst:.3e}'
                else:
                    detail = f'dump numbers differ in count: {len(nb)} vs {len(nk)}'
            except FileNotFoundError as e:
                detail = f'no dump: {e}'
        res.append(dict(case=c, base_ms=mb, cand_ms=mk, ratio=mk / mb, n_base=len(b), n_cand=len(k),
                        spread_base=spread(b), spread_cand=spread(k), equality=eq, detail=detail,
                        digest_base=sorted(bd), digest_cand=sorted(kd)))
    gm = math.exp(sum(math.log(r['ratio']) for r in res) / len(res))
    worst = max(res, key=lambda r: r['ratio'])
    best = min(res, key=lambda r: r['ratio'])
    print(f"{'case':34} {'base ms':>10} {'cand ms':>10} {'ratio':>7} {'spread b/c':>12}  equality")
    for r in res:
        print(f"{r['case']:34} {r['base_ms']:10.1f} {r['cand_ms']:10.1f} {r['ratio']:7.3f} {r['spread_base']*100:5.1f}%/{r['spread_cand']*100:4.1f}%  {r['equality']} {r['detail']}")
    print(f"geomean ratio {gm:.3f} (speedup {1/gm:.2f}x); worst {worst['case']} {worst['ratio']:.3f}; best {best['case']} {best['ratio']:.3f}")
    json.dump(dict(cases=res, geomean=gm, worst=worst['case'], worst_ratio=worst['ratio']), open(out / 'summary.json', 'w'), indent=1)

if __name__ == '__main__':
    main(sys.argv[1])
