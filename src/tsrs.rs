use std::fs;
use std::path::{Path, PathBuf};

use zed_extension_api::serde_json::{Value, json};
use zed_extension_api::{self as zed, LanguageServerId, Result, Worktree, settings::LspSettings};

const PACKAGE_NAME: &str = "tsrs";
const FAST_ENV_VAR: &str = "TSRS_FAST";

struct TsRsExtension {
    cached_binary_path: Option<String>,
    cached_requested_version: Option<Option<String>>,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct TsRsSettings {
    package_version: Option<String>,
    fast: Option<bool>,
}

impl TsRsSettings {
    fn from_lsp_settings(settings: &Value) -> Self {
        let package_version = settings
            .get("package_version")
            .and_then(|v| v.as_str())
            .map(ToString::to_string);

        let fast = settings.get("fast").and_then(|v| v.as_bool());

        Self {
            package_version,
            fast,
        }
    }
}

fn merge_json_value_into(source: Value, target: &mut Value) {
    match (source, target) {
        (Value::Object(source), Value::Object(target)) => {
            for (key, value) in source {
                if let Some(target) = target.get_mut(&key) {
                    merge_json_value_into(value, target);
                } else {
                    target.insert(key, value);
                }
            }
        }

        (Value::Array(source), Value::Array(target)) => {
            for value in source {
                target.push(value);
            }
        }

        (source, target) => *target = source,
    }
}

fn platform_packages_for(platform: zed::Os, arch: zed::Architecture) -> Result<Vec<String>> {
    let arch = match arch {
        zed::Architecture::Aarch64 => "arm64",
        zed::Architecture::X86 => {
            return Err(
                "32-bit x86 architecture is not supported. Please use a 64-bit system.".to_string(),
            );
        }
        zed::Architecture::X8664 => "x64",
    };

    let packages = match platform {
        zed::Os::Mac => vec![format!("@tsrs/darwin-{arch}")],
        zed::Os::Windows => vec![format!("@tsrs/win32-{arch}")],
        // Zed's extension API does not distinguish glibc vs musl on Linux, so check both
        // platform packages published by tsrs and use whichever npm installed.
        zed::Os::Linux => vec![
            format!("@tsrs/linux-{arch}-gnu"),
            format!("@tsrs/linux-{arch}-musl"),
        ],
    };

    Ok(packages)
}

fn binary_name_for(platform: zed::Os) -> &'static str {
    match platform {
        zed::Os::Windows => "tsrs.exe",
        zed::Os::Mac | zed::Os::Linux => "tsrs",
    }
}

fn find_native_binary_in(
    node_modules_dir: &Path,
    platform: zed::Os,
    arch: zed::Architecture,
) -> Result<PathBuf> {
    let candidates = platform_packages_for(platform, arch)?;
    let binary_name = binary_name_for(platform);

    let mut found_package_dir = None;
    for package_name in &candidates {
        let package_path = node_modules_dir.join(package_name);
        if package_path.exists() {
            let binary_path = package_path.join(binary_name);
            if binary_path.is_file() {
                return Ok(binary_path);
            }
            found_package_dir = Some(binary_path);
        }
    }

    if let Some(missing_binary_path) = found_package_dir {
        return Err(format!(
            "Native binary not found at {}. The platform package may be corrupted.",
            missing_binary_path.display()
        ));
    }

    Err(format!(
        "Platform package ({}) not found in {}. Make sure the tsrs package installed its platform-specific optional dependency.",
        candidates.join(" or "),
        node_modules_dir.display()
    ))
}

fn apply_fast_env(env: &mut Vec<(String, String)>, fast: Option<bool>) {
    let Some(fast) = fast else {
        return;
    };

    if env.iter().any(|(key, _)| key == FAST_ENV_VAR) {
        return;
    }

    env.push((
        FAST_ENV_VAR.to_string(),
        if fast { "1" } else { "0" }.to_string(),
    ));
}

fn build_initialization_options(user_options: Option<Value>) -> Value {
    let mut initialization_options = json!({
        "codeLensShowLocationsCommandName": "editor.action.showReferences"
    });

    if let Some(user_options) = user_options {
        merge_json_value_into(user_options, &mut initialization_options);
    }

    initialization_options
}

fn build_workspace_configuration(user_settings: Option<Value>) -> Value {
    let config = json!({
        "inlayHints": {
            "parameterNames": {
                "enabled": "all",
                "suppressWhenArgumentMatchesName": false
            },
            "parameterTypes": {
                "enabled": true
            },
            "variableTypes": {
                "enabled": true,
                "suppressWhenTypeMatchesName": false
            },
            "propertyDeclarationTypes": {
                "enabled": true
            },
            "functionLikeReturnTypes": {
                "enabled": true
            },
            "enumMemberValues": {
                "enabled": true
            }
        },
        "implementationsCodeLens": {
            "enabled": true,
            "showOnAllClassMethods": true,
            "showOnInterfaceMethods": true
        },
        "referencesCodeLens": {
            "enabled": true,
            "showOnAllFunctions": true
        }
    });

    let mut settings = json!({
        "typescript": config.clone(),
        "javascript": config
    });

    if let Some(user_settings) = user_settings {
        merge_json_value_into(user_settings, &mut settings);
    }

    if let Some(object) = settings.as_object_mut() {
        object.remove("package_version");
        object.remove("fast");
    }

    settings
}

