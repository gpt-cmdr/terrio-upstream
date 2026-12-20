source /mnt/fim-nas/jobs/ras-commander/warp-elision-20261220/common.sh; gdalenv
OBJDUMP=$(command -v objdump || command -v x86_64-conda-linux-gnu-objdump || command -v llvm-objdump); echo "objdump: $OBJDUMP"; [ -n "$OBJDUMP" ] || exit 3
J=/mnt/fim-nas/jobs/ras-commander/warp-elision-20261220
for n in base v1 v2; do echo "$n vfmadd/vfmsub/vfnm in whole binary: $($OBJDUMP -d $J/bin/$n/warp_el_bench | grep -cE 'vfmadd|vfmsub|vfnmadd|vfnmsub')"; done
echo "v2 four::*_avx2 functions:"
$OBJDUMP -d --no-show-raw-insn -C $J/bin/v2/warp_el_bench | awk '/^[0-9a-f]+ <.*four.*_avx2.*>:$/{p=1;print;next} /^$/{p=0} p' > /tmp/four_avx2.s
grep -E '^[0-9a-f]+ <' /tmp/four_avx2.s | head
echo "vector mul/add/sub/div: $(grep -cE 'vmulpd|vaddpd|vsubpd|vdivpd' /tmp/four_avx2.s)  fma: $(grep -cE 'vfm|vfnm' /tmp/four_avx2.s)"
