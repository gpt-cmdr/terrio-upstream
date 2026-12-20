set -euo pipefail
source /mnt/fim-nas/jobs/ras-commander/warp-elision-20261220/common.sh
gdalenv
cd $J/data
for f in dem_utm dem_utm_3b u8_utm u8_utm_3b; do gdal_translate -q -a_nodata none -co TILED=YES -co COMPRESS=LZW $f.tif ${f}_nond.tif; gdalinfo ${f}_nond.tif | grep -c NoData || true; done
echo PREP_NOND_OK
