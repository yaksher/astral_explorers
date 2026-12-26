// Test the exact shared production helper, no game or simulation inputs.
#include "../../../../native/sky_cache.h"
#include <assert.h>
#include <stdio.h>

static void chart(float s[92],unsigned key,unsigned quality,float phase){
    memset(s,0,92*sizeof(float));
    s[0]=1440.f;s[1]=900.f;s[2]=2.f;
    s[7]=phase;s[18]=1050.f;s[30]=(float)quality;
    s[37]=20000000.f;s[38]=6400000.f;s[42]=(float)key;
}
static bool expected(bool qualified){
#ifdef ASTRAL_EXPLORERS_DEV_SHADERS
    (void)qualified;
    return false;
#else
    return qualified;
#endif
}
static void sequence(const char *name,unsigned key,unsigned quality,bool eligible){
    float a[92],b[92];
    bool valid=false;
    unsigned before=0,after=0;
    for(unsigned frame=0;frame<180;frame++){
        chart(b,key,quality,frame/180.f);
        // Every phase differs. Keep everything else fixed.
        before++;
        if(!valid||!sky_scene_equal(a,b)){
            after++;
            memcpy(a,b,sizeof(a));valid=true;
        }
    }
    assert(after==(expected(eligible)?1u:180u));
    printf("%s baseline=%u candidate=%u skipped=%u\n",name,before,after,before-after);
}
int main(void){
    float a[92],b[92];
    unsigned classifications=0;
    // Every possible packed 15-bit atmosphere key and all four presets.
    for(unsigned key=0;key<=32767;key++)for(unsigned q=0;q<4;q++){
        chart(a,key,q,0.f);chart(b,key,q,1.f);
        unsigned style=key&127;
        bool eligible=style<=19 && (style!=0||q==0);
        assert(sky_scene_equal(a,b)==expected(eligible));
        assert(sky_scene_equal(b,a)==expected(eligible));
        assert(sky_scene_equal(a,a));
        classifications++;
    }
    // Every other word remains bitwise identity, including signed zero.
    chart(a,1,0,.1f);
    for(unsigned i=0;i<92;i++)if(i!=7){
        memcpy(b,a,sizeof(b));b[7]=.2f;
        if(a[i]==0.f)b[i]=-0.f;
        else { uint32_t bits;memcpy(&bits,a+i,sizeof(bits));bits^=1u;memcpy(b+i,&bits,sizeof(bits)); }
        assert(memcmp(a+i,b+i,sizeof(float)));
        assert(!sky_scene_equal(a,b));
    }
    // Fractional/unknown/out-of-range selector and preset, invalid phase,
    // non-chart and identical malformed remaining word all fail closed.
    struct { unsigned slot; float value; } invalid[]={
        {2,0.f},{2,1.f},{2,3.f},{2,NAN},{42,-1.f},{42,1.5f},{42,32768.f},
        {42,20.f},{42,127.f},{42,NAN},{42,INFINITY},
        {30,-1.f},{30,.5f},{30,4.f},{30,NAN},{30,INFINITY},
        {7,-.1f},{7,1.1f},{7,NAN},{7,INFINITY},{39,NAN},{39,INFINITY}
    };
    for(unsigned i=0;i<sizeof(invalid)/sizeof(invalid[0]);i++){
        chart(a,1,0,.1f);chart(b,1,0,.2f);
        unsigned slot=invalid[i].slot;
        b[slot]=invalid[i].value;
        assert(!sky_scene_equal(a,b));
        if(slot!=7){
            a[slot]=b[slot];
            assert(!sky_scene_equal(a,b));
        }
        // Exact identity is still the old memcmp shortcut.
        assert(sky_scene_equal(b,b));
    }
    // Ordinary static non-cloudy states and active Earth controls.
    sequence("Moon chart",1,2,true);
    sequence("Mars chart",7,3,true);
    sequence("Earth chart clouds Off",0,0,true);
    sequence("Earth chart clouds Fast",0,1,false);
    sequence("Earth chart clouds Balanced",0,2,false);
    sequence("Earth chart clouds High",0,3,false);
    printf("PASS: %u packed-key/preset pairs in both directions; 91 exact remaining words; %zu invalid cases\n",
           classifications,sizeof(invalid)/sizeof(invalid[0]));
}
