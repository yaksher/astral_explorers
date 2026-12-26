//! Build each trusted edit with a unique path. On Apple silicon the
//! linker signs the image ad hoc. Include signature verification in cost.
use crate::Result;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub fn absorption(generation: u64) -> f64 {
    (7000 + (generation % 1250) * 271 % 1250) as f64 / 10_000.
}

pub fn compile(dir: &Path, generation: u64, module: bool, variant: &str) -> Result<PathBuf> {
    let kind = if module { "module" } else { "worker" };
    let name = format!("{kind}_{generation}_{variant}");
    let edit = dir.join(format!("{name}.rs"));
    let file = dir.join(if module {
        format!("{name}.dylib")
    } else {
        name
    });
    let code = format!(
        "const GENERATION:u64={generation}; const ABSORPTION:f64={:?};",
        absorption(generation)
    );
    fs::write(&edit, code)?;
    let mut cmd = Command::new("rustc");
    cmd.current_dir("benchmarks/restart/thermal")
        .args([
            "--edition=2024",
            "-Dwarnings",
            "-Cpanic=abort",
            "-Copt-level=1",
        ])
        .env("ASTRAL_HEAT_EDIT", &edit);
    if module {
        cmd.arg("--crate-type=cdylib");
    }
    if variant != "valid" {
        cmd.args(["--cfg", variant]);
    }
    if !cmd
        .arg(format!("{kind}.rs"))
        .arg("-o")
        .arg(&file)
        .status()?
        .success()
    {
        return Err("build failed".into());
    }
    if !Command::new("/usr/bin/codesign")
        .arg("--verify")
        .arg(&file)
        .status()?
        .success()
    {
        return Err("signature check failed".into());
    }
    Ok(file)
}

pub fn probe(file: &Path, generation: u64) -> Result<()> {
    probe_with_limit(file, generation, Duration::from_secs(5))
}

pub fn probe_with_limit(file: &Path, generation: u64, limit: Duration) -> Result<()> {
    let mut child = Command::new(env::current_exe()?)
        .arg("--probe")
        .arg(file)
        .arg(generation.to_string())
        .stderr(Stdio::piped())
        .spawn()?;
    let start = Instant::now();
    loop {
        if start.elapsed() >= limit {
            let _ = child.kill();
            child.wait()?;
            return Err("probe timed out".into());
        }
        if child.try_wait()?.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_micros(100));
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(format!(
            "probe rejected image: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(())
}
