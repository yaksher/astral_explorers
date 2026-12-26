#!/usr/bin/env python3
"""Build the Vulkan SPIR-V variants of the shared Metal shader algorithms.

SDL_GPU requires dense descriptor bindings (see SDL_gpu.h). Resources are
reassigned by stage below. ByteAddressBuffer decoding preserves the Rust ABI
without asking Vulkan for scalarBlockLayout.
"""
import os
import pathlib
import re
import struct
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
NATIVE = ROOT / "native"
MOLTENVK = os.environ.get("CARGO_CFG_TARGET_OS") == "macos"
ARRAY_VOLUMES = MOLTENVK
SOURCES = ["atmosphere", "clouds", "sky", "scenery", "navball", "pipeline",
           "terrain", "trees", "effects"]
source = "\n".join((NATIVE / (name + ".metal")).read_text() for name in SOURCES)
source = re.sub(r"//[^\n]*|/\*.*?\*/", "", source, flags=re.S)
source = re.sub(r"#include[^\n]*|using namespace metal;", "", source)
sampler_names = sorted(set(re.findall(r"\bconstexpr sampler (\w+)\(", source)))

def split_args(s):
    depth = 0
    start = 0
    parts = []
    for i, ch in enumerate(s):
        if ch in "(<": depth += 1
        if ch in ")>": depth -= 1
        if ch == "," and depth == 0:
            parts.append(s[start:i].strip()); start = i + 1
    parts.append(s[start:].strip())
    return parts

def close(text, start, l="(", r=")"):
    depth = 1
    for i in range(start + 1, len(text)):
        if text[i] == l: depth += 1
        if text[i] == r: depth -= 1
        if depth == 0: return i
    raise ValueError("unbalanced expression")

entries = {}
match = re.compile(r"\b(vertex|fragment|kernel)\s+(\w+)\s+(\w+)\s*\(")
while m := match.search(source):
    end_params = close(source, m.end()-1)
    start_body = source.index("{", end_params)
    end_body = close(source, start_body, "{", "}")
    entries[m[3]] = (m[1],m[2],source[m.end():end_params],source[start_body:end_body+1])
    source = source[:m.start()] + source[end_body+1:]

# SDL GPU takes compiled modules. Mirror the Metal function constant and
# TerrainFamily in terrain_maps.h, sharing the fragment body and bindings.
TERRAIN_FAMILIES = ("terrainFragment", "terrainHomeFragment", "terrainLunarFragment", "terrainOtherFragment")
for variant in TERRAIN_FAMILIES[1:]:
    entries[variant] = entries["terrainFragment"]

