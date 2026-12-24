// cc -std=c11 -Wall -Wextra -Werror benchmarks/host/address_input.c -o /tmp/address-input && /tmp/address-input
#include "../../native/vulkan/address_input.h"
#include <assert.h>

int main(void) {
    Input in={0};
    // SDL committed text events may contain several digits (including
    // numpad input); key-down must not duplicate this text.
    address_text(&in,"127.");
    address_text(&in,"0.0.1");
    assert(!memcmp(in.addressEdits,"127.0.0.1",10));
    address_text(&in,"J");
    assert(!memcmp(in.addressEdits,"127.0.0.1",10));
    address_replace(&in,"192.168.100.123");
    assert(in.addressEdits[0]==1);
    assert(!memcmp(in.addressEdits+1,"192.168.100.123",15));
    address_replace(&in,"192.168.100.1234");
    assert(in.addressEdits[0]==2 && in.addressEdits[1]==0);
    address_replace(&in,"127.0.0.1:47655");
    assert(in.addressEdits[0]==2 && in.addressEdits[1]==0);
    address_replace(&in,"127.0.x.1");
    assert(in.addressEdits[0]==2 && in.addressEdits[1]==0);
    address_replace(&in,NULL);
    assert(in.addressEdits[0]==2 && in.addressEdits[1]==0);
    address_replace(&in,"192.168.100.123");
    address_text(&in,"4");
    assert(in.addressEdits[0]==2 && in.addressEdits[1]==0);
}
