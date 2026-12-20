# Shared environment for the warp-elision jobs (sourced).
J=/mnt/fim-nas/jobs/ras-commander/warp-elision-20261220
J0=/mnt/fim-nas/jobs/ras-commander/terrio-conformance-20261218
BDATA=/mnt/fim-nas/jobs/ras-commander/cand-bench-20261219/data
export MAMBA_ROOT_PREFIX=$J0/mamba RUSTUP_HOME=$J0/rustup
export CARGO_NET_RETRY=10 CARGO_HTTP_TIMEOUT=60
export CARGO_HOME=/mnt/fim-nas/jobs/ras-commander/upstream-prs-20261220/cargo PATH=$J0/cargo/bin:$PATH CARGO_INCREMENTAL=0 CARGO_TERM_COLOR=never
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0
gdalenv() {
  eval "$("$J0/bin/micromamba" shell hook -s bash)"; set +u; micromamba activate gdal313; set -u
  export AR=$(command -v x86_64-conda-linux-gnu-ar || command -v gcc-ar) CC=$(command -v gcc) CXX=$(command -v g++)
}
ref_of() { case $1 in
  base) echo warp-el/base ;;
  v1) echo perf/warp-footprint-elision ;;
  v2) echo perf/warp-footprint-elision-avx2 ;;
esac; }
checkout() {
  local name=$1 ref; ref=$(ref_of "$name")
  [ -d "$J/src" ] || git clone -q --no-checkout "$J/we.bundle" "$J/src"
  git -C "$J/src" fetch -q -f --update-head-ok "$J/we.bundle" '+refs/heads/*:refs/heads/*'
  local wt=$J/wt-$name
  if [ ! -d "$wt" ]; then git -C "$J/src" worktree add -q -f --detach "$wt" "$ref"; else git -C "$wt" checkout -q -f --detach "$ref"; fi
  echo "$wt"
}
