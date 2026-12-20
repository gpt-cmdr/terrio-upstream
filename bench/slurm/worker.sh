#!/usr/bin/env bash
#SBATCH --partition=clb
#SBATCH --account=ras-commander
#SBATCH --nodelist=clb13-slurm
#SBATCH --exclusive
#SBATCH --cpus-per-task=8
#SBATCH --mem=44G
#SBATCH --time=14:00:00
#SBATCH --output=/mnt/fim-nas/jobs/ras-commander/warp-elision-20261220/logs/%x-%j.log
# Holds clb13 (the whole node) for the series, so that builds and timings of upstream main and of
# each variant run on one machine. Runs the stage scripts dropped into queue/ one at a time, in
# name order, until queue/STOP exists.
set -uo pipefail
J=/mnt/fim-nas/jobs/ras-commander/warp-elision-20261220
Q=$J/queue; mkdir -p "$Q/done" "$Q/logs"
{ echo "host $(hostname) job ${SLURM_JOB_ID:-} $(date -u +%FT%TZ)"; lscpu | grep -E 'Model name|^CPU\(s\)'; free -g | head -2; df -h /tmp | tail -1; } > "$J/worker-env.txt"
while [ ! -f "$Q/STOP" ]; do
  next=$(ls "$Q"/*.sh 2>/dev/null | sort | head -1)
  if [ -z "$next" ]; then sleep 15; continue; fi
  b=$(basename "$next" .sh)
  mv "$next" "$Q/running-$b.sh.run"
  echo "$(date -u +%FT%TZ) start $b" >> "$Q/worker.log"
  bash "$Q/running-$b.sh.run" > "$Q/logs/$b.log" 2>&1
  rc=$?
  echo "rc=$rc" >> "$Q/logs/$b.log"
  mv "$Q/running-$b.sh.run" "$Q/done/$b.sh"
  echo "$(date -u +%FT%TZ) end $b rc=$rc" >> "$Q/worker.log"
done
echo "$(date -u +%FT%TZ) stop" >> "$Q/worker.log"
