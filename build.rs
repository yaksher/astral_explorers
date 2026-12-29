use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=native/portrait.h");
    println!("cargo:rustc-check-cfg=cfg(metal_host)");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    if env::var_os("CARGO_FEATURE_DESKTOP").is_none() {
        return;
    }
    println!("cargo:rerun-if-changed=native/terrain_maps.h");
    println!("cargo:rerun-if-changed=native/sky_cache.h");
    let ios = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("ios");
    if ios && env::var_os("CARGO_FEATURE_VULKAN").is_some() {
        panic!("iOS/iPadOS requires the native Metal host");
    }
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos" | "ios") if env::var_os("CARGO_FEATURE_VULKAN").is_none() => {
            println!("cargo:rustc-cfg=metal_host");
        }
        Ok("linux" | "windows" | "macos") => {
            build_vulkan(&out);
            return;
        }
        _ => panic!("Native host supported on macOS, iOS/iPadOS, Linux and Windows"),
    }
    for file in [
        "host.m",
        "ios_touch.h",
        "ios_view.h",
        "ios_app.h",
        "audio.m",
        "shader_set.h",
        "bindings.h",
        "reload.h",
    ] {
        println!("cargo:rerun-if-changed=native/{file}");
    }
    let ios_sdk = if ios {
        let target = env::var("TARGET").unwrap();
        let (sdk, arch, suffix) = match target.as_str() {
            "aarch64-apple-ios" => ("iphoneos", "arm64", ""),
            "aarch64-apple-ios-sim" => ("iphonesimulator", "arm64", "-simulator"),
            "x86_64-apple-ios" => ("iphonesimulator", "x86_64", "-simulator"),
            _ => panic!("Unsupported iOS target {target}"),
        };
        println!("cargo:rerun-if-env-changed=IPHONEOS_DEPLOYMENT_TARGET");
        println!("cargo:rerun-if-env-changed=SDKROOT");
        let version = env::var("IPHONEOS_DEPLOYMENT_TARGET").unwrap_or_else(|_| "17.0".into());
        let output = Command::new("xcrun")
            .args(["--sdk", sdk, "--show-sdk-path"])
            .output()
            .expect("Full Xcode iOS SDK required");
        assert!(output.status.success(), "Cannot locate {sdk} SDK");
        let path = String::from_utf8(output.stdout).expect("SDK path is not UTF-8");
        Some((
            sdk,
            format!("{arch}-apple-ios{version}{suffix}"),
            path.trim().to_owned(),
        ))
    } else {
        None
    };
    for source in ["host", "audio"] {
        let obj = out.join(format!("{source}.o"));
        let mut clang = if let Some((sdk, triple, path)) = &ios_sdk {
            let mut cmd = Command::new("xcrun");
            cmd.args(["--sdk", sdk, "clang", "-target", triple, "-isysroot", path]);
            cmd
        } else {
            Command::new("clang")
        };
        if !ios
            && env::var_os("CARGO_FEATURE_DEV_SHADERS").is_some()
            && env::var("PROFILE").as_deref() == Ok("debug")
        {
            clang.arg("-DASTRAL_EXPLORERS_DEV_SHADERS");
        }
        let ok = clang
            .args([
                "-O3",
                "-fobjc-arc",
                "-fmodules-cache-path=target/module-cache",
                "-fblocks",
                "-c",
            ])
            .arg(format!("native/{source}.m"))
            .arg("-o")
            .arg(&obj)
            .status()
            .expect("Apple clang required to build native host");
        assert!(ok.success(), "Native {source} did not compile");
        println!("cargo:rustc-link-arg={}", obj.display());
    }
    for name in [
        "AudioToolbox",
        if ios { "UIKit" } else { "Cocoa" },
        "QuartzCore",
        "Metal",
        "MetalKit",
        "CoreText",
        "CoreGraphics",
        "ImageIO",
        "Foundation",
    ] {
        println!("cargo:rustc-link-lib=framework={name}");
    }
    println!("cargo:rustc-link-lib=objc");
}

fn build_vulkan(out: &std::path::Path) {
    for source in [
        "atmosphere",
        "clouds",
        "sky",
        "scenery",
        "navball",
        "pipeline",
        "terrain",
        "trees",
        "effects",
    ] {
        println!("cargo:rerun-if-changed=native/{source}.metal");
    }
    for file in [
        "host.c",
        "audio.c",
        "bridge.h",
        "address_input.h",
        "key_edges.h",
        "packed_upload.h",
        "scenery_residency.h",
        "ui_residency.h",
        "device_report.h",
        "lifecycle.h",
        "font_bitmap.h",
        "scenery_stage.h",
        "mipmap.hlsl",
        "volume.hlsl",
    ] {
        println!("cargo:rerun-if-changed=native/vulkan/{file}");
    }
    println!("cargo:rerun-if-changed=tools/vulkan_shaders.py");
    for name in [
        "ASTRAL_DEPS_ROOT",
        "ASTRAL_DEPS_LIBDIR",
        "ASTRAL_GLSLANG",
        "ASTRAL_PYTHON",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let windows = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let python = env::var_os("ASTRAL_PYTHON").unwrap_or_else(|| {
        if windows {
            "python".into()
        } else {
            "python3".into()
        }
    });
    let glslang = env::var_os("ASTRAL_GLSLANG").unwrap_or_else(|| "glslangValidator".into());
    let generated = out.join("vulkan");
    let ok = Command::new(python)
        .arg("tools/vulkan_shaders.py")
        .arg(&generated)
        .arg(glslang)
        .status()
        .expect("Python 3 is required to compile the Vulkan shaders");
    assert!(
        ok.success(),
        "Vulkan shader compilation failed (install glslangValidator)"
    );
    let mut cc = cc::Build::new();
    cc.files(["native/vulkan/host.c", "native/vulkan/audio.c"])
        .include(&generated)
        .flag_if_supported("-std=c11");
    if windows && cc.get_compiler().is_like_msvc() {
        cc.flag("/std:c11");
    }
    if !windows {
        cc.define("_DEFAULT_SOURCE", None);
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        cc.define("_GNU_SOURCE", None); // dladdr in the opt-in SDL report
        println!("cargo:rustc-link-lib=dl");
    }
    let prefix = env::var_os("ASTRAL_DEPS_ROOT").map(PathBuf::from);
    if let Some(prefix) = prefix {
        cc.include(prefix.join("include"))
            .include(prefix.join("include/freetype2"))
            .include(prefix.join("include/libpng16"));
        let libdir = env::var_os("ASTRAL_DEPS_LIBDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| prefix.join("lib"));
        println!("cargo:rustc-link-search=native={}", libdir.display());
        for name in if windows && env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            ["SDL3", "freetype", "libpng16"]
        } else {
            ["SDL3", "freetype", "png16"]
        } {
            println!("cargo:rustc-link-lib=dylib={name}");
        }
    } else if windows {
        panic!("Set ASTRAL_DEPS_ROOT to the matching vcpkg installed/x64-windows directory");
    } else {
        for name in ["sdl3", "freetype2", "libpng"] {
            let dep = pkg_config::Config::new()
                .probe(name)
                .unwrap_or_else(|e| panic!("{name} development files required: {e}"));
            for path in dep.include_paths {
                cc.include(path);
            }
        }
    }
    if windows {
        for name in ["iphlpapi", "ws2_32", "psapi"] {
            println!("cargo:rustc-link-lib={name}");
        }
    } else {
        println!("cargo:rustc-link-lib=m");
    }
    cc.compile("astral_vulkan");
}
