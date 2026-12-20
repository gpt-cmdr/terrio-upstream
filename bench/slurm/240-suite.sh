set -uo pipefail
source /mnt/fim-nas/jobs/ras-commander/warp-elision-20261220/common.sh
gdalenv
cd $J/wt-v1
export CARGO_TARGET_DIR=/tmp/warp-el-test-target
echo "== serial"; cargo test --release -p terrio --lib -- ops::warp --test-threads=1 2>&1 | grep -E "FAILED|test result|panicked" -A3 | head -20
for i in 1 2 3; do echo "== parallel $i"; cargo test --release -p terrio --lib -- ops::warp 2>&1 | grep -E "FAILED|test result|panicked" -A4 | head -20; done
