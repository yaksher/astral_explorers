// Test-only sample comparison using the existing production shader helpers.
kernel void emptySamples(texture2d<float> sky [[texture(0)]],texture2d<float> surface [[texture(1)]],texture2d<float> cloud [[texture(2)]],texture2d<float> tinySky [[texture(3)]],texture2d<float> tinySurface [[texture(4)]],texture2d<float> tinyCloud [[texture(5)]],texture2d<float,access::write> output [[texture(6)]],uint2 gid [[thread_position_in_grid]]){
    if(gid.x>=256||gid.y>=12)return;
    float u=(float(gid.x)+.37f)/256.f*1.4f-.2f;
    float v=fract(float(gid.x)*.6180339f)*1.4f-.2f;
    float2 uv=float2(u,v);
    float4 result;
    if(gid.y==0)result=sky.sample(skyFilter,uv,level(0.f));
    else if(gid.y==1)result=tinySky.sample(skyFilter,uv,level(0.f));
    else if(gid.y==2)result=surface.sample(skyFilter,uv,level(0.f));
    else if(gid.y==3)result=tinySurface.sample(skyFilter,uv,level(0.f));
    else if(gid.y==4)result=cloud.sample(skyFilter,uv,level(0.f));
    else if(gid.y==5)result=tinyCloud.sample(skyFilter,uv,level(0.f));
    else if(gid.y==6||gid.y==7){SkyLight light=gid.y==6?sampleSky(uv,sky,cloud):sampleSky(uv,tinySky,tinyCloud);result=float4(light.radiance,light.transmission.x);}
    else if(gid.y==8||gid.y==9){SkyLight light=gid.y==8?sampleSurface(uv,sky,surface,100.f,1.f,0.f):sampleSurface(uv,tinySky,tinySurface,100.f,1.f,0.f);result=float4(light.radiance,light.transmission.x);}
    else {SkyLight light=gid.y==10?sampleHaze(uv,surface,100.f,1.f,10.f):sampleHaze(uv,tinySurface,100.f,1.f,10.f);result=float4(light.radiance,light.transmission.x);}
    output.write(result,gid);
}
