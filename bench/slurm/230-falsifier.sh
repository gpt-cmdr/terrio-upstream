set -uo pipefail
source /mnt/fim-nas/jobs/ras-commander/warp-elision-20261220/common.sh
gdalenv
cd $J/wt-v1
export CARGO_TARGET_DIR=/tmp/warp-el-test-target
git rev-parse HEAD
cargo test --release -p terrio --lib -- elision_never_certifies_a_footprint_the_four 2>&1 | grep -vE "^\s+Compiling|^warning" | tail -30
