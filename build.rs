use std::{env, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=vendor/CascLib/CMakeLists.txt");
    println!("cargo:rerun-if-changed=vendor/CascLib/src");
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("casclib-build");
    let src = PathBuf::from("vendor/CascLib");
    let mut configure = Command::new("cmake");
    configure.args([
        "-S",
        src.to_str().unwrap(),
        "-B",
        out.to_str().unwrap(),
        "-DCASC_BUILD_SHARED_LIB=OFF",
        "-DCASC_BUILD_STATIC_LIB=ON",
        "-DCASC_BUILD_TESTS=OFF",
        "-DCMAKE_DISABLE_FIND_PACKAGE_ZLIB=TRUE",
        "-DCMAKE_POLICY_VERSION_MINIMUM=3.5",
        "-DCMAKE_BUILD_TYPE=Release",
    ]);
    if target_os == "windows" {
        configure.args([
            "-A",
            "x64",
            "-DCASC_UNICODE=ON",
            "-DCMAKE_POLICY_DEFAULT_CMP0091=NEW",
            "-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded",
        ]);
    } else if target_os == "macos" {
        // Prevent legacy vendored zlib zutil.h from redefining fdopen() to NULL on modern macOS SDKs.
        configure.arg("-DCMAKE_C_FLAGS=-Dfdopen=fdopen");
    }
    let status = configure.status().expect("cmake configure CascLib");
    assert!(status.success(), "CascLib CMake configure failed");
    let status = Command::new("cmake")
        .args([
            "--build",
            out.to_str().unwrap(),
            "--config",
            "Release",
            "--target",
            "casc_static",
        ])
        .status()
        .expect("cmake build CascLib");
    assert!(status.success(), "CascLib CMake build failed");
    println!(
        "cargo:rustc-link-search=native={}",
        out.join("Release").display()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=casc");
    if target_os == "windows" {
        for lib in [
            "wininet", "ws2_32", "advapi32", "user32", "shell32", "ole32",
        ] {
            println!("cargo:rustc-link-lib={lib}");
        }
    } else if target_os == "macos" {
        println!("cargo:rustc-link-lib=c++");
        println!("cargo:rustc-link-lib=framework=Carbon");
    } else {
        println!("cargo:rustc-link-lib=stdc++");
    }
}
