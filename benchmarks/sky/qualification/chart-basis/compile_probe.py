import importlib.util,pathlib,subprocess,re,sys
repo=pathlib.Path(sys.argv[1]);mode=sys.argv[2];spec=importlib.util.spec_from_file_location('shader_conversion',repo/'tools/vulkan_shaders.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
entry=pathlib.Path('chart_probe.metal').read_text();entry=re.sub(r'//[^\n]*','',entry)
if mode=='candidate':entry=entry.replace('float3 actual=chartBasis(s)*normalize(float3(view.xy,min(view.z,.9f*s[1])));','float3x3 basis=chartBasis(s);float3 actual=basis*ray;')
a=re.search(r'kernel\s+void\s+chartBasisProbe\s*\(',entry);b=m.close(entry,a.end()-1);m.entries['chartBasisProbe']=('kernel','void',entry[a.end():b],entry[entry.index('{',b):].strip())
p=pathlib.Path(f'{mode}.comp.hlsl');p.write_text(m.shader('chartBasisProbe'));subprocess.run(['glslangValidator','-D','-V','-g0','--target-env','vulkan1.0','--auto-sampled-textures','--auto-map-bindings','--auto-map-locations','-S','comp','-e','main','-o',f'{mode}.spv',str(p)],check=True)
