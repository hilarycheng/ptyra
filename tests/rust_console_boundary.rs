use std::{fs, path::Path};

fn independent_package(manifest: &toml::Table) -> Result<(), &'static str> {
    let package = manifest
        .get("package")
        .and_then(toml::Value::as_table)
        .ok_or("missing package")?;
    for (key, expected) in [
        ("name", "rust-console"),
        ("edition", "2024"),
        ("license", "MIT"),
    ] {
        if package.get(key).and_then(toml::Value::as_str) != Some(expected) {
            return Err("package metadata must be self-contained");
        }
    }
    if !package
        .get("version")
        .and_then(toml::Value::as_str)
        .is_some_and(|version| !version.is_empty())
        || package.get("publish").and_then(toml::Value::as_bool) != Some(false)
        || package.contains_key("workspace")
    {
        return Err("package must be versioned locally and unpublished");
    }
    let library = manifest
        .get("lib")
        .and_then(toml::Value::as_table)
        .ok_or("missing library target")?;
    let binaries = manifest
        .get("bin")
        .and_then(toml::Value::as_array)
        .filter(|targets| targets.len() == 1)
        .ok_or("expected one host target")?;
    if library.get("path").and_then(toml::Value::as_str) != Some("src/lib.rs")
        || binaries[0].get("name").and_then(toml::Value::as_str) != Some("rust-console-host")
        || binaries[0].get("path").and_then(toml::Value::as_str) != Some("src/main.rs")
    {
        return Err("library and host sources must belong to the package");
    }
    for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if manifest
            .get(key)
            .is_some_and(|value| value.as_table().is_none_or(|table| !table.is_empty()))
        {
            return Err("only Windows target dependencies are allowed");
        }
    }
    let targets = manifest
        .get("target")
        .and_then(toml::Value::as_table)
        .filter(|targets| targets.len() == 1)
        .ok_or("expected Windows dependency boundary")?;
    let (target, settings) = targets.iter().next().unwrap();
    if ![
        "cfg(windows)",
        "cfg(target_os = \"windows\")",
        "cfg(all(target_os = \"windows\", target_arch = \"x86_64\"))",
    ]
    .contains(&target.as_str())
        || settings.as_table().is_none_or(|table| table.len() != 1)
    {
        return Err("unexpected platform or dependency section");
    }
    let dependencies = settings
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .filter(|dependencies| dependencies.len() == 1)
        .ok_or("unexpected native dependency")?;
    let windows = dependencies
        .get("windows-sys")
        .and_then(toml::Value::as_table)
        .ok_or("missing Windows bindings")?;
    if windows.get("version").and_then(toml::Value::as_str) != Some("=0.61.2")
        || windows
            .keys()
            .any(|key| !["version", "default-features", "features"].contains(&key.as_str()))
    {
        return Err("native dependency must not inherit or rename another package");
    }
    Ok(())
}

#[test]
fn rust_console_build_boundary_has_no_ptyra_dependency() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("rust-console");
    let manifest: toml::Table = fs::read_to_string(root.join("Cargo.toml"))
        .unwrap()
        .parse()
        .unwrap();
    independent_package(&manifest).unwrap();
    for source in ["src/lib.rs", "src/main.rs", "LICENSE", "LICENSE.upstream"] {
        assert!(
            root.join(source).is_file(),
            "missing package file: {source}"
        );
    }
    for injected in [
        "[dependencies]\nptyra = { path = \"..\" }",
        "[dependencies]\nrenamed = { package = \"ptyra\", path = \"..\" }",
        "[dev-dependencies]\nptyra = { path = \"..\" }",
        "[build-dependencies]\nptyra = { path = \"..\" }",
    ] {
        let mut dependent = manifest.clone();
        dependent.extend(injected.parse::<toml::Table>().unwrap());
        assert!(independent_package(&dependent).is_err(), "{injected}");
    }
    let mut inherited = manifest.clone();
    let target = inherited["target"].as_table_mut().unwrap();
    let windows = target.iter_mut().next().unwrap().1["dependencies"]["windows-sys"]
        .as_table_mut()
        .unwrap();
    windows.insert("workspace".into(), true.into());
    assert!(independent_package(&inherited).is_err());
}
