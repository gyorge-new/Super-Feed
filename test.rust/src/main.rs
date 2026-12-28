//! Ponto de entrada do SuperFeed em Rust + Qt/QML.
//! Os callbacks `rs_*` e o estado da aplicação ficam na biblioteca (`app_bridge`)
//! para que a ponte C++ linke tanto em `superfeed` quanto em `feeder`.
use superfeed::bridge;
use std::ffi::CString;
use std::os::raw::{c_char, c_int};
use std::path::PathBuf;

fn find_qml_path() -> PathBuf {
    if let Ok(path) = std::env::var("SUPERFEED_QML") {
        if !path.trim().is_empty() {
            return PathBuf::from(path);
        }
    }
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("Main.qml"));
            candidates.push(parent.join("../Main.qml"));
            candidates.push(parent.join("../../Main.qml"));
            candidates.push(parent.join("../../../Main.qml"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("Main.qml"));
        candidates.push(cwd.join("../Main.qml"));
    }
    for candidate in candidates {
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("Main.qml")
}

fn setup_qt_env() {
    if let Some(plugins) = option_env!("SUPERFEED_QT_PLUGINS") {
        if std::env::var_os("QT_PLUGIN_PATH").is_none() && PathBuf::from(plugins).is_dir() {
            std::env::set_var("QT_PLUGIN_PATH", plugins);
        }
    }
    if let Some(qml) = option_env!("SUPERFEED_QT_QML") {
        if PathBuf::from(qml).is_dir() {
            if std::env::var_os("QML2_IMPORT_PATH").is_none() {
                std::env::set_var("QML2_IMPORT_PATH", qml);
            }
            if std::env::var_os("QML_IMPORT_PATH").is_none() {
                std::env::set_var("QML_IMPORT_PATH", qml);
            }
        }
    }
}

fn main() {
    setup_qt_env();

    let qml_path = find_qml_path().to_string_lossy().into_owned();
    let qml_c = CString::new(qml_path.replace('\0', "")).unwrap();
    let args: Vec<CString> = std::env::args_os()
        .map(|a| CString::new(a.to_string_lossy().replace('\0', "")).unwrap())
        .collect();
    let mut argv: Vec<*mut c_char> = args.iter().map(|a| a.as_ptr() as *mut c_char).collect();
    argv.push(std::ptr::null_mut());

    let code = unsafe {
        bridge::qt_run_app(args.len() as c_int, argv.as_mut_ptr(), qml_c.as_ptr())
    };
    std::process::exit(code);
}
