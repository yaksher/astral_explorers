import importlib.util,pathlib,subprocess,re,sys
repo=pathlib.Path(sys.argv[1]);spec=importlib.util.spec_from_file_location('convert',repo/'tools/vulkan_shaders.py');m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
entry=pathlib.Path('sample.metal').read_text();entry=re.sub(r'//[^\n]*','',entry);a=re.search(r'kernel\s+void\s+emptySamples\s*\(',entry);b=m.close(entry,a.end()-1);m.entries['emptySamples']=('kernel','void',entry[a.end():b],entry[entry.index('{',b):].strip());
for name in ['skyView','emptySamples']:
 p=pathlib.Path(f'{name}.comp.hlsl');p.write_text(m.shader(name));subprocess.run(['glslangValidator','-D','-V','-g0','--target-env','vulkan1.0','--auto-sampled-textures','--auto-map-bindings','--auto-map-locations','-S','comp','-e','main','-o',f'{name}.spv',str(p)],check=True)
