// Evaluate the same baked inputs as skyView without ray steps or screen filters.
// x = raw periodic texture (positive control), y = production density,
// z = density with the climate fixed, w = production humidity.
float4 chordField(float d, float2 az, uint axis, float period, float lod,
                  texture3d<float> volume, texturecube<float> weather) {
    float r = cloudBase + 1.f;
    float3 p = float3(d, sqrt(r*r-d*d)*az);
    p = axis % 3 == 0 ? p : (axis % 3 == 1 ? p.zxy : p.yzx);
    float raw = volume.sample(cloudSampler, p/period, level(0.f)).r;
    // Invert the stock shape rotation. Also test the three unrotated axes.
    if (axis >= 3) p = (2.f*(p+p.zxy)-p.yzx)/3.f;
    float4 local = cloudWeather(p,lod,weather,cloudWind(0.f));
    float h = cloudHeight(p);
    return float4(raw, cloudDensity(p,h,lod,volume,local,true),
                  cloudDensity(p,h,lod,volume,float4(.56f,.12f,.5f,.5f),true),local.r);
}

// Cross a base weather texel knot in one direction or the other.
// Texture reads interpolate through centres at (i + .5)/512.
float4 atKnot(float2 uv, uint face, float lod, texture3d<float> volume,
              texturecube<float> weather, texturecube<float> ice) {
    float3 p = (cloudBase+1.f)*normalize(weatherDirection(uv,face));
    float4 local = cloudWeather(p,lod,weather,cloudWind(0.f));
    return float4(weather.sample(weatherSampler,p,level(0.f)).r,
                  local.r,cloudDensity(p,cloudHeight(p),lod,volume,local,true),
                  ice.sample(weatherSampler,p,level(0.f)).r);
}

kernel void fieldGrid(device float4* out [[buffer(0)]], constant float* periods [[buffer(1)]],
                      texture3d<float> volume [[texture(0)]],
                      texturecube<float> weather [[texture(1)]], texturecube<float> ice [[texture(2)]],
                      uint2 id [[thread_position_in_grid]], uint2 size [[threads_per_grid]]) {
    float u = (float(id.x)+.5f)/float(size.x);
    float a = 2.f*M_PI_F*u;
    uint axis = id.y%6;
    float lod = id.y<6 ? 0.f : 3.f;
    uint start = (id.y*size.x + id.x)*20;
    for (uint i = 0; i < 15; ++i) {
        float period = periods[i/3];
        float d = period*.5f*(.84f+float(i%3)*.16f);
        float2 az = float2(cos(a),sin(a));
        float4 delta = chordField(d,az,axis,period,lod,volume,weather)
                     - chordField(-d,az,axis,period,lod,volume,weather);
        out[start+i] = delta*delta;
    }
    // Each row crosses one axis on a face with a non-repeating transverse
    // coordinate. A matched half-cell shift controls for natural curvature.
    float2 coord = float2(2.f+float(id.x%508),2.f+fract(u*2531.f)*508.f);
    for (uint i = 0; i < 4; ++i) {
        float2 raw = (coord+float2(.5f+.5f*float(i%2),0.f))/256.f-1.f;
        float2 uv = i<2 ? raw : raw.yx;
        float2 step = (i<2 ? float2(1,0) : float2(0,1))/2048.f;
        float4 d2 = atKnot(uv-step,axis,lod,volume,weather,ice)
                  + atKnot(uv+step,axis,lod,volume,weather,ice)
                  - 2.f*atKnot(uv,axis,lod,volume,weather,ice);
        out[start+15+i] = abs(d2);
    }
    // Straddle each edge on each of the six faces in turn.
    float4 peak = 0.f;
    for (uint i = 0; i < 4; ++i) {
        float2 edge = float2(i%2 ? 1.f : -1.f,2.f*u-1.f);
        if (i>=2) edge = edge.yx;
        float4 jump = atKnot(edge*.99999f,axis,lod,volume,weather,ice)
                    - atKnot(edge*1.00001f,axis,lod,volume,weather,ice);
        peak = max(peak,abs(jump));
    }
    out[start+19] = peak;
}
