// Decision/invalidations only; native capture verifies actual GPU bytes.
#include "../../../native/vulkan/scenery_residency.h"
#include <assert.h>
#include <stdio.h>
int main(void){
    SceneryResidency s={0};
    assert(scenery_needs_upload(&s,false,0,17,4,2));
    assert(!scenery_needs_upload(&s,false,0,0,0,0));
    scenery_uploaded(&s,0,17,4,2);
    assert(!scenery_needs_upload(&s,false,0,17,4,2));
    assert(scenery_needs_upload(&s,true,0,17,4,2));
    assert(scenery_needs_upload(&s,false,1,17,4,2));
    assert(scenery_needs_upload(&s,false,0,18,4,2));
    assert(scenery_needs_upload(&s,false,0,17,3,2));
    assert(scenery_needs_upload(&s,false,0,17,4,3));
    // Bay/overview with no scenery, then exact prior completed batch.
    assert(!scenery_needs_upload(&s,false,1,0,0,0));
    assert(!scenery_needs_upload(&s,false,0,17,4,2));
    scenery_uploaded(&s,1,18,0,0);
    assert(scenery_needs_upload(&s,false,0,17,4,2));
    assert(!scenery_needs_upload(&s,false,1,18,0,0));
    puts("scenery residency: first upload, exact reuse, force replay, revision/count invalidation, empty gap passed");
}
