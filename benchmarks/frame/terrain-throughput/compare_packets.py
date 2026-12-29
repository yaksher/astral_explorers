"""For KFR v25, identify any difference outside the backend's glyph positions."""
from struct import unpack_from
from locations import work, root, narrow

assert narrow
metal = (root/'target/study/base/flight.kfr').read_bytes()
assert metal == (work/'trial/flight.kfr').read_bytes()
vk = (work/'trial/vulkan.kfr').read_bytes()
assert metal[:4] == vk[:4] == b'KFR\x19' and len(metal) == len(vk)
# Tag + fixed header (32 B and 92 scene floats), then packed Shape records.
shape_count = unpack_from('<I',metal,404)[0]
after_shapes = 408 + 12*shape_count
glyph_count = unpack_from('<I',metal,after_shapes)[0]
start = after_shapes + 4
end = start + glyph_count*20
assert metal[:start] == vk[:start]
assert metal[end:-4] == vk[end:-4]  # Final four bytes checksum the whole packet.
changes = []
for i in range(start,end,20):
    assert metal[i+4:i+20] == vk[i+4:i+20],i
    if metal[i:i+4] != vk[i:i+4]:
        changes.append(abs(unpack_from('<f',vk,i)[0] - unpack_from('<f',metal,i)[0]))
print(shape_count,glyph_count,start,end,len(changes),max(changes,default=0))
