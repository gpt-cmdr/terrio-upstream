# Stage: release build of the warp_el_bench harness against one ref.
# Usage: bash $J/build.sh <name>
set -euo pipefail
source /mnt/fim-nas/jobs/ras-commander/warp-elision-20261220/common.sh
gdalenv
NAME=$1; OUT=${2:-$1}
WT=$(checkout "$NAME")
cd "$WT"
export CARGO_TARGET_DIR=/tmp/warp-el-target
{ echo "== $NAME $(git rev-parse HEAD) on $(hostname)"; rustc --version; cargo --version; } | tee "$J/bin-$OUT.env"
cp "$J/warp_el_bench_d.rs" crates/terrio/examples/warp_el_bench.rs
cargo build --release -p terrio --example warp_el_bench
mkdir -p "$J/bin/$OUT"
cp -f "$CARGO_TARGET_DIR/release/examples/warp_el_bench" "$J/bin/$OUT/"
rm -f crates/terrio/examples/warp_el_bench.rs
git rev-parse HEAD > "$J/bin/$OUT/REV"
echo BUILD_OK "$OUT"