# HLSL matrix constructors list rows; the shared shader lists columns.
def translate(text):
    text = re.sub(r"enum \w+\s*\{([^{}]+)\};",lambda m: "\n".join(f"static const int {v.strip()}={i};" for i,v in enumerate(m[1].split(","))),text)
    text = re.sub(r"\bpacked_", "", text)
    text = re.sub(r"\b(?:device\s+)?constant\s+float\s*\*\s*(\w+)", r"float \1[92]", text)
    text = re.sub(r"\bconstant\s+float4\s*\*\s*lights", "float4 lights[25]", text)
    text = re.sub(r"\bconstant\b", "static const", text)
    text = re.sub(r"\bushort\b|\bshort\b", "int", text)
    text = re.sub(r"\bconstexpr sampler \w+\([^;]*\);", "", text)
    text = re.sub(r"\bconstexpr\b", "const", text)
    text = re.sub(r"\btexture2d_array<float>", "Texture2DArray<float4>", text)
    text = re.sub(r"\btexture2d<float>", "Texture2D<float4>", text)
    text = re.sub(r"\btexture3d<float>", "Texture2DArray<float4>" if ARRAY_VOLUMES else "Texture3D<float4>", text)
    text = re.sub(r"\btexturecube<float>", "TextureCube<float4>", text)
    text = re.sub(r"\bfract\(", "frac(", text)
    text = re.sub(r"\bmix\(", "lerp(", text)
    text = text.replace("dfdx(","ddx(").replace("dfdy(","ddy(")
    text = text.replace("M_PI_F", "3.141592653589793f").replace("threadgroup_barrier(mem_flags::mem_threadgroup)", "GroupMemoryBarrierWithGroupSync()")
    text = re.sub(r"\bthreadgroup\b", "groupshared", text)
    text = text.replace("discard_fragment()", "clip(-1.f)")
    text = text.replace("as_type<short2>(v.color)", "signedPair(v.color)")
    text = re.sub(r"(\w+)\.get_(width|height)\(\)", lambda m: f"tex{m[2].title()}({m[1]})", text)
    # Metal has sample(sampler, coord[, level(lod) or layer]).
    while m := re.search(r"(\w+)\.sample\(", text):
        end = close(text,m.end()-1)
        args=split_args(text[m.end():end])
        sampler,uv=args[:2];sampler="sampler_"+sampler
        if ARRAY_VOLUMES and m[1] in ("noise", "ground"):
            lod = "," + args[2][6:-1] if len(args)==3 else ""
            sample = "sampleGround" if m[1] == "ground" else "sampleVolume"
            expr=f"{sample}({m[1]},{sampler},{uv}{lod})"
        elif len(args)==3 and args[2].startswith("level("):
            expr=f"{m[1]}.SampleLevel({sampler},{uv},{args[2][6:-1]})"
        elif MOLTENVK and m[1]=="albedo" and uv=="in.color.xy" and len(args)==3:
            # At small hull triangles the implicit UV gradients can vary
            # across identical MoltenVK frames. Measure the footprint on
            # this primitive. Offsets are sixteenths of a pixel,
            # so the difference across +/- 4 needs a factor of two.
            def slope(x, y):
                hi=f"EvaluateAttributeSnapped(in.color,int2({x},{y})).xy"
                lo=f"EvaluateAttributeSnapped(in.color,int2({-x},{-y})).xy"
                return f"(2.f*({hi}-{lo}))"
            expr=f"albedo.SampleGrad({sampler},float3({uv},{args[2]}),{slope(4,0)},{slope(0,4)})"
        elif len(args)==3:
            expr=f"{m[1]}.Sample({sampler},float3({uv},{args[2]}))"
        else:
            expr=f"{m[1]}.Sample({sampler},{uv})"
        text=text[:m.start()]+expr+text[end+1:]
    while m := re.search(r"(\w+)\.write\(", text):
        end=close(text,m.end()-1); args=split_args(text[m.end():end])
        loc=args[1] if len(args)==2 else f"uint3({args[1]},{args[2]})"
        if ARRAY_VOLUMES and m[1]=="volume":loc+=".xy"
        text=text[:m.start()]+f"{m[1]}[{loc}] = {args[0]}"+text[end+1:]
    # Replace aggregate-return initializers with ordinary local declarations.
    # The function return type is recovered from the enclosing declaration.
    funcs=list(re.finditer(r"(?:^|\n)\s*(?:inline\s+)?(\w+)\s+(\w+)\s*\([^;{}]*\)\s*\{",text))
    for m in reversed(funcs):
        begin=m.end()-1; end=close(text,begin,"{","}")
        body=text[begin:end+1]
        body=re.sub(r"return\s*\{([^{}]*)\};",lambda x: "{"+m[1]+" result={"+x[1]+"};return result;}",body)
        text=text[:begin]+body+text[end+1:]
    text=text.replace("transpose(camera)*bounce","mul(camera,bounce)").replace("transpose(basis)*chartSun(s)","mul(basis,chartSun(s))").replace("basis*path.closest","mul(path.closest,basis)").replace("basis*ray","mul(ray,basis)").replace("basis*sun","mul(sun,basis)").replace("basis*in.view","mul(in.view,basis)").replace("basis*in.normal","mul(in.normal,basis)").replace("axes*p","mul(p,axes)").replace("axes*n","mul(n,axes)").replace("r.xz*local","mul(local,r.xz)").replace("(r.xz-r.y*slope)*local","mul(local,r.xz-r.y*slope)").replace("readAxis(s,39)*float3x3(readAxis(s,26),readAxis(s,29),readAxis(s,23))","mul(float3x3(readAxis(s,26),readAxis(s,29),readAxis(s,23)),readAxis(s,39))")
    return text

# Raster records need matching explicit locations even if a fragment does not
# consume some of the vertex outputs.
def raster_struct(m):
    name, fields=m[1],m[2]
    if " [[position]]" not in fields: return m[0]
    loc=0; out=[]
    for decl in fields.split(";"):
        decl=decl.strip()
        if not decl: continue
        typ, fields=decl.split(None,1)
        for field in fields.split(","):
            field=field.strip()
            if "[[position]]" in field: out.append(f"{typ} {field.split()[0]} : SV_Position;")
            else:
                flat="nointerpolation " if "[[flat]]" in field else ""
                out.append(f"{flat}{typ} {field.split()[0]} : TEXCOORD{loc};")
                loc+=1
    return f"struct {name} {{ {' '.join(out)} }};"
