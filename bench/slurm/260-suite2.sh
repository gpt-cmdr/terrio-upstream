set -uo pipefail
source /mnt/fim-nas/jobs/ras-commander/warp-elision-20261220/common.sh
gdalenv
export CARGO_TARGET_DIR=/tmp/warp-el-test-target
for n in v1 v2; do WT=$(checkout $n); cd $WT; echo "== $n $(git rev-parse HEAD)"
  for i in 1 2 3; do cargo test --release -p terrio --lib -- ops::warp 2>&1 | grep -E "FAILED|^test result|panicked" -A3 | head -12; done
done
