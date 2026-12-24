// Appended only to the T08 test library. Exercise the production hull
// struct between an unaligned-to-16 normal and a column-major transform.
struct ContractRecord {
    HullVertex hull;
    float4x4 basis;
    uint4 tags;
};

kernel void contractRead(device const ContractRecord *input [[buffer(0)]],
                         device uint4 *out [[buffer(1)]],
                         constant uint &count [[buffer(2)]],
                         uint id [[thread_position_in_grid]]) {
    if(id>=count)return;
    // Leave the first instance in place, but draw the remainder in reverse.
    ContractRecord r=input[id==0 ? 0 : count-id];
    out[id*4]=uint4(uint3(float3(r.hull.pos)),r.hull.color);
    out[id*4+1]=uint4(uint3(float3(r.hull.normal)),r.hull.part);
    out[id*4+2]=uint4(r.basis*float4(1,2,4,8));
    out[id*4+3]=r.tags ^ uint4(r.hull.logical,r.hull.slot,0,0);
}