source=re.sub(r"struct (\w+)\s*\{([^{}]*)\};",raster_struct,source)
source=translate(source)
PRELUDE="""
float cospi(float v){return cos(v*3.141592653589793f);}
float sinpi(float v){return sin(v*3.141592653589793f);}
float copysign(float v,float s){return s<0?-abs(v):abs(v);}
float3 select(float3 a,float3 b,bool3 c){return float3(c.x?b.x:a.x,c.y?b.y:a.y,c.z?b.z:a.z);}
int2 signedPair(uint v){return int2(int(v<<16)>>16,int(v)>>16);}
uint texWidth(Texture2D<float4> t){uint w,h;t.GetDimensions(w,h);return w;}
uint texHeight(Texture2D<float4> t){uint w,h;t.GetDimensions(w,h);return h;}
uint texWidth(Texture3D<float4> t){uint w,h,d;t.GetDimensions(w,h,d);return w;}
uint texWidth(TextureCube<float4> t){uint w,h;t.GetDimensions(w,h);return w;}
uint texWidth(RWTexture2D<float4> t){uint w,h;t.GetDimensions(w,h);return w;}
uint texHeight(RWTexture2D<float4> t){uint w,h;t.GetDimensions(w,h);return h;}
uint texWidth(RWTexture3D<float4> t){uint w,h,d;t.GetDimensions(w,h,d);return w;}
uint texWidth(RWTexture2DArray<float4> t){uint w,h,d;t.GetDimensions(w,h,d);return w;}
"""
if ARRAY_VOLUMES:
    PRELUDE += "uint texWidth(Texture2DArray<float4> t){uint w,h,d;t.GetDimensions(w,h,d);return w;}\n"
    PRELUDE += (NATIVE/"vulkan/volume.hlsl").read_text() + "\n"
