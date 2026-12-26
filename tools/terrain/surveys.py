"""Public inner Solar System height and radius grids with their product labels."""

import re
from urllib.parse import urljoin


PDS = "https://pds-geosciences.wustl.edu/"
MIT = "https://imbrium.mit.edu/DATA/"
MOLA = PDS + "mgs/urn-nasa-pds-mgs_mola_topography_derived/"
MLA = PDS + "messenger/mess-e_v_h-mla-3_4-cdr_rdr-data-v2/messmla_2101/gdr/img/"
GXDR = PDS + "mgn/urn-nasa-pds-magellan_gxdr/data/"
STEREO = PDS + "mgn/urn-nasa-pds-magellan_stereo_topography/data/"
TOPO = PDS + "mgn/mgn-v-rss-5-gravity-l2-v1/mg_5201/topo/"
ETOPO = "https://www.ngdc.noaa.gov/mgg/global/relief/ETOPO2022/data/"
USGS = "https://planetarymaps.usgs.gov/mosaic/"
ASTRO = "https://astrogeology.usgs.gov/search/map/"
PGDA = "https://pgda.gsfc.nasa.gov/"
TC = "https://astrogeo-ard.s3-us-west-2.amazonaws.com/moon/kaguya/terrain_camera/usgs_dtms_v2/"
TC_RECORD = ("https://stac.astrogeology.usgs.gov/api/collections/"
             "kaguya_terrain_camera_usgs_dtms_v2_equi/items/")
LANDING = (
    "TC1W2B0_01_05791S002E2617__TC2W2B0_01_05791N001E2617",
    "TC1W2B0_01_04947S004E2618__TC2W2B0_01_04947N003E2618",
    "TC1W2B0_01_02781N005E2615__TC2W2B0_01_02781S002E2615",
)


def landing_strips():
    for pair in LANDING:
        yield ("Moon", "satellite", "elevation", "Kaguya TC v2 " + pair,
               TC_RECORD + pair, "TIF", f"{TC}{pair}/{pair}-DEM.tif")


def mercury_poles():
    for grid in ("65N250M", "55N500M"):
        yield ("Mercury", "planet", "elevation", "Adjusted MESSENGER MLA " + grid,
               PGDA + "products/87", "TIF", PGDA + f"data/MercuryDEMs/HDEM_{grid}.tif")
    for suffix, kind in (("stack_125mpp.cub", "CUB"), ("raw.zip", "ZIP")):
        yield ("Mercury", "planet", "elevation", "Barker MLA/MDIS Prokofiev 125 m",
               PGDA + "products/85", kind, PGDA + "data/Barker_Prokofiev/Barker_Prokofiev_" + suffix)
    for suffix, label in (("", "interpolated"), ("_filled", "filled")):
        yield ("Mercury", "planet", "elevation", "Bertone MDIS-NAC 75S 250 m " + label,
               "https://doi.org/10.5281/zenodo.19740142", "TIF",
               f"https://zenodo.org/records/19740142/files/HDEM_75S250M_ref2439p4km{suffix}.tif")


def names(listing, url):
    """Only accept files directly in this directory, including absolute IIS paths."""
    links = {urljoin(url, item) for item in re.findall(r'href="([^"]+)"', listing, re.I)}
    return {item[len(url):] for item in links
            if item.startswith(url) and re.fullmatch(r"[\w.-]+", item[len(url):])}


def labelled(read, key, url, body, instrument, pattern, label, product="elevation"):
    files = names(read(key + ".html", url), url)
    grids = sorted(name for name in files if re.fullmatch(pattern, name))
    if not grids:
        raise ValueError(f"Missing {instrument} grids in {url}")
    for name in grids:
        stem, extension = name.rsplit(".", 1)
        if stem + label not in files:
            raise ValueError(f"Missing label for {url}{name}")
        kind = "satellite" if body == "Moon" else "planet"
        role = "radius" if body == "Mars" and name.startswith("megr") else product
        yield (body, kind, role, f"{instrument} {stem}", url + stem + label,
               extension.upper(), url + name)


