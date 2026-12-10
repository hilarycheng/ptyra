use std::{collections::BTreeSet, fs, path::Path};

fn inventory_is_complete(manifest: &toml::Table, catalog: &str, tasks: &str) -> Result<(), String> {
    // 固定來源清單，防止同時刪除兩份資料後仍通過；此指紋不作安全驗證。
    let fingerprint = catalog
        .lines()
        .flat_map(|line| line.bytes().chain(*b"\n"))
        .fold(0xcbf29ce484222325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        });
    if fingerprint != 0x63158549b8e6840b {
        return Err("source catalog differs from reviewed upstream baseline".into());
    }
    let upstream = manifest
        .get("upstream")
        .and_then(toml::Value::as_table)
        .ok_or("missing upstream")?;
    for (key, expected) in [
        ("repository", "https://github.com/microsoft/terminal"),
        ("commit", "f88b209f1e57e1d8ca35977260c3cddacccaeb31"),
        ("tag", "v1.25.3131.0"),
        ("license", "MIT"),
        ("target", "Windows 11 x64"),
        ("coverage", "classified-not-implemented"),
    ] {
        if upstream.get(key).and_then(toml::Value::as_str) != Some(expected) {
            return Err(format!("invalid upstream {key}"));
        }
    }
    let mut expected = BTreeSet::new();
    for line in catalog
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
    {
        let columns: Vec<_> = line.split('\t').collect();
        if columns.len() != 4
            || !columns[2].parse::<usize>().is_ok_and(|line| line > 0)
            || columns[1].is_empty()
            || columns[3].is_empty()
            || !expected.insert(columns[0])
        {
            return Err("invalid or duplicate source catalog entry".into());
        }
    }
    if expected.len() != 517 {
        return Err("source catalog entry count changed".into());
    }
    let surfaces = manifest
        .get("surface")
        .and_then(toml::Value::as_array)
        .ok_or("missing surfaces")?;
    let mut covered = BTreeSet::new();
    let mut ids = BTreeSet::new();
    for surface in surfaces {
        let surface = surface.as_table().ok_or("invalid surface")?;
        let text = |key| {
            surface
                .get(key)
                .and_then(toml::Value::as_str)
                .filter(|s| !s.trim().is_empty())
        };
        let id = text("id").ok_or("missing surface id")?;
        if !ids.insert(id) {
            return Err(format!("duplicate surface {id}"));
        }
        for key in ["behavior", "reuse", "boundary", "verification"] {
            text(key).ok_or_else(|| format!("missing {key}: {id}"))?;
        }
        if !matches!(
            text("abi"),
            Some("private" | "public" | "internal" | "mixed")
        ) {
            return Err(format!("unclassified ABI: {id}"));
        }
        let task_ids = surface
            .get("tasks")
            .and_then(toml::Value::as_array)
            .ok_or("missing tasks")?;
        if task_ids.is_empty() {
            return Err(format!("unassigned surface: {id}"));
        }
        for task in task_ids {
            let task = task.as_integer().ok_or("invalid task id")?;
            if !tasks.lines().any(|line| {
                line.starts_with(&format!("- [ ] **TASK-{task} —"))
                    || line.starts_with(&format!("- [x] **TASK-{task} —"))
            }) {
                return Err(format!("undefined TASK-{task}"));
            }
        }
        let symbols = surface
            .get("symbols")
            .and_then(toml::Value::as_array)
            .ok_or("missing symbols")?;
        if symbols.is_empty() {
            return Err(format!("empty surface: {id}"));
        }
        for symbol in symbols {
            let symbol = symbol.as_str().ok_or("invalid symbol")?;
            if !expected.contains(symbol) || !covered.insert(symbol) {
                return Err(format!("unknown or duplicate symbol: {symbol}"));
            }
        }
    }
    if covered != expected {
        return Err(format!(
            "unclassified symbols: {:?}",
            expected.difference(&covered).collect::<Vec<_>>()
        ));
    }
    Ok(())
}

#[test]
fn rust_console_inventory_has_no_unclassified_surface() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest: toml::Table = fs::read_to_string(root.join("rust-console/compatibility.toml"))
        .expect("missing TASK-250 inventory")
        .parse()
        .unwrap();
    let catalog = fs::read_to_string(root.join("rust-console/upstream-surfaces.tsv")).unwrap();
    let tasks = fs::read_to_string(root.join("TASKS.md")).unwrap();
    inventory_is_complete(&manifest, &catalog, &tasks).unwrap();

    let mutate = |change: fn(&mut toml::Table)| {
        let mut broken = manifest.clone();
        change(&mut broken);
        assert!(inventory_is_complete(&broken, &catalog, &tasks).is_err());
    };
    mutate(|m| {
        m.get_mut("surface")
            .unwrap()
            .as_array_mut()
            .unwrap()
            .remove(0);
    });
    mutate(|m| {
        let surfaces = m.get_mut("surface").unwrap().as_array_mut().unwrap();
        surfaces.push(surfaces[0].clone());
    });
    mutate(|m| {
        m["surface"][0]["symbols"][0] = "unknown-entry".into();
    });
    mutate(|m| {
        m["surface"][0]["tasks"] = toml::Value::Array(vec![]);
    });
    mutate(|m| {
        m["surface"][0]["tasks"][0] = 9999.into();
    });
    mutate(|m| {
        m["surface"][0]["abi"] = "unknown".into();
    });
    mutate(|m| {
        m["upstream"]["commit"] = "main".into();
    });
    assert!(inventory_is_complete(&manifest, "", &tasks).is_err());
    let first = catalog
        .lines()
        .find(|line| !line.starts_with('#') && !line.is_empty())
        .unwrap();
    assert!(inventory_is_complete(&manifest, &format!("{catalog}\n{first}\n"), &tasks).is_err());

    let mut reduced = manifest.clone();
    let removed = reduced["surface"][0]["symbols"]
        .as_array_mut()
        .unwrap()
        .remove(0)
        .as_str()
        .unwrap()
        .to_owned();
    let reduced_catalog = catalog
        .lines()
        .filter(|line| !line.starts_with(&format!("{removed}\t")))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(inventory_is_complete(&reduced, &reduced_catalog, &tasks).is_err());
}
