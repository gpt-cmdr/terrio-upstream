# Stage: release unit tests of ops::warp (every warp test) for one ref, on the node.
set -euo pipefail
source /mnt/fim-nas/jobs/ras-commander/warp-elision-20261220/common.sh
gdalenv
NAME=$1; shift
WT=$(checkout "$NAME")
cd "$WT"
export CARGO_TARGET_DIR=/tmp/warp-el-test-target
echo "== TEST $NAME $(git rev-parse HEAD)"
cargo test --release -p terrio --lib -- ops::warp "$@" 2>&1 | grep -E "^test .*(FAILED|ignored)|^test result|panicked|^error|^failures:|^    [a-z_:]+$" | head -80
echo TEST_DONE "$NAME"
