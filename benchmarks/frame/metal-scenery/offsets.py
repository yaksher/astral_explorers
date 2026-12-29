"""Keep f3ccbff8 packing, requiring an exact offset as well as a current generation."""
from arms import stock,build,lab

lookup = r'''
typedef struct {
    uint64_t revision;
    size_t offset,patches,trees,sprites;
    unsigned slots;
} MetalScenery;

// Each newly filled output has its own generation. Only one generation
// and layout is eligible at once, even when an older slot is still live.
static inline bool metal_scenery_missing(MetalScenery *s,unsigned idx,size_t offset,const Packet *p){
    if(!p->sceneryRevision || (!p->patchCount && !p->treeCount && !p->spriteCount)){
        s->slots=0;
        return true;
    }
    unsigned bit=1u<<idx;
    if(s->revision!=p->sceneryRevision || s->offset!=offset || s->patches!=p->patchCount ||
       s->trees!=p->treeCount || s->sprites!=p->spriteCount){
        *s=(MetalScenery){p->sceneryRevision,offset,p->patchCount,p->treeCount,p->spriteCount,0};
    }else if(s->slots&bit){
        return false;
    }
    s->slots|=bit;
    return true;
}
'''

def variant():
    s=stock.replace('exact output generation; Metal retains its usual upload path','exact producer output generation')
    s=s.replace('} Packet;', '} Packet;\n'+lookup)
    s=s.replace('    id<MTLBuffer> _buffers[3];','    id<MTLBuffer> _buffers[3];\n    MetalScenery _scenery;')
    s=s.replace('        if(buf)_buffers[idx]=buf;', '''        if(buf){
            _buffers[idx]=buf;
            _scenery.slots&=~(1u<<idx);
        }''')
    start=s.index('    if(terrainBytes)memcpy')
    end=s.index('    if(flexCount)memcpy',start)
    s=s[:start]+'''    if(metal_scenery_missing(&_scenery,idx,terrainOffset,&p)){
'''+''.join('    '+line for line in s[start:end].splitlines(keepends=True))+'    }\n'+s[end:]
    return s

if __name__=='__main__':
    text=variant()
    build('offsets',text)
    check=text.replace('    BOOL outside=p.scene', '''    const char *dst=buf.contents;
    if((terrainBytes && memcmp(dst+terrainOffset,p.terrain,terrainBytes)) ||
       (p.treeCount && memcmp(dst+treeOffset,p.trees,p.treeCount*32)) ||
       (p.spriteCount && memcmp(dst+spriteOffset,p.sprites,p.spriteCount*32)))abort();
    BOOL outside=p.scene''')
    build('offsets-check',check)
