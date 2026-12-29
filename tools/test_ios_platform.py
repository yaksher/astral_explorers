#!/usr/bin/env python3
"""Neutral tests of production iOS staging and input ABI, no Apple SDK required."""
import hashlib
import os
import shutil
from pathlib import Path
import plistlib
import struct
import subprocess
import tempfile
import unittest

import ios_app
ROOT=Path(__file__).resolve().parents[1]

class IOSPlatform(unittest.TestCase):
    def test_touch_adapter(self):
        with tempfile.TemporaryDirectory() as td:
            out=Path(td)/"touch"
            subprocess.run(["cc","-std=c11","-Wall","-Wextra","-Werror",str(ROOT/"tools/test_ios_touch.c"),"-o",str(out)],check=True)
            subprocess.run([str(out)],check=True)
    @unittest.skipUnless(shutil.which("rustc"), "Rust compiler not on PATH")
    def test_rust_layout_and_bundle_lookup(self):
        # Compile the exact neutral declarations from platform.rs and path
        # selector from load.rs, on this 64-bit host. A forced cfg exercises
        # the iOS tail, NOT the Apple SDK or Mach-O ABI.
        platform=(ROOT/"src/platform.rs").read_text()
        bridge=platform[platform.index("// Logical points,"):platform.index("pub struct Text")]
        catalog=(ROOT/"src/craft/catalog/load.rs").read_text()
        paths=catalog[catalog.index("fn override_path("):catalog.index("fn read(path:")]
        with tempfile.TemporaryDirectory() as td:
            bundle=Path(td)/"Fixture.app";bundle.mkdir()
            source=Path(td)/"bridge.rs"
            source.write_text("""
use std::{env,path::{Path,PathBuf}};
""" + bridge + paths + """
fn main(){
    assert_eq!(std::mem::size_of::<TouchEvent>(),24);
    assert_eq!(std::mem::offset_of!(TouchEvent,phase),16);
    assert_eq!(std::mem::size_of::<Input>(),2640);
    assert_eq!(std::mem::offset_of!(Input,touch),1856);
    assert_eq!(std::mem::size_of::<TouchBatch>(),784);
    // SAFETY: all fields are scalar, integer arrays, or repr(C) records.
    // The zero bit pattern is a valid value for every field, including bool.
    let mut i:Input=unsafe{std::mem::zeroed()};
    assert!(i.touches().is_empty());
    assert_eq!(i.touch_pointer_id(),None);
    i.touch.pointer_id=12;
    i.touch.count=1;
    i.touch.events[0]=TouchEvent{id:12,x:30.5,y:42.,phase:TOUCH_DOWN,_reserved:0};
    assert_eq!(i.touch_pointer_id(),Some(12));
    assert_eq!(i.touches()[0].x,30.5);
    assert_eq!(i.touches()[0].y,42.);
    i.touch.count=u32::MAX;
    assert_eq!(i.touches().len(),32);
    i.clear_touches();assert!(i.touches_cancelled());assert!(i.touches().is_empty());
    assert_eq!(i.touch_pointer_id(),None);
    assert_eq!(stock_content_dir(), env::current_exe().unwrap().parent().unwrap().join("content"));
}
""")
            env=os.environ.copy();env["CARGO_MANIFEST_DIR"]=str(ROOT)
            env.pop("ASTRAL_STOCK_PARTS",None)
            exe=bundle/"astral-explorers"
            subprocess.run(["rustc","--edition","2024","-Aexplicit_builtin_cfgs_in_flags","--cfg",'target_os="ios"',"-Awarnings",str(source),"-o",str(exe)],check=True,env=env)
            subprocess.run([str(exe)],check=True,env=env)
    def fixture(self, directory):
        root=Path(directory)/"repo";art=root/"content/art/decor";art.mkdir(parents=True)
        (root/"native").mkdir()
        (root/"native/Info-ios.plist").write_bytes((ROOT/"native/Info-ios.plist").read_bytes())
        (root/"content/parts.toml").write_bytes(b"fixture catalogue\n")
        (root/"content/rocks.toml").write_bytes(b"fixture rocks\n")
        (root/"content/suit.toml").write_bytes(b"fixture suit\n")
        (art.parent/"visuals.toml").write_text('[[parts]]\ncode=620\nmodel="decor/model.aem"\n')
        # Neutral byte fixture with one decorative page; staging checks header
        # and expected complete payload length, not geometry semantics.
        (art/"model.aem").write_bytes(struct.pack("<4sIII",b"AEM1",3,3,1)+bytes(108+12)+struct.pack("<I",1))
        (art/"1.rgba").write_bytes(bytes(512*512*4))
        (art/"seams.toml").write_bytes(b"version = 1\n[lower]\nradius = 0.5\nruns = []\n[upper]\nradius = 0.5\nruns = []\n")
        (art/"art.json").write_bytes(b"excluded authoring metadata")
        (art/"preview.png").write_bytes(b"excluded authoring preview")
        (art/"2.rgba").symlink_to("1.rgba")
        binary=root/"dummy";binary.write_bytes(b"not an executable or game")
        return root,binary,art
    def test_bundle_stage(self):
        with tempfile.TemporaryDirectory() as td:
            root,binary,art=self.fixture(td)
            for target,(sdk,platform) in ios_app.TARGETS.items():
                output=Path(td)/target/"Astral Explorers.app"
                ios_app.stage(root,binary,output,target,"test.astral","17.0")
                data=plistlib.loads((output/"Info.plist").read_bytes())
                self.assertEqual(data["CFBundleSupportedPlatforms"],[platform])
                self.assertEqual(data["DTPlatformName"],sdk)
                self.assertEqual(data["CFBundleIdentifier"],"test.astral")
                self.assertEqual(data["MinimumOSVersion"],"17.0")
                self.assertEqual(data["UIDeviceFamily"],[1,2])
                self.assertFalse(data["UIApplicationSceneManifest"]["UIApplicationSupportsMultipleScenes"])
                self.assertEqual(data["UIApplicationSceneManifest"]["UISceneConfigurations"]["UIWindowSceneSessionRoleApplication"][0]["UISceneDelegateClassName"],"AstralSceneDelegate")
                self.assertEqual((output/"astral-explorers").read_bytes(),binary.read_bytes())
                self.assertEqual((output/"astral-explorers").stat().st_mode&0o777,0o755)
                for base in ["parts.toml","rocks.toml","suit.toml","art/visuals.toml","art/decor/model.aem","art/decor/1.rgba","art/decor/seams.toml"]:
                    self.assertEqual(hashlib.sha256((root/"content"/base).read_bytes()).digest(),hashlib.sha256((output/"content"/base).read_bytes()).digest())
                self.assertFalse((output/"content/art/decor/preview.png").exists())
                self.assertFalse((output/"content/art/decor/art.json").exists())
                self.assertFalse((output/"content/art/decor/2.rgba").exists())
                with self.assertRaises(FileExistsError):
                    ios_app.stage(root,binary,output,target,"test.astral","17.0")
    def test_missing_or_nonregular_sidecar_not_published(self):
        target="aarch64-apple-ios-sim"
        for case in ("absent art", "empty art", "absent manifest", "manifest directory", "manifest symlink", "art symlink", "empty manifest", "empty mapping"):
            with self.subTest(case=case), tempfile.TemporaryDirectory() as td:
                root,binary,art=self.fixture(td)
                source=art.parent
                manifest=source/"visuals.toml"
                output=Path(td)/"Bad.app"
                if case in ("absent art","empty art"):
                    shutil.rmtree(source)
                    if case=="empty art":
                        source.mkdir()
                elif case=="art symlink":
                    moved=root/"moved-art"
                    source.rename(moved)
                    source.symlink_to(moved, target_is_directory=True)
                else:
                    manifest.unlink()
                    if case=="manifest directory":
                        manifest.mkdir()
                    elif case=="manifest symlink":
                        external=root/"real.toml"
                        external.write_text('[[parts]]\ncode=620\nmodel="decor/model.aem"\n')
                        manifest.symlink_to(external)
                    elif case=="empty manifest":
                        manifest.write_text("")
                    elif case=="empty mapping":
                        manifest.write_text("parts=[]\n")
                with self.assertRaises(ValueError):
                    ios_app.stage(root,binary,output,target,"test.astral","17.0")
                self.assertFalse(output.exists())
                self.assertFalse(list(Path(td).glob("ios-stage-*")))
    def test_missing_truncated_and_sparse_bundle_not_published(self):
        with tempfile.TemporaryDirectory() as td:
            root,binary,art=self.fixture(td)
            target="aarch64-apple-ios-sim";output=Path(td)/"Bad.app"
            (art/"1.rgba").write_bytes(b"short")
            with self.assertRaises(ValueError):
                ios_app.stage(root,binary,output,target,"test.astral","17.0")
            self.assertFalse(output.exists())
            (art/"1.rgba").unlink()
            with self.assertRaises(ValueError):
                ios_app.stage(root,binary,output,target,"test.astral","17.0")
            self.assertFalse(output.exists())
            (art/"model.aem").unlink()
            with self.assertRaises(ValueError):
                ios_app.stage(root,binary,output,target,"test.astral","17.0")
            self.assertFalse(output.exists())

if __name__=="__main__":
    unittest.main(verbosity=2)
