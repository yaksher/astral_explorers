#pragma once
/* Diagnostic-only Vulkan chart predicate. Not enabled by the ordinary host.
 * Proof/numeric envelope: benchmarks/sky/qualification/empty-map-sky.
 * This does not alter the scene or atmospheric/terrain selection. */
#include <stdbool.h>
#include <math.h>
static inline bool empty_sky_certified_map(const float s[92]) {
    if(s[2]!=2.f)return false;
    double w=s[0],h=s[1],cx=s[16],cy=s[17],f=s[18];
    double x=s[35],y=s[36],z=s[37],r=s[38],depth=s[29],key=s[42];
    if(!isfinite(w)||!isfinite(h)||!isfinite(cx)||!isfinite(cy)||!isfinite(f)||
       !isfinite(x)||!isfinite(y)||!isfinite(z)||!isfinite(r)||!isfinite(depth)||!isfinite(key))return false;
    if(w<64||w>8192||h<64||h>8192||cx<0||cx>w||cy<0||cy>h||f<32||f>32768||
       r<1000||r>1e12||depth<0||depth>1e12||key<0||key>32767||key!=floor(key))return false;
    int style=(int)key&127;
    if(style>19||fabs(x)>1e18||fabs(y)>1e18||fabs(z)>1e18)return false;
    if(style==0)depth=70000.; /* Actual shader's WorldEarth depth override. */
    double margin=16.*(r+depth)+.01*(fabs(x)+fabs(y)+fabs(z));
    /* Padded chart planes: only use a strict, very large exclusion margin. */
    double xmin=(-cx-4.)/f,xmax=(w-cx+4.)/f,ymin=(cy-h-4.)/f,ymax=(cy+4.)/f;
    const double normals[5][3]={{0,0,1},{1,0,-xmin},{-1,0,xmax},{0,1,-ymin},{0,-1,ymax}};
    for(unsigned i=0;i<5;i++){
        double a=normals[i][0],b=normals[i][1],c=normals[i][2];
        double d=-(a*x+b*y+c*z)/sqrt(a*a+b*b+c*c);
        if(d>margin)return true;
    }
    return false;
}