# glslang's combined sampler lowering retains texture bindings; the sampler
# choice is supplied by the host. Declare one alias per original sampler.
SAMPLERS="\n".join("SamplerState sampler_"+s+";" for s in sampler_names)
DECODE={
 "Shape":("shapes","Shape r={asfloat(shapes.Load2(i*12)),shapes.Load(i*12+8)};return r;"),
 "Letter":("letters","Letter r={asfloat(letters.Load2(i*20)),asfloat(letters.Load2(i*20+8)),letters.Load(i*20+16)};return r;"),
 "HullVertex":("vertices","HullVertex r={asfloat(vertices.Load3(i*40)),asfloat(vertices.Load3(i*40+12)),vertices.Load(i*40+24),vertices.Load(i*40+28),vertices.Load(i*40+32),vertices.Load(i*40+36)};return r;"),
 "GroundVertex":("vertices","uint bc=vertices.Load(i*32+28); GroundVertex r={asfloat(vertices.Load3(i*32)),asfloat(vertices.Load3(i*32+12)),asfloat(vertices.Load(i*32+24)),int(bc<<16)>>16,int(bc>>16)};return r;"),
 "Tree":("trees","Tree r={asfloat(trees.Load3(i*32)),asfloat(trees.Load3(i*32+12)),asfloat(trees.Load(i*32+24)),trees.Load(i*32+28)};return r;"),
 "Effect":("bursts","Effect r={asfloat(bursts.Load3(i*56)),asfloat(bursts.Load(i*56+12)),asfloat(bursts.Load3(i*56+16)),asfloat(bursts.Load(i*56+28)),asfloat(bursts.Load3(i*56+32)),asfloat(bursts.Load(i*56+44)),bursts.Load(i*56+48),bursts.Load(i*56+52)};return r;"),
 "MemberPose":("members","i+=poseBase;MemberPose r={asfloat(members.Load4(i*32)),asfloat(members.Load4(i*32+16))};return r;"),
}
def shader(name):
    stage,ret,params,body=entries[name]
    tex=rw=buf=uni=0
    globals_=[]; decoders=[]; args=[]; local=[]
    for arg in split_args(params):
        m=re.match(r"(.*?)\s*(\w+)\s*\[\[(\w+)(?:\((\d+)\))?\]\]$",arg,re.S)
        if not m: raise ValueError(arg)
        typ,var,kind,slot=m.groups()
        if kind=="stage_in":args.append(f"{typ} {var}");continue
        if kind=="vertex_id":args.append(f"uint {var}:SV_VertexID");continue
        if kind=="instance_id":args.append(f"uint {var}:SV_InstanceID");continue
        if kind=="thread_position_in_grid":
            args.append(f"uint3 gpuID:SV_DispatchThreadID")
            local.append(f"{typ} {var}=gpuID"+(".xy" if typ=="uint2" else "")+";");continue
        if kind=="thread_index_in_threadgroup":
            args.append(f"uint {var}:SV_GroupIndex");continue
        if kind=="texture":
            is_rw="access::write" in typ
            t={"texture2d":"Texture2D","texture3d":"Texture3D","texturecube":"TextureCube","texture2d_array":"Texture2DArray"}[typ.split("<")[0]]
            if ARRAY_VOLUMES and t=="Texture3D":
                t="Texture2D" if is_rw else "Texture2DArray"
            if is_rw:
                if t=="TextureCube":t="Texture2D"
                globals_.append(f"[[vk::binding({rw},1)]] RW{t}<float4> {var};")
                rw+=1
            else:
                globals_.append(f"[[vk::binding({tex},{2 if stage=='fragment' else 0})]] {t}<float4> {var};")
                tex+=1
            continue
        if typ.startswith("device const") or ("*" in typ and typ.replace(" ","").startswith("constant") and var not in ("s","lights")):
            t=typ.replace("*","").split()[-1]
            globals_.append(f"[[vk::binding({buf},0)]] ByteAddressBuffer {var};")
            _,code=DECODE[t]
            fn="read"+t
            decoders.append(f"{t} {fn}(uint i){{{code}}}")
            body=re.sub(r"\b"+var+r"\[([^\[\]]+)\]",lambda x:f"{fn}({x[1]})",body)
            buf+=1
        else:
            set_={"vertex":1,"fragment":3,"kernel":2}[stage]
            if var=="s":
                globals_.append(f"[[vk::binding({uni},{set_})]] cbuffer Scene {{float4 sceneWords[23];}};")
                local.append("float s[92];for(uint k=0;k<92;k++)s[k]=sceneWords[k/4][k%4];")
            elif var=="lights":
                globals_.append(f"[[vk::binding({uni},{set_})]] cbuffer Lighting {{float4 lights[25];}};")
            elif var=="size":
                globals_.append(f"[[vk::binding({uni},{set_})]] cbuffer Size {{float2 size;}};")
            elif var=="icon":
                globals_.append(f"[[vk::binding({uni},{set_})]] cbuffer Icon {{float4 iconWords; uint iconPage;}};")
                local.append("Thumbnail icon={iconWords.x,iconWords.y,iconWords.z,asuint(iconWords.w),iconPage};")
            else: raise ValueError(arg)
            uni+=1
    if name in ("bakeWeather", "bakeCirrus"):
        globals_.append("[[vk::binding(0,2)]] cbuffer Face {uint face;};")
        local.append("gid.z=face;")
        body=body.replace("gid.xy,gid.z","gid.xy")
    if name=="vehicleVertex":
        globals_.append("[[vk::binding(1,1)]] cbuffer PoseBase {uint poseBase;};")
    if stage=="kernel":
        group="8,8,1"
        if name in ("bakeGround","bakeClouds"):
            group="4,4,4"
            if ARRAY_VOLUMES:
                group="4,4,1"
                globals_.append("[[vk::binding(0,2)]] cbuffer Slice {uint sliceIndex;};")
                local.insert(0,"gpuID.z=sliceIndex;")
        prefix=f"[numthreads({group})]\n"
        # sky extent is not rounded to a workgroup
        if name=="skyView":local.append("if(gpuID.x>=texWidth(sky)||gpuID.y>=texHeight(sky))return;")
    else:prefix=""
    if name in TERRAIN_FAMILIES:
        prefix=f"#define terrainFamily {TERRAIN_FAMILIES.index(name)}\n"
    entry=prefix+ret+" main("+",".join(args)+")"+(" : SV_Target0" if stage=="fragment" else "")+"{\n"+"\n".join(local)+body[1:]
    entry=translate("\n"+entry)
    result=PRELUDE+SAMPLERS+"\n"+"\n".join(globals_)+"\n"+source+"\n"+"\n".join(decoders)+entry
    for word in ("linear","in","point","line","sample","triangle","matrix","vector","texture","register"):
        result=re.sub(r"\b"+word+r"\b","ae_"+word,result)
    return result

