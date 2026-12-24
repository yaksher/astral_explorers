#pragma once
#include <string.h>
#include "bridge.h"

// The address stream is separate from general text and game key edges.
static bool address_char(char c){return (c>='0'&&c<='9')||c=='.';}
static void address_text(Input *in,const char *text){
    size_t n=strlen(text);
    if(!n)return;
    for(size_t i=0;i<n;i++)if(!address_char(text[i]))return;
    size_t used=0,cap=sizeof(in->addressEdits);
    while(used<cap&&in->addressEdits[used])used++;
    if(n<=cap-used)memcpy(in->addressEdits+used,text,n);
    else {memset(in->addressEdits,0,cap);in->addressEdits[0]=2;}
}
// Paste replaces the field in its entirety. Never strip characters or
// truncate a pasted address: that could select a different computer.
static void address_replace(Input *in,const char *text){
    size_t cap=sizeof(in->addressEdits),n=text?strlen(text):0;
    bool valid=n>0&&n<cap;
    for(size_t i=0;valid&&i<n;i++)valid=address_char(text[i]);
    memset(in->addressEdits,0,cap);
    in->addressEdits[0]=valid?1:2;
    if(valid)memcpy(in->addressEdits+1,text,n);
}
