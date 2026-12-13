use std::path::PathBuf;

use rustbase_xtask::canon::Exempt;

/// Resolve the workspace root (the parent of the xtask
/// crate directory).
pub fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask crate always lives under workspace root")
        .to_path_buf()
}

/// This project's settings for the shared `rustbase-xtask`
/// gates. The project name sets the dependency-age environment variable
/// prefix and user agent. Root-level npm is used only for browser tests.
/// Canon permits the upstream crate path to be absent because shared
/// template-maintenance instructions refer to it; this project's actual
/// crate lives at `crates/sessionary`. Existing project files are checked.
pub fn tasks_config() -> rustbase_xtask::Config {
    let mut cfg =
        rustbase_xtask::Config::for_project("sessionary", workspace_root());
    cfg.audit_npm_dir = Some(".".into());
    cfg.canon.absent_on_purpose = vec![Exempt::new(
        "crates/rustbase/Cargo.toml",
        "upstream template crate referenced by shared maintenance \
         instructions; the local crate is crates/sessionary/Cargo.toml",
    )];
    cfg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canon_exemptions_are_valid_and_only_cover_absent_template_paths() {
        let rules = tasks_config().canon;
        assert_eq!(rules.validate(), Ok(()));
        for exemption in rules.absent_on_purpose {
            assert!(
                !workspace_root().join(&exemption.path).exists(),
                "existing project file must not be exempt: {}",
                exemption.path
            );
        }
    }

    #[test]
    fn workspace_root_contains_cargo_toml() {
        let root = workspace_root();
        assert!(
            root.join("Cargo.toml").is_file(),
            "workspace root should contain Cargo.toml: {}",
            root.display()
        );
    }
}