def etopo(read):
    for interval in ("15s", "30s", "60s"):
        for layer in ("bed", "surface"):
            url = f"{ETOPO}{interval}/{interval}_{layer}_elev_gtif/"
            listing = read(f"etopo-{interval[:-1]}{layer}.html", url)
            pattern = rf"ETOPO_2022_v1_{interval}_[NS]\d{{2}}[EW]\d{{3}}_{layer}\.tif"
            files = sorted(n for n in names(listing, url) if re.fullmatch(pattern, n))
            # The fine bedrock directory contains only tiles that differ.
            expected = {"bed": 62, "surface": 288}[layer] if interval == "15s" else 1
            if len(files) != expected:
                raise ValueError(f"Check ETOPO 2022 v1 {interval} {layer} tile count")
            for name in files:
                yield ("Earth", "planet", "elevation", name[:-4], url, "TIF", url + name)


def planetary(read):
    for name, folder in (("global", "CYLINDRICAL"), ("polar", "POLAR")):
        # LDEC stores laser shot counts. LDRM and LDSM are other derivatives.
        yield from labelled(read, "lola-" + name, MIT + f"LOLA_GDR/{folder}/IMG/",
                            "Moon", "LRO LOLA", r"LDEM_\w+\.IMG", ".LBL")
    for name in ("global", "tiles"):
        yield from labelled(read, "sldem-" + name, MIT + f"SLDEM2015/{name.upper()}/FLOAT_IMG/",
                            "Moon", "LOLA/Kaguya", r"SLDEM2015_\d+_\w+_FLOAT\.IMG", ".LBL")
        yield from labelled(read, "sldem-jp2-" + name, MIT + f"SLDEM2015/{name.upper()}/JP2/",
                            "Moon", "LOLA/Kaguya", r"SLDEM2015_\d+_\w+\.JP2", "_JP2.LBL")
    for folder in ("meg004", "meg016", "meg032", "meg064", "meg128", "polar"):
        yield from labelled(read, "mola-" + folder, MOLA + folder + "/", "Mars",
                            "MGS MOLA " + folder, r"meg[tr]\w+\.img", ".xml")
    yield from labelled(read, "mla", MLA, "Mercury", "MESSENGER MLA", r"hdem_\w+\.img", ".lbl")
    for folder in ("sinusoidal", "mercator", "north", "south"):
        yield from labelled(read, "gtdr-" + folder, GXDR + folder + "/", "Venus",
                            "Magellan GTDR", r"gtdr_(?:sinus|merc|north|south)\.img",
                            ".xml", "radius")
    yield from labelled(read, "magellan", STEREO, "Venus", "Magellan SAR stereo",
                        r"mosaic_allstereo\.img", ".xml", "radius")
    yield from labelled(read, "vtopo", TOPO, "Venus", "Magellan gravity team",
                        r"topo(?:grd)?\.dat", ".xml")


def mosaics():
    for body, product, page, filename in (
        ("Mercury", "MESSENGER MDIS 665 m v2", "mercury_messenger_global_dem_665m",
         "Mercury_Messenger_USGS_DEM_Global_665m_v2.tif"),
        ("Mars", "HRSC/MOLA 200 m v2", "mars_mgs_mola_mex_hrsc_blended_dem_global_200m",
         "Mars/HRSC_MOLA_Blend/Mars_HRSC_MOLA_BlendDEM_Global_200mp_v2.tif"),
        ("Moon", "LRO LOLA 118 m March 2014", "moon_lro_lola_dem_118m",
         "Lunar_LRO_LOLA_Global_LDEM_118m_Mar2014.tif"),
        ("Moon", "LOLA/Kaguya 60S to 60N 59 m", "moon_lro_lola_selene_kaguya_tc_dem_merge_60n60s_59m",
         "LolaKaguya_Topo/Lunar_LRO_LOLAKaguya_DEMmerge_60N60S_512ppd.tif"),
    ):
        yield (body, "satellite" if body == "Moon" else "planet", "elevation",
               "USGS " + product, ASTRO + page, "TIF", USGS + filename)
