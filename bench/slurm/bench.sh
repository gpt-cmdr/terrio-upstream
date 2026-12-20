# Stage: interleaved timings and output digests, upstream main against one variant, same node.
# Usage: bash $J/bench.sh <name> <casefile> <rounds> [outname]   (name base = A/A)
# Case file lines:  case_id ; threads ; args
set -euo pipefail
source /mnt/fim-nas/jobs/ras-commander/warp-elision-20261220/common.sh
NAME=$1; BASE=${BASE:-base}; CASES_FILE=$2; ROUNDS=$3; OUTNAME=${4:-$NAME-$(basename "$CASES_FILE" .txt)}
L=/tmp/warp-el-data; mkdir -p $L
for f in "$J"/data/*.tif; do b=$(basename "$f"); [ -f "$L/$b" ] && [ "$L/$b" -nt "$f" ] || cp -f "$f" "$L/$b"; done
O=$J/out/$OUTNAME; mkdir -p "$O/dump"; R=$O/runs.tsv
{ echo "host $(hostname) $(date -u +%FT%TZ)"; lscpu | grep -E 'Model name|^CPU\(s\)|MHz'; echo "base_rev $(cat $J/bin/$BASE/REV)"; echo "cand_rev $(cat $J/bin/$NAME/REV)"; cat "$J/bin-$NAME.env"; uptime; } > "$O/env.txt"
[ -f "$R" ] || printf 'case\tround\tside\tmedian_ms\tmin_ms\tdigest\textra\n' > "$R"
mapfile -t CASES < <(grep -v '^\s*#' "$CASES_FILE" | grep -v '^\s*$')
run() { # side case threads args...
  local side=$1 case=$2 thr=$3; shift 3
  local dir=$J/bin/$BASE; [ "$side" = base ] || dir=$J/bin/$NAME
  local dump=$O/dump/$case.$side.txt
  local out; out=$(cd $L && TMPDIR=/tmp "$dir/warp_el_bench" "$@" --threads "$thr" --dump "$dump.tmp" 2>&1 | grep '^RESULT') || { echo "FAIL $side $case"; return; }
  mv -f "$dump.tmp" "$dump"
  local med=$(sed -E 's/.*median_ms=([0-9.]+).*/\1/' <<<"$out") min=$(sed -E 's/.*min_ms=([0-9.]+).*/\1/' <<<"$out") dig=$(sed -E 's/.*digest=([0-9a-f]+).*/\1/' <<<"$out")
  local extra=$(sed -E 's/.*iters=[0-9]+ ?//' <<<"$out")
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$case" "$ROUND" "$side" "$med" "$min" "$dig" "$extra" >> "$R"
  echo "$ROUND $case $side $med ms $dig"
}
for ((ROUND=1; ROUND<=ROUNDS; ROUND++)); do
  for line in "${CASES[@]}"; do
    IFS=';' read -r case thr args <<<"$line"
    case=$(xargs <<<"$case"); thr=$(xargs <<<"$thr")
    read -r -a A <<<"$args"
    if (( ROUND % 2 )); then run base "$case" "$thr" "${A[@]}"; run cand "$case" "$thr" "${A[@]}"
    else run cand "$case" "$thr" "${A[@]}"; run base "$case" "$thr" "${A[@]}"; fi
  done
done
uptime >> "$O/env.txt"
python3 "$J/summarize.py" "$O" | tee "$O/summary.txt"
echo BENCH_OK "$NAME"
