#[test]
fn release_workflow_config_is_valid() {
    let workflow = include_str!("../.github/workflows/release.yml");
    assert!(workflow.contains("\"on\":\n  push:\n    tags:\n      - \"v*\""));
    assert!(workflow.contains("permissions:\n  contents: write\n\n"));
    assert!(workflow.contains("runs-on: ubuntu-24.04"));

    for reference in workflow
        .lines()
        .filter_map(|line| line.split("uses: ").nth(1))
    {
        let (_, revision) = reference
            .split_whitespace()
            .next()
            .unwrap()
            .split_once('@')
            .unwrap();
        assert!(revision.len() == 40 && revision.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    let mut remaining = workflow;
    for required in [
        "cargo metadata --locked",
        "test \"$tag_version\" = \"$package_version\"",
        "desktop-file-validate",
        "cargo fmt --all -- --check",
        "cargo clippy --workspace --all-targets -- -D warnings",
        "cargo test --workspace",
        "cargo build --release --locked",
        "tar -C target/release",
        "sha256sum",
        "gh release create \"$GITHUB_REF_NAME\" \"dist/$ARCHIVE\" \"dist/$ARCHIVE.sha256\"",
        "--verify-tag",
        "--draft",
        "gh release view",
        "gh release download",
        "sha256sum --check",
        "cmp",
    ] {
        remaining = remaining
            .split_once(required)
            .unwrap_or_else(|| panic!("missing or out-of-order release step: {required}"))
            .1;
    }
    assert!(!workflow.contains("continue-on-error: true"));
}