def ground_storage(module, rg):
    """Give the single storage image the exact Vulkan UNORM view format.

    glslang's HLSL front end emits Rgba32f even for unorm float4. Both
    UNORM variants still consume float4 writes. Change only the format
    on OpTypeImage, leaving sampled inputs and arithmetic untouched.
    See the Khronos SPIR-V grammar, ImageFormat and Capability enums.
    """
    words = list(struct.unpack(f"<{len(module)//4}I", module))
    if len(words) < 5 or words[0] != 0x07230203:
        raise ValueError("invalid SPIR-V header")
    offset = 5
    images = []
    capabilities = set()
    while offset < len(words):
        length, opcode = divmod(words[offset], 65536)
        if not length or offset + length > len(words):
            raise ValueError("invalid SPIR-V instruction")
        if opcode == 17 and length == 2:  # OpCapability
            capabilities.add(words[offset + 1])
        if opcode == 25:  # OpTypeImage
            if length < 9:
                raise ValueError("incomplete image declaration")
            if words[offset + 7] == 2:  # storage
                if words[offset + 8] != 1:  # Rgba32f
                    raise ValueError("unexpected ground shader output format")
                images.append(offset + 8)
        offset += length
    if len(images) != 1:
        raise ValueError("expected one storage image in the ground shader")
    words[images[0]] = 13 if rg else 4  # Rg8 or Rgba8
    if rg and 49 not in capabilities:  # StorageImageExtendedFormats
        words[5:5] = [(2 << 16) | 17, 49]
    return struct.pack(f"<{len(words)}I", *words)


def main():
    out=pathlib.Path(sys.argv[1]); out.mkdir(parents=True,exist_ok=True)
    compiler=sys.argv[2] if len(sys.argv)>2 else "glslangValidator"
    targets=sys.argv[3:] or list(entries)
    failures=[]
    for name in targets:
        stage={"vertex":"vert","fragment":"frag","kernel":"comp"}[entries[name][0]]
        path=out/(name+"."+stage+".hlsl"); path.write_text(shader(name))
        # glslang names both the ByteAddressBuffer type and its instance
        # "vertices". MoltenVK reuses those names in one MSL argument buffer,
        # hiding the type from the next binding. Strip optional debug names.
        cmd=[compiler,"-D","-V","-g0","--target-env","vulkan1.0","--auto-sampled-textures","--auto-map-bindings","--auto-map-locations","-S",stage,"-e","main","-o",str(out/(name+".spv")),str(path)]
        if subprocess.run(cmd).returncode:failures.append(name)
    if failures:raise SystemExit("Failed: "+", ".join(failures))
    if not sys.argv[3:]:
        flags = ["-DARRAY_VOLUMES=1"] if ARRAY_VOLUMES else []
        subprocess.run([compiler,"-D","-V",*flags,"--target-env","vulkan1.0","--auto-sampled-textures","--auto-map-bindings","-S","comp","-e","main","-o",str(out/"mipmap.spv"),str(NATIVE/"vulkan/mipmap.hlsl")],check=True)
        # The air volume retains the original floating point mip shader.
        # RGBA8 is the portable fallback where RG8 storage is unavailable.
        for src, dst in (("bakeGround", "bakeGround"), ("mipmap", "mipGround")):
            module = (out/(src+".spv")).read_bytes()
            (out/(dst+"RG.spv")).write_bytes(ground_storage(module, True))
            (out/(dst+".spv")).write_bytes(ground_storage(module, False))
        targets=targets+["mipmap","mipGround","mipGroundRG","bakeGroundRG"]
        with (out/"shader_bytes.h").open("w") as header:
            header.write("/* Generated by tools/vulkan_shaders.py */\n#include <stdint.h>\n")
            header.write(f"#define ARRAY_VOLUMES {int(ARRAY_VOLUMES)}\n")
            has_cirrus = "bakeCirrus" in entries
            if has_cirrus != ("cirrus" in entries["skyView"][2]):
                raise ValueError("bakeCirrus and the skyView cirrus input must be present together")
            header.write(f"#define SKY_HAS_CIRRUS {int(has_cirrus)}\n")
            for name in targets:
                data=(out/(name+".spv")).read_bytes()
                words=struct.unpack("<"+"I"*(len(data)//4), data)
                header.write(f"static const uint32_t {name}_spv[] = {{\n")
                for i in range(0,len(words),8):
                    header.write(",".join(f"0x{x:08x}u" for x in words[i:i+8])+",\n")
                header.write("};\n")
if __name__=="__main__":main()
