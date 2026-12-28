use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

const QT_MODULES: &[&str] = &["Qt6Core", "Qt6Gui", "Qt6Widgets", "Qt6Qml", "Qt6Quick", "Qt6Svg"];

fn main() {
    println!("cargo:rerun-if-changed=cpp/bridge.h");
    println!("cargo:rerun-if-changed=cpp/bridge.cpp");
    println!("cargo:rerun-if-env-changed=QTDIR");
    println!("cargo:rerun-if-env-changed=QT6_DIR");
    println!("cargo:rerun-if-env-changed=QT6_INCLUDE_DIR");
    println!("cargo:rerun-if-env-changed=QT6_LIB_DIR");
    println!("cargo:rerun-if-env-changed=QT6_MOC");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let qt = QtInfo::discover();

    let mut cc_build = cc::Build::new();
    cc_build.cpp(true).std("c++17").include(&qt.include_dir);
    for module in QT_MODULES {
        cc_build.include(qt.include_dir.join(module));
    }
    if target_env == "msvc" {
        cc_build.flag("/EHsc");
        cc_build.flag("/Zc:__cplusplus");
        // Obrigatório pelo Qt 6 no MSVC (Q_STATIC_ASSERT em qcompilerdetection.h).
        cc_build.flag("/permissive-");
        cc_build.flag("/utf-8");
    } else if target_os != "windows" {
        cc_build.flag("-fPIC");
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let moc_output = out_dir.join("moc_bridge.cpp");
    let moc = qt.moc.as_ref().expect("moc do Qt 6 não encontrado");
    let mut moc_cmd = Command::new(moc);
    moc_cmd
        .arg(format!("-I{}", qt.include_dir.display()))
        .arg("cpp/bridge.h")
        .arg("-o")
        .arg(&moc_output);
    let status = moc_cmd.status().unwrap_or_else(|e| panic!("Falha ao executar {}: {}", moc.display(), e));
    assert!(status.success(), "moc falhou com status {}", status);

    cc_build
        .file("cpp/bridge.cpp")
        .file(&moc_output)
        .compile("superfeed_qt_bridge");

    if target_os == "macos" {
        println!("cargo:rustc-link-search=framework={}", qt.lib_dir.display());
    } else {
        println!("cargo:rustc-link-search=native={}", qt.lib_dir.display());
    }
    for module in QT_MODULES {
        if target_os == "macos" {
            println!("cargo:rustc-link-lib=framework={}", module);
        } else {
            println!("cargo:rustc-link-lib={}", module);
        }
    }

    if !qt.plugins_dir.as_ref().map_or(false, |p| p.is_dir()) {
        eprintln!("aviso: pasta de plugins Qt não encontrada ({:?})", qt.plugins_dir);
    }
    if let Some(plugins) = &qt.plugins_dir {
        println!("cargo:rustc-env=SUPERFEED_QT_PLUGINS={}", plugins.display());
    }
    if let Some(qml) = &qt.qml_dir {
        println!("cargo:rustc-env=SUPERFEED_QT_QML={}", qml.display());
    }
}

struct QtInfo {
    include_dir: PathBuf,
    lib_dir: PathBuf,
    moc: Option<PathBuf>,
    plugins_dir: Option<PathBuf>,
    qml_dir: Option<PathBuf>,
}

impl QtInfo {
    fn discover() -> Self {
        let mut include_dir = env::var("QT6_INCLUDE_DIR").ok().map(PathBuf::from);
        let mut lib_dir = env::var("QT6_LIB_DIR").ok().map(PathBuf::from);
        let mut moc = env::var("QT6_MOC").ok().map(PathBuf::from);
        let mut plugins_dir = None;
        let mut qml_dir = None;

        if let Some(qmake) = find_qmake() {
            if include_dir.is_none() {
                include_dir = qmake_query(&qmake, "QT_INSTALL_HEADERS");
            }
            if lib_dir.is_none() {
                lib_dir = qmake_query(&qmake, "QT_INSTALL_LIBS");
            }
            if moc.is_none() {
                // No Ubuntu/Debian o moc do Qt 6 fica em QT_INSTALL_LIBEXECS
                // (ex.: /usr/lib/qt6/libexec/moc), não em QT_INSTALL_BINS.
                for var in ["QT_INSTALL_LIBEXECS", "QT_INSTALL_BINS"] {
                    if let Some(bins) = qmake_query(&qmake, var) {
                        for name in ["moc", "moc6", "moc-qt6", "moc.exe"] {
                            let candidate = bins.join(name);
                            if candidate.is_file() {
                                moc = Some(candidate);
                                break;
                            }
                        }
                    }
                    if moc.is_some() {
                        break;
                    }
                }
            }
            plugins_dir = qmake_query(&qmake, "QT_INSTALL_PLUGINS");
            qml_dir = qmake_query(&qmake, "QT_INSTALL_QML");
        }

        if env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" {
            if include_dir.is_none() || lib_dir.is_none() || moc.is_none() {
                if let Ok(out) = Command::new("pkg-config")
                    .args(["--modversion", "Qt6Core"])
                    .output()
                {
                    if out.status.success() {
                        if include_dir.is_none() {
                            include_dir = pkg_var("Qt6Core", "includedir");
                        }
                        if lib_dir.is_none() {
                            lib_dir = pkg_var("Qt6Core", "libdir");
                        }
                        if moc.is_none() {
                            for var in ["libexecdir", "bindir"] {
                                if let Some(bindir) = pkg_var("Qt6Core", var) {
                                    for name in ["moc", "moc6", "moc-qt6"] {
                                        let candidate = bindir.join(name);
                                        if candidate.is_file() {
                                            moc = Some(candidate);
                                            break;
                                        }
                                    }
                                }
                                if moc.is_some() {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        let include_dir = include_dir.unwrap_or_else(|| {
            panic!(
                "Qt 6 não encontrado. Instale os pacotes de desenvolvimento do Qt 6 \
                 (ex.: qt6-base-dev qt6-declarative-dev libqt6svg6-dev no Ubuntu) ou \
                 defina QTDIR / QT6_INCLUDE_DIR, QT6_LIB_DIR e QT6_MOC."
            )
        });
        let lib_dir = lib_dir.unwrap_or_else(|| include_dir.parent().unwrap_or(&include_dir).join("lib"));
        if !include_dir.is_dir() {
            panic!("Diretório de headers do Qt não existe: {}", include_dir.display());
        }

        let moc = moc
            .or_else(|| find_moc_near_qt(&include_dir, &lib_dir))
            .or_else(|| find_in_path(&["moc", "moc6", "moc-qt6"]));
        if moc.is_none() {
            panic!("moc do Qt 6 não encontrado. Defina QT6_MOC ou QTDIR.");
        }

        Self { include_dir, lib_dir, moc, plugins_dir, qml_dir }
    }
}

fn find_qmake() -> Option<PathBuf> {
    for root in ["QTDIR", "QT6_DIR"] {
        if let Ok(dir) = env::var(root) {
            for name in ["qmake6", "qmake", "qmake-qt6", "qmake6.exe", "qmake.exe"] {
                let candidate = Path::new(&dir).join("bin").join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    find_in_path(&["qmake6", "qmake", "qmake-qt6", "qmake6.exe", "qmake.exe"])
}

fn find_moc_near_qt(include_dir: &Path, lib_dir: &Path) -> Option<PathBuf> {
    let mut dirs = Vec::new();
    for base in [include_dir.parent(), lib_dir.parent(), Some(lib_dir)] {
        if let Some(base) = base {
            dirs.push(base.join("libexec"));
            dirs.push(base.join("bin"));
            dirs.push(base.join("libexec/qt6"));
            dirs.push(base.join("qt6/libexec"));
            dirs.push(base.join("qt6/bin"));
        }
    }
    for dir in dirs {
        for name in ["moc", "moc6", "moc-qt6", "moc.exe"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn find_in_path(names: &[&str]) -> Option<PathBuf> {
    let path_var = env::var("PATH").unwrap_or_default();
    for dir in env::split_paths(&path_var) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn qmake_query(qmake: &Path, var: &str) -> Option<PathBuf> {
    let out = Command::new(qmake).args(["-query", var]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if value.is_empty() || value == "**Unknown**" {
        None
    } else {
        Some(PathBuf::from(value))
    }
}

fn pkg_var(package: &str, var: &str) -> Option<PathBuf> {
    let out = Command::new("pkg-config")
        .args([format!("--variable={}", var), package.to_string()])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if value.is_empty() {
        None
    } else {
        Some(PathBuf::from(value))
    }
}