impl TsRsExtension {
    fn get_native_binary_path() -> Result<PathBuf> {
        let (platform, arch) = zed::current_platform();
        find_native_binary_in(Path::new("node_modules"), platform, arch)
    }

    fn binary_exists(&self) -> bool {
        Self::get_native_binary_path().is_ok()
    }

    fn get_installed_version(&self) -> Option<String> {
        zed::npm_package_installed_version(PACKAGE_NAME)
            .ok()
            .flatten()
    }

    fn should_install_or_update(&self, target_version: &str) -> bool {
        if !self.binary_exists() {
            return true;
        }

        match self.get_installed_version() {
            Some(installed_version) => installed_version != target_version,
            None => true,
        }
    }

    fn install_package(
        &mut self,
        id: &LanguageServerId,
        custom_version: Option<&str>,
    ) -> Result<()> {
        zed::set_language_server_installation_status(
            id,
            &zed::LanguageServerInstallationStatus::CheckingForUpdate,
        );

        let target_version = match custom_version {
            Some(version) => Some(version.to_string()),
            None => match zed::npm_package_latest_version(PACKAGE_NAME) {
                Ok(version) => Some(version),
                Err(_) if self.binary_exists() => None,
                Err(err) => return Err(err),
            },
        };

        if let Some(target_version) = target_version
            && self.should_install_or_update(&target_version)
        {
            zed::set_language_server_installation_status(
                id,
                &zed::LanguageServerInstallationStatus::Downloading,
            );

            let result = zed::npm_install_package(PACKAGE_NAME, &target_version);
            if let Err(error) = result
                && (custom_version.is_some() || !self.binary_exists())
            {
                return Err(error);
            }
        }

        let binary_path = Self::get_native_binary_path()
            .map_err(|e| format!("Failed to locate native binary after installation: {e}"))?;

        self.cached_binary_path = Some(binary_path.to_string_lossy().to_string());
        self.cached_requested_version = Some(custom_version.map(ToString::to_string));

        Ok(())
    }

    fn binary_path(
        &mut self,
        id: &LanguageServerId,
        package_version: Option<&str>,
    ) -> Result<String> {
        let requested = package_version.map(ToString::to_string);

        // Return cached path if the requested version hasn't changed and the binary still exists.
        if self.cached_requested_version.as_ref() == Some(&requested)
            && let Some(cached_path) = self.cached_binary_path.as_ref()
            && fs::metadata(cached_path).is_ok_and(|stat| stat.is_file())
        {
            return Ok(cached_path.clone());
        }

        self.install_package(id, package_version)?;

        let binary_path = Self::get_native_binary_path()
            .map_err(|e| format!("Failed to locate native binary: {e}"))?;

        Ok(binary_path.to_string_lossy().to_string())
    }

    fn resolve_managed_binary(
        &mut self,
        id: &LanguageServerId,
        package_version: Option<&str>,
    ) -> Result<String> {
        let executable_path = self.binary_path(id, package_version)?;
        Ok(std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(executable_path)
            .to_string_lossy()
            .into_owned())
    }
}

impl zed::Extension for TsRsExtension {
    fn new() -> Self {
        Self {
            cached_binary_path: None,
            cached_requested_version: None,
        }
    }

