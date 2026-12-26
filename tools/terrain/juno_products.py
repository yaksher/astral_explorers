"""Pinned JunoCam frames and SPICE kernels for Ganymede stereo."""

from grid import source_path


IMAGE_ARCHIVE = "https://planetarydata.jpl.nasa.gov/img/data/juno/JNOJNC_0018/DATA/RDR/JUPITER/ORBIT_34/"
KERNEL_ARCHIVE = "https://naif.jpl.nasa.gov/pub/naif/JUNO/kernels/"
FRAMES = (
    "JNCR_2021158_34C00001_V01",
    "JNCR_2021158_34C00002_V01",
    "JNCR_2021158_34C00003_V01",
    "JNCR_2021158_34C00004_V01",
)
KERNELS = {
    "lsk/naif0012.tls": "678e32bdb5a744117a467cd9601cd6b373f0e9bc9bbde1371d5eee39600a039b",
    "sclk/JNO_SCLKSCET.00214.tsc": "3ca9f3476da1800eb73107ce244095a2a3426c7e716108be5ed069c24c0636d6",
    "pck/pck00010.tpc": "59468328349aa730d18bf1f8d7e86efe6e40b75dfb921908f99321b3a7a701d2",
    "fk/juno_v12.tf": "12a30da08609c1cd1b631b93910b4b6f4114380a761aafabbef077368860ef02",
    "ik/juno_junocam_v03.ti": "5dbbcefdf640829ebbb5430f6f9bc0b36481857b473459dc735954279708c7ab",
    "spk/spk_rec_210513_210630_210707.bsp": "1f7adf63f0ebd1d341b58dfa118a8639380918e0ceb8c6031508e039ff2a6643",
    "ck/juno_sc_rec_210607_210608_v01.bc": "9839a85c805dd7f4763800b76afb3720b9e12ff53d475150ec8319e414116e4f",
}
PHOTOS = {
    "JNCR_2021158_34C00001_V01.IMG": "6c8adefb437c9a6008a32cf1a881fb19051919e79d81a27ba570a8ea8b7579be",
    "JNCR_2021158_34C00001_V01.LBL": "e86a94c6ef7bff967fcff1831d2c95f98b9778cb3f58a398398c30859a63cf08",
    "JNCR_2021158_34C00002_V01.IMG": "cc80664f28450aff71fe60855a16189d87cc9ccc1fecae1296cb97783e519c6e",
    "JNCR_2021158_34C00002_V01.LBL": "f71d2efa7756b94a233efe1ab43c1298f0aaaa6375d869e05e2c3067efa1824a",
    "JNCR_2021158_34C00003_V01.IMG": "b51d3f2f93401206d91cbde2d4eaebee8be999990bc22b853e23e3020e0c2a62",
    "JNCR_2021158_34C00003_V01.LBL": "f06c5ef0a0c91b8b4d502903dc89c2a0b4b0a3d094444cdadb690ecf77e20667",
    "JNCR_2021158_34C00004_V01.IMG": "0f46e7b507c37b04d463318bcccd556d78e617b6797740eea8cec895fdc77bd6",
    "JNCR_2021158_34C00004_V01.LBL": "64df57d8dbd9c94b9facf0c003d47644a1627bbe28f8497a0a03c2937c24b0cd",
}


def products(cache, fetch):
    """Return verified source paths keyed by their original basenames."""
    paths = {}
    for name, sha256 in KERNELS.items():
        path = source_path(cache, KERNEL_ARCHIVE + name, sha256, fetch)
        paths[path.name] = path
    for name, sha256 in PHOTOS.items():
        path = source_path(cache, IMAGE_ARCHIVE + name, sha256, fetch)
        paths[path.name] = path
    return paths
