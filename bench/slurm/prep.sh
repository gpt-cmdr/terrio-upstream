# Stage: benchmark inputs, made from the USGS 1" DEM of cand-bench and a ras2fim depth COG.
set -euo pipefail
source /mnt/fim-nas/jobs/ras-commander/warp-elision-20261220/common.sh
gdalenv
D=$J/data; mkdir -p $D; cd $D
CO="-co TILED=YES -co COMPRESS=LZW"
# UTM 13N, 30 m, Float32, nodata -9999 (the collar outside the DEM tile is nodata).
gdalwarp -q -overwrite -t_srs EPSG:26913 -tr 30 30 -r bilinear -ot Float32 -dstnodata -9999 $CO -co PREDICTOR=3 $BDATA/dem.tif dem_utm.tif
gdal_calc -A dem_utm.tif --outfile=b2.tif --type=Float32 --NoDataValue=-9999 --calc="A*0.5+100" --quiet --overwrite
gdal_calc -A dem_utm.tif --outfile=b3.tif --type=Float32 --NoDataValue=-9999 --calc="3000-A" --quiet --overwrite
gdalbuildvrt -q -overwrite -separate f3.vrt dem_utm.tif b2.tif b3.tif
gdal_translate -q $CO -co PREDICTOR=3 f3.vrt dem_utm_3b.tif
# Byte classes 1..255 with nodata 0.
gdal_calc -A dem_utm.tif --outfile=u8_utm.tif --type=Byte --NoDataValue=0 --calc="clip((A-1500)/10,1,255)" --quiet --overwrite --co TILED=YES --co COMPRESS=LZW
gdal_calc -A dem_utm.tif --outfile=u2.tif --type=Byte --NoDataValue=0 --calc="clip((A-1400)/9,1,255)" --quiet --overwrite
gdal_calc -A dem_utm.tif --outfile=u3.tif --type=Byte --NoDataValue=0 --calc="clip((A-1600)/11,1,255)" --quiet --overwrite
gdalbuildvrt -q -overwrite -separate u3.vrt u8_utm.tif u2.tif u3.tif
gdal_translate -q $CO u3.vrt u8_utm_3b.tif
# Near the pole: the DEM's samples on a 1 km polar stereographic grid centred on the north pole.
gdal_translate -q -a_srs EPSG:3413 -a_ullr -1806000 1806000 1806000 -1806000 $CO $BDATA/dem.tif polar.tif
# Downstream: a ras2fim depth COG (EPSG:4326, Float32, nodata -9999) and a UTM depth-like grid
# (valley floors below 2300 m wet, 0..~80 ft), each colourised as depth_pmtiles.py does.
cp -f $J/depth_071.tif depth_4326.tif
gdal_calc -A dem_utm.tif --outfile=depth_utm.tif --type=Float32 --NoDataValue=-9999 --calc="where((A>-1000)*(A<2300),(2300-A)*0.25,-9999)" --quiet --overwrite --co TILED=YES --co COMPRESS=LZW --co PREDICTOR=3
python $J/colourise.py depth_4326.tif rgba_4326.tif 30
python $J/colourise.py depth_utm.tif rgba_utm.tif 80
rm -f b2.tif b3.tif u2.tif u3.tif
for f in dem_utm.tif dem_utm_3b.tif u8_utm.tif u8_utm_3b.tif polar.tif depth_4326.tif depth_utm.tif rgba_4326.tif rgba_utm.tif; do
  echo "$f $(gdalinfo $f | grep -m1 'Size is') $(gdalinfo $f | grep -c '^Band') bands $(gdalinfo $f | grep -m1 -o 'Type=[A-Za-z0-9]*') $(gdalinfo $f | grep -m1 'NoData')"
done
echo PREP_OK
