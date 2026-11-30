#![allow(clippy::disallowed_methods, reason = "build scripts are exempt")]
use std::process::Command;

fn main() {
    if cfg!(target_os = "macos") {
        println!("cargo:rustc-env=MACOSX_DEPLOYMENT_TARGET=10.15.7");

        // Weakly link ReplayKit to ensure ZZZ can be used on macOS 10.15+.
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,ReplayKit");

        // Seems to be required to enable Swift concurrency
        println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");

        // Register exported Objective-C selectors, protocols, etc
        println!("cargo:rustc-link-arg=-Wl,-ObjC");

        // weak link to support Catalina
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,ScreenCaptureKit");
    }

    // Deterministic builds inject the commit because their source trees may omit .git.
    println!("cargo:rerun-if-changed=../../.git/logs/HEAD");
    println!("cargo:rerun-if-env-changed=ZZZ_COMMIT_SHA");
    println!(
        "cargo:rustc-env=TARGET={}",
        std::env::var("TARGET").unwrap()
    );

    if let Some(commit_sha) = commit_sha() {
        println!("cargo:rustc-env=ZZZ_COMMIT_SHA={commit_sha}");

        if let Some(build_identifier) = option_env!("GITHUB_RUN_NUMBER") {
            println!("cargo:rustc-env=ZZZ_BUILD_ID={build_identifier}");
        }
    }

    if targeting_windows() {
        if targeting_msvc() {
            // todo(windows): This is to avoid stack overflow. Remove it when solved.
            println!("cargo:rustc-link-arg=/stack:{}", 8 * 1024 * 1024);
            println!("cargo:rustc-link-arg=/DELAYLOAD:windowsperformancerecordercontrol");
            println!("cargo:rustc-link-lib=delayimp");
        }

        let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
        if target_arch == "x86_64" || target_arch == "aarch64" {
            fetch_conpty(&target_arch);
        }

        let release_channel = option_env!("RELEASE_CHANNEL").unwrap_or("dev");
        let _icon = match release_channel {
            "stable" => "resources/windows/app-icon.ico",
            "preview" | "nightly" => "resources/windows/app-icon.ico",
            "dev" => "resources/windows/app-icon-dev.ico",
            _ => "resources/windows/app-icon-dev.ico",
        };
        println!("cargo:rerun-if-env-changed=RELEASE_CHANNEL");
        println!("cargo:rerun-if-env-changed=GITHUB_RUN_NUMBER");

        windows_resources::compile(false).expect("failed to compile Windows resources");
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    if targeting_linux_or_freebsd() {
        prepare_app_icon_x11();
    }
}

fn commit_sha() -> Option<String> {
    if let Ok(commit_sha) = std::env::var("ZZZ_COMMIT_SHA") {
        let commit_sha = commit_sha.trim();
        if !commit_sha.is_empty() {
            return Some(commit_sha.to_owned());
        }
    }

    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let commit_sha = String::from_utf8_lossy(&output.stdout);
    let commit_sha = commit_sha.trim();
    (!commit_sha.is_empty()).then(|| commit_sha.to_owned())
}

fn targeting_windows() -> bool {
    std::env::var("CARGO_CFG_TARGET_OS").ok().as_deref() == Some("windows")
}

fn targeting_msvc() -> bool {
    std::env::var("CARGO_CFG_TARGET_ENV").ok().as_deref() == Some("msvc")
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn targeting_linux_or_freebsd() -> bool {
    matches!(
        std::env::var("CARGO_CFG_TARGET_OS").ok().as_deref(),
        Some("linux" | "freebsd")
    )
}

/// The profile directory the executable is written to, `target/<triple>/<profile>`.
///
/// Cargo keeps build script output under `<profile>/build/`, and the depth below
/// that point is not stable: it was `build/<package>-<hash>/out` and is now
/// `build/<package>/<hash>/out`, one level deeper. Counting parents therefore
/// copies `conpty.dll` into `build/`, where the executable never looks for it, so
/// anchor on the `build` component instead.
fn artifacts_dir(out_dir: &std::path::Path) -> &std::path::Path {
    out_dir
        .ancestors()
        .find(|ancestor| ancestor.file_name() == Some(std::ffi::OsStr::new("build")))
        .and_then(std::path::Path::parent)
        .expect("Failed to find the artifact directory")
}

fn fetch_conpty(target_arch: &str) {
    let out_dir = std::env::var("OUT_DIR").unwrap();
    let out_dir: &std::path::Path = out_dir.as_ref();
    let target_dir = artifacts_dir(out_dir);

    // TODO: Switch back to the stable channel once Microsoft finally decides to publish v1.26
    let conpty_url = "https://github.com/microsoft/terminal/releases/download/v1.25.1912.0/Microsoft.Windows.Console.ConPTY.1.25.260710002-preview.nupkg";
    // GitHub release assets are mutable, so the tag in `conpty_url` alone does not pin the
    // bytes. Build scripts install `conpty.dll` and `OpenConsole.exe` straight out of this
    // archive, so the digest is pinned here and checked before anything is extracted.
    let conpty_sha256 = "05fe9b571ea4fb198f5012405cb39a132cf23eee50feaa496524c149b2502692";
    let nupkg_path = out_dir.join("conpty.nupkg.zip");
    let extract_dir = out_dir.join("conpty");

    #[cfg(windows)]
    {
        let download_script = format!(
            "$ProgressPreference = 'SilentlyContinue'; [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12; Invoke-WebRequest -Uri '{}' -OutFile '{}'",
            conpty_url,
            nupkg_path.display()
        );

        let download_result = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &download_script,
            ])
            .output();

        match download_result {
            Ok(output) if output.status.success() => {
                println!("Downloaded conpty nupkg successfully");

                if !verify_sha256(&nupkg_path, conpty_sha256) {
                    return;
                }

                let extract_script = format!(
                    "$ProgressPreference = 'SilentlyContinue'; Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
                    nupkg_path.display(),
                    extract_dir.display()
                );

                let extract_result = Command::new("powershell")
                    .args(["-NoProfile", "-NonInteractive", "-Command", &extract_script])
                    .output();

                match extract_result {
                    Ok(output) if output.status.success() => {
                        install_conpty_artifacts(&extract_dir, target_dir, target_arch);
                    }
                    Ok(output) => {
                        println!(
                            "cargo::warning=Failed to extract conpty nupkg: {}",
                            String::from_utf8_lossy(&output.stderr)
                        );
                    }
                    Err(e) => {
                        println!(
                            "cargo::warning=Failed to run PowerShell for extraction: {}",
                            e
                        );
                    }
                }
            }
            Ok(output) => {
                println!(
                    "cargo::warning=Failed to download conpty nupkg: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            Err(e) => {
                println!(
                    "cargo::warning=Failed to run PowerShell for download: {}",
                    e
                );
            }
        }
    }

    #[cfg(not(windows))]
    {
        let download_ok = if nupkg_path.exists() {
            true
        } else {
            match Command::new("curl")
                .args(["-fsSL", "-o", &nupkg_path.to_string_lossy(), conpty_url])
                .status()
            {
                Ok(status) if status.success() => {
                    println!("Downloaded conpty nupkg successfully");
                    true
                }
                Ok(status) => {
                    println!(
                        "cargo::warning=Failed to download conpty nupkg: curl exited {status}"
                    );
                    false
                }
                Err(e) => {
                    println!("cargo::warning=Failed to run curl for conpty download: {e}");
                    false
                }
            }
        };

        if download_ok
            && verify_sha256(&nupkg_path, conpty_sha256)
            && extract_zip(&nupkg_path, &extract_dir)
        {
            install_conpty_artifacts(&extract_dir, target_dir, target_arch);
        }
    }
}

/// Checks a downloaded archive against the pinned digest and removes it on mismatch, so a
/// corrupt or substituted download cannot be extracted and a cached bad copy is not reused.
fn verify_sha256(path: &std::path::Path, expected: &str) -> bool {
    use sha2::{Digest as _, Sha256};

    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) => {
            println!(
                "cargo::warning=Failed to read conpty nupkg {}: {e}",
                path.display()
            );
            return false;
        }
    };
    let actual = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if actual.eq_ignore_ascii_case(expected) {
        return true;
    }
    println!(
        "cargo::warning=conpty nupkg SHA-256 mismatch for {}: expected {expected}, got {actual}",
        path.display()
    );
    if let Err(e) = std::fs::remove_file(path) {
        println!(
            "cargo::warning=Failed to remove mismatched conpty nupkg {}: {e}",
            path.display()
        );
    }
    false
}

