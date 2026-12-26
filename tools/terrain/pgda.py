"""NASA Planetary Geodynamics Data Archive lunar terrain and companion records."""

from html.parser import HTMLParser
import json
from pathlib import PurePosixPath
import re
from urllib.parse import urljoin

from surveys import PGDA


class Links(HTMLParser):
    """PGDA uses both quoted and unquoted href attributes."""

    def __init__(self, page):
        super().__init__()
        self.page = page
        self.urls = set()

    def handle_starttag(self, tag, attrs):
        if tag == "a" and (href := dict(attrs).get("href")):
            self.urls.add(urljoin(self.page, href))


def grids(html, page, pattern):
    links = Links(page)
    links.feed(html)
    links.close()
    root = PGDA + "data/"
    return sorted(url for url in links.urls
                  if url.startswith(root) and re.fullmatch(pattern, url[len(root):]))


def artemis(record):
    # The 13 archives contain many camera frames and quality rasters each.
    # The actual 5 m DEM is A3nn_GLDELEV_005.tif in the top-level directory.
    sites = {}
    for item in record["files"]:
        name = item["key"]
        if match := re.fullmatch(r"A3CLR22_(\d+)_([a-zA-Z0-9_]+)\.zip", name):
            site = int(match[1])
            if site in sites:
                raise ValueError("Duplicate Artemis landing region")
            sites[site] = (name, match[2].replace("_", " "))
    if record["id"] != 17954508 or set(sites) != set(range(13)):
        raise ValueError("Check the 13 Artemis candidate regions")
    for site, (name, label) in sorted(sites.items()):
        yield ("Moon", "satellite", "elevation", f"LROC NAC SfS 5 m A3{site:02d} {label}",
               "https://doi.org/10.5281/zenodo.17954508", "ZIP",
               "https://zenodo.org/records/17954508/files/" + name)


def lunar(read):
    for number, count, label, pattern in (
        (78, 27, "LOLA site", r"LOLA_5mpp/(\w+)/\1_final_adj_5mpp_surf\.tif"),
        (90, 8, "LOLA south", r"LOLA_20mpp/LDEM_\d+S_\d+MPP_ADJ\.TIF"),
        (95, 6, "LOLA MOON_PA DE421", r"LOLA_PA/LDEM(?:64|128)_PA_(?:pixel|gridline)_202405\.(?:tif|grd)"),
        (92, 1, "LuNaMaps lunar approach SfS", r"LargeDEM/share_hls_v2_mar\.tar"),
    ):
        page = f"{PGDA}products/{number}"
        files = grids(read(f"pgda-{number}.html", page), page, pattern)
        if len(files) != count:
            raise ValueError(f"Check {label} links at {page}, expected {count} terrain files")
        for url in files:
            path = PurePosixPath(url)
            yield ("Moon", "satellite", "elevation", label + " " + path.stem,
                   page, path.suffix[1:].upper(), url)
    yield from artemis(json.loads(read("zen-17954508.json", "https://zenodo.org/api/records/17954508")))
