"""ras2fim-viewer-wasm pipeline/fim1d/depth_pmtiles.py `colourise` (blues ramp of
pipeline/common/ramp.py), reproduced to make the RGBA input of the depth PMTiles write.
Usage: python colourise.py depth.tif rgba.tif depth_max_ft"""
import sys
import numpy as np
from osgeo import gdal

gdal.UseExceptions()
POINTS = [(0.00, 234, 243, 251), (0.25, 158, 202, 225), (0.50, 66, 146, 198), (0.75, 8, 81, 156), (1.00, 8, 48, 107)]


def table():
    positions = np.array([p[0] for p in POINTS])
    out = np.zeros((256, 3), dtype=np.uint8)
    x = np.linspace(0.0, 1.0, 256)
    for channel in range(3):
        values = np.array([p[channel + 1] for p in POINTS], dtype=float)
        out[:, channel] = np.interp(x, positions, values).astype(np.uint8)
    return out


def main(cog, rgba_path, depth_max_ft):
    source = gdal.Open(cog)
    band = source.GetRasterBand(1)
    nodata = band.GetNoDataValue()
    data = band.ReadAsArray().astype("float32")
    wet = np.isfinite(data)
    if nodata is not None:
        wet &= data != nodata
    wet &= data > 0
    index = (np.clip(data / depth_max_ft, 0.0, 1.0) * 255).astype(np.uint8)
    out = gdal.GetDriverByName("GTiff").Create(rgba_path, source.RasterXSize, source.RasterYSize, 4, gdal.GDT_Byte,
                                               options=["COMPRESS=DEFLATE", "TILED=YES"])
    out.SetGeoTransform(source.GetGeoTransform())
    out.SetProjection(source.GetProjection())
    coloured = table()[index]
    for channel in range(3):
        out.GetRasterBand(channel + 1).WriteArray(coloured[:, :, channel])
    out.GetRasterBand(4).WriteArray(np.where(wet, 255, 0).astype(np.uint8))
    out.FlushCache()
    print(rgba_path, int(wet.sum()), "wet cells")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], float(sys.argv[3]))