fn install_conpty_artifacts(
    extract_dir: &std::path::Path,
    target_dir: &std::path::Path,
    target_arch: &str,
) {
    let conpty_dll_target = target_dir.join("conpty.dll");
    let open_console_target = target_dir.join("OpenConsole.exe");
    let (conpty_dll_source, open_console_source) = if target_arch == "x86_64" {
        (
            extract_dir.join("runtimes/win-x64/native/conpty.dll"),
            extract_dir.join("build/native/runtimes/x64/OpenConsole.exe"),
        )
    } else {
        (
            extract_dir.join("runtimes/win-arm64/native/conpty.dll"),
            extract_dir.join("build/native/runtimes/arm64/OpenConsole.exe"),
        )
    };

    match std::fs::copy(&conpty_dll_source, &conpty_dll_target) {
        Ok(_) => println!("Copied conpty.dll to {}", conpty_dll_target.display()),
        Err(e) => println!(
            "cargo::warning=Failed to copy conpty.dll from {}: {}",
            conpty_dll_source.display(),
            e
        ),
    }

    match std::fs::copy(&open_console_source, &open_console_target) {
        Ok(_) => println!(
            "Copied OpenConsole.exe to {}",
            open_console_target.display()
        ),
        Err(e) => println!(
            "cargo::warning=Failed to copy OpenConsole.exe from {}: {}",
            open_console_source.display(),
            e
        ),
    }
}