    fn language_server_command(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<zed::Command> {
        let lsp_settings = LspSettings::for_worktree(language_server_id.as_ref(), worktree).ok();

        let settings = lsp_settings
            .as_ref()
            .and_then(|settings| settings.settings.as_ref())
            .map(TsRsSettings::from_lsp_settings)
            .unwrap_or_default();

        let binary = lsp_settings.and_then(|settings| settings.binary);

        let (command, args, mut env) = match binary {
            Some(binary) => {
                let command = match binary.path {
                    Some(path) => path,
                    None => self.resolve_managed_binary(
                        language_server_id,
                        settings.package_version.as_deref(),
                    )?,
                };
                let args = binary
                    .arguments
                    .unwrap_or_else(|| vec!["--lsp".into(), "--stdio".into()]);
                let env = binary
                    .env
                    .into_iter()
                    .flat_map(|env| env.into_iter())
                    .collect();
                (command, args, env)
            }
            None => {
                let command = self.resolve_managed_binary(
                    language_server_id,
                    settings.package_version.as_deref(),
                )?;
                (command, vec!["--lsp".into(), "--stdio".into()], Vec::new())
            }
        };

        apply_fast_env(&mut env, settings.fast);

        Ok(zed::Command { command, args, env })
    }

    fn language_server_initialization_options(
        &mut self,
        server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Option<Value>> {
        let user_options =
            LspSettings::for_worktree(server_id.as_ref(), worktree)?.initialization_options;
        Ok(Some(build_initialization_options(user_options)))
    }

    fn language_server_workspace_configuration(
        &mut self,
        server_id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Option<Value>> {
        let user_settings = LspSettings::for_worktree(server_id.as_ref(), worktree)?.settings;
        Ok(Some(build_workspace_configuration(user_settings)))
    }
}

zed::register_extension!(TsRsExtension);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_extension_settings() {
        let value = json!({
            "package_version": "7.1.0-rc.3",
            "fast": true
        });
        assert_eq!(
            TsRsSettings::from_lsp_settings(&value),
            TsRsSettings {
                package_version: Some("7.1.0-rc.3".to_string()),
                fast: Some(true),
            }
        );

        assert_eq!(
            TsRsSettings::from_lsp_settings(&json!({})),
            TsRsSettings::default()
        );
    }

    #[test]
    fn resolves_platform_packages() {
        assert_eq!(
            platform_packages_for(zed::Os::Mac, zed::Architecture::Aarch64).unwrap(),
            vec!["@tsrs/darwin-arm64"]
        );
        assert_eq!(
            platform_packages_for(zed::Os::Mac, zed::Architecture::X8664).unwrap(),
            vec!["@tsrs/darwin-x64"]
        );
        assert_eq!(
            platform_packages_for(zed::Os::Windows, zed::Architecture::X8664).unwrap(),
            vec!["@tsrs/win32-x64"]
        );
        assert_eq!(
            platform_packages_for(zed::Os::Windows, zed::Architecture::Aarch64).unwrap(),
            vec!["@tsrs/win32-arm64"]
        );
        assert_eq!(
            platform_packages_for(zed::Os::Linux, zed::Architecture::X8664).unwrap(),
            vec!["@tsrs/linux-x64-gnu", "@tsrs/linux-x64-musl"]
        );
        assert_eq!(
            platform_packages_for(zed::Os::Linux, zed::Architecture::Aarch64).unwrap(),
            vec!["@tsrs/linux-arm64-gnu", "@tsrs/linux-arm64-musl"]
        );
        assert!(platform_packages_for(zed::Os::Linux, zed::Architecture::X86).is_err());
    }

    #[test]
    fn resolves_binary_name_by_os() {
        assert_eq!(binary_name_for(zed::Os::Windows), "tsrs.exe");
        assert_eq!(binary_name_for(zed::Os::Mac), "tsrs");
        assert_eq!(binary_name_for(zed::Os::Linux), "tsrs");
    }

    #[test]
    fn finds_linux_musl_binary_when_gnu_is_absent() {
        let temp_root = std::env::temp_dir().join(format!("zed-tsrs-test-{}", std::process::id()));
        let musl_dir = temp_root.join("@tsrs/linux-x64-musl");
        fs::create_dir_all(&musl_dir).unwrap();
        let expected_bin = musl_dir.join("tsrs");
        fs::write(&expected_bin, b"binary").unwrap();

        let found =
            find_native_binary_in(&temp_root, zed::Os::Linux, zed::Architecture::X8664).unwrap();
        assert_eq!(found, expected_bin);

        let _ = fs::remove_dir_all(&temp_root);
    }

    #[test]
    fn applies_fast_env_without_overriding_explicit_env() {
        let mut env = Vec::new();
        apply_fast_env(&mut env, Some(true));
        assert_eq!(env, vec![("TSRS_FAST".to_string(), "1".to_string())]);

        let mut env = vec![("TSRS_FAST".to_string(), "0".to_string())];
        apply_fast_env(&mut env, Some(true));
        assert_eq!(env, vec![("TSRS_FAST".to_string(), "0".to_string())]);

        let mut env = Vec::new();
        apply_fast_env(&mut env, None);
        assert!(env.is_empty());
    }

    #[test]
    fn builds_initialization_options_with_overrides() {
        let opts = build_initialization_options(Some(json!({
            "logVerbosity": "verbose",
            "runExternalCode": true
        })));
        assert_eq!(
            opts["codeLensShowLocationsCommandName"],
            json!("editor.action.showReferences")
        );
        assert_eq!(opts["logVerbosity"], json!("verbose"));
        assert_eq!(opts["runExternalCode"], json!(true));
    }

    #[test]
    fn merges_workspace_configuration_and_strips_extension_keys() {
        let config = build_workspace_configuration(Some(json!({
            "package_version": "7.1.0-rc.3",
            "fast": true,
            "typescript": {
                "inlayHints": {
                    "parameterTypes": {
                        "enabled": false
                    }
                }
            }
        })));

        assert!(config.get("package_version").is_none());
        assert!(config.get("fast").is_none());
        assert_eq!(
            config["typescript"]["inlayHints"]["parameterTypes"]["enabled"],
            json!(false)
        );
        assert_eq!(
            config["typescript"]["inlayHints"]["variableTypes"]["enabled"],
            json!(true)
        );
        assert_eq!(
            config["javascript"]["inlayHints"]["parameterTypes"]["enabled"],
            json!(true)
        );
    }
}
