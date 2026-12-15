use std::{
    env,
    path::PathBuf,
    process::{Command, ExitCode},
};

fn main() -> ExitCode {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let Some(repo_root) = manifest_dir.parent() else {
        eprintln!("failed to resolve workspace root from CARGO_MANIFEST_DIR");
        return ExitCode::FAILURE;
    };

    println!("cargo::rerun-if-changed=../src/a2ui");
    println!("cargo::rerun-if-changed=../src/components/ui");
    println!("cargo::rerun-if-changed=../vite.config.ts");
    println!("cargo::rerun-if-changed=src/assistant/a2ui_catalog.json");

    let sync = Command::new("node")
        .current_dir(repo_root)
        .args([
            "--input-type=module",
            "-e",
            "import { pathToFileURL } from 'node:url'; const mod = await import(pathToFileURL(process.argv[1]).href); await mod.syncA2uiCatalog();",
        ])
        .arg(repo_root.join("vite.config.ts"))
        .status();
    match sync {
        Ok(status) if status.success() => {}
        Ok(status) => {
            eprintln!("A2UI catalog sync exited with {status}");
            return ExitCode::FAILURE;
        }
        Err(error) => {
            eprintln!("failed to run node for A2UI catalog sync: {error}");
            return ExitCode::FAILURE;
        }
    }

    match tauri_build::try_build(tauri_build::Attributes::new()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error found during tauri-build: {error:#}");
            ExitCode::FAILURE
        }
    }
}