#[cfg(not(windows))]
fn extract_zip(zip_path: &std::path::Path, extract_dir: &std::path::Path) -> bool {
    if extract_dir.exists()
        && let Err(e) = std::fs::remove_dir_all(extract_dir)
    {
        println!(
            "cargo::warning=Failed to clear conpty extract dir {}: {e}",
            extract_dir.display()
        );
        return false;
    }
    if let Err(e) = std::fs::create_dir_all(extract_dir) {
        println!(
            "cargo::warning=Failed to create conpty extract dir {}: {e}",
            extract_dir.display()
        );
        return false;
    }

    if Command::new("unzip")
        .args([
            "-qo",
            &zip_path.to_string_lossy(),
            "-d",
            &extract_dir.to_string_lossy(),
        ])
        .status()
        .is_ok_and(|status| status.success())
    {
        return true;
    }

    match Command::new("python3")
        .args([
            "-c",
            "import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])",
            &zip_path.to_string_lossy(),
            &extract_dir.to_string_lossy(),
        ])
        .status()
    {
        Ok(status) if status.success() => true,
        Ok(status) => {
            println!("cargo::warning=Failed to extract conpty nupkg: python3 exited {status}");
            false
        }
        Err(e) => {
            println!("cargo::warning=Failed to extract conpty nupkg: {e}");
            false
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn icon_path() -> std::path::PathBuf {
    use std::str::FromStr;

    let release_channel = option_env!("RELEASE_CHANNEL").unwrap_or("dev");
    let channel = match release_channel {
        "stable" => "",
        "preview" => "-preview",
        "nightly" => "-nightly",
        "dev" => "-dev",
        _ => "-dev",
    };

    #[cfg(windows)]
    let icon = format!("resources/windows/app-icon{}.ico", channel);
    #[cfg(not(windows))]
    let icon = format!("resources/app-icon{}.png", channel);

    std::path::PathBuf::from_str(&icon).unwrap()
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
fn prepare_app_icon_x11() {
    use image::{ImageReader, imageops};
    use std::env;
    use std::path::Path;

    let out_dir = env::var("OUT_DIR").unwrap();

    let resized_image = ImageReader::open(icon_path())
        .unwrap()
        .decode()
        .unwrap()
        .resize(256, 256, imageops::FilterType::Lanczos3);

    // name should match include_bytes! call in src/zzz.rs
    let icon_out_path = Path::new(&out_dir).join("app_icon.png");
    resized_image.save(&icon_out_path).expect("saving app icon");

    println!("cargo:rerun-if-env-changed=RELEASE_CHANNEL");
    println!("cargo:rerun-if-changed={}", icon_path().to_string_lossy());
}
