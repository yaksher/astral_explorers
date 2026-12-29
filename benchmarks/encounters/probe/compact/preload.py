"""Private eager terrain input. No launch, lazy read, math or asset fallback."""
import json
import re
import zlib

from archive import MIB, bounded, require, sha

ATLAS = 'src/terrain/atlas.rs'
LAND = 'src/terrain/atlas/landing.rs'
TOTAL = 51_379_660
ORDER = 'ea68b719cd8cc421862969338f935c84d99e105abe71362a319e8fe4a8fe0d4d'
SEA = '3be7d82bd0f5026567e775d5c46f0a795b798af7b336804c1443ecce363a84f5'


def check_order(rows):
    require(sha(json.dumps(rows,sort_keys=True,separators=(',',':')).encode()) == ORDER,
            'terrain manifest drift')


def check_wire(stream, rows):
    """Offline wire contract. The Rust side additionally needs live pipe tests."""
    check_order(rows)
    for item in rows:
        block = stream.read(item['size'])
        require(len(block) == item['size'] and sha(block) == item['sha256']
                and zlib.crc32(block) == item['crc32'], 'terrain block mismatch')
    require(stream.read(1) == b'', 'unexpected trailing data')



def verified_blocks(source, rows):
    """Future dedicated stdin must receive these exact blocks in order, then EOF."""
    check_order(rows)
    for item in rows:
        name = item['name']
        require(re.fullmatch(r'[a-z-]+\.(dem|tile)', name), 'terrain filename')
        block = bounded(source/'content/terrain'/name, 6*MIB)
        require(len(block) == item['size'] and sha(block) == item['sha256']
                and zlib.crc32(block) == item['crc32'], 'terrain drift')
        yield block


def replace_once(text, key, value):
    require(text.count(key) == 1, 'missing or repeated anchor '+key)
    return text.replace(key, value)


def sources(source):
    atlas = (source/ATLAS).read_text()
    landing = (source/LAND).read_text()
    maps = re.findall(r'^        (\w+) => map!\("([a-z]+)", ([-0-9.]+), ([-0-9.]+)\),$',
                      atlas, re.MULTILINE)
    tiles = re.findall(r'static (REGION|DESCENT): Tile = Tile::new\(include_bytes!\(\s*'
                       r'"../../../content/terrain/([a-z-]+\.tile)"\s*\)\);', landing)
    require(len(maps) == 21 and [t[0] for t in tiles] == ['REGION', 'DESCENT'], 'terrain anchors')
    names = [m[1]+'.dem' for m in maps] + [name for _, name in tiles]
    directory = source/'content/terrain'
    require(len(set(names)) == 23 and set(names) == {p.name for p in directory.iterdir()
                                                     if p.suffix in ('.dem','.tile')}, 'terrain set')
    rows = []
    offset = 0
    for name in names:
        data = bounded(directory/name, 6*MIB)
        rows.append(dict(name=name, offset=offset, size=len(data), sha256=sha(data),
                         crc32=zlib.crc32(data)))
        offset += len(data)
    require(offset == TOTAL, 'terrain size')
    check_order(rows)
    sea = bounded(directory/'titan.sea', 2*MIB)
    require(len(sea) == 1398116 and sha(sea) == SEA, 'Titan shoreline drift')

    def segment(i):
        r = rows[i]
        a, b = r['offset'], r['offset'] + r['size']
        return f'checked(&data[{a}..{b}], {r["crc32"]})'

    # Keep the same Atlas and Tile constructors, including all validation.
    constructors = ''.join(f'        Atlas::new({segment(i)}, {low}, {high}), // {name}\n'
                           for i, (_, name, low, high) in enumerate(maps))
    cases = ''.join(f'        {body} => &maps[{i}],\n' for i, (body, *_) in enumerate(maps))
    prefix, delim, body = atlas.partition('/// Source data for terrain sampling')
    tail = '        Sun | Jupiter | Saturn | Uranus | Neptune => return None,'
    require(delim and body.count(tail) == 1 and body.count('map!(') == len(maps), 'atlas match')
    atlas = prefix + '''static MAPS: std::sync::OnceLock<[Atlas; 21]> = std::sync::OnceLock::new();

pub(crate) fn preload() {
    use std::io::Read;
    static INPUT: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    let mut input = std::io::stdin().lock();
    let mut buffer = vec![0u8; '''+str(TOTAL)+'''];
    input.read_exact(&mut buffer).unwrap();
    assert_eq!(input.read(&mut [0u8]).unwrap(), 0);
    assert!(INPUT.set(buffer).is_ok());
    let data = INPUT.get().unwrap();
    fn checked(block: &'static [u8], crc: u32) -> &'static [u8] {
        assert_eq!(crate::checkpoint::checksum(block), crc);
        block
    }
    assert!(MAPS.set([
''' + constructors + '''    ]).is_ok());
    landing::install('''+segment(21)+', '+segment(22)+''');
}

pub fn atlas(body: Body) -> Option<&'static Atlas> {
    use Body::*;
    let maps = MAPS.get().unwrap();
    Some(match body {
''' + cases + body[body.index(tail):]
    a = landing.index('static REGION:')
    b = landing.index('/// North-up,')
    tail = landing[b:]
    for tile, _ in tiles:
        tail = tail.replace(tile+'.', tile+'.get().unwrap().').replace('&'+tile, tile+'.get().unwrap()')
    landing = landing[:a]+'''static REGION: std::sync::OnceLock<Tile> = std::sync::OnceLock::new();
static DESCENT: std::sync::OnceLock<Tile> = std::sync::OnceLock::new();
pub(super) fn install(region: &'static [u8], descent: &'static [u8]) {
    assert!(REGION.set(Tile::new(region)).is_ok());
    assert!(DESCENT.set(Tile::new(descent)).is_ok());
}

'''+tail
    terrain = replace_once((source/'src/terrain.rs').read_text(), 'mod atlas;',
                           'mod atlas;\npub(crate) use atlas::preload;')
    require('include_bytes!' not in atlas+landing, 'embedded terrain remnant')
    return {ATLAS:atlas.encode(), LAND:landing.encode(), 'src/terrain.rs':terrain.encode()}, rows
