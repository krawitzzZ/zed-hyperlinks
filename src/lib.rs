use std::fs;

use zed_extension_api::{
    self as zed, settings::LspSettings, LanguageServerId, LanguageServerInstallationStatus, Result,
};

const SERVER_NAME: &str = "hyperlinks";
const SERVER_REPO: &str = "krawitzzZ/zed-hyperlinks-server";
const SERVER_ASSET: &str = "main.js";
const SERVER_DIR_PREFIX: &str = "hyperlinks-server-";

/// Pinned version of the language server.
///
/// Bump this (and cut a matching `v<version>` release with a `main.js` asset in
/// the server repo) to ship an updated server. On startup the extension
/// downloads and caches this version, replacing any previously cached one.
const SERVER_VERSION: &str = "0.0.2";

/// Name of the per-version cache directory for a given server version.
fn version_dir(version: &str) -> String {
    format!("{SERVER_DIR_PREFIX}{version}")
}

/// GitHub release tag corresponding to a given server version.
fn release_tag(version: &str) -> String {
    format!("v{version}")
}

/// Path to the cached server script within a version directory.
fn script_path(version_dir: &str, asset: &str) -> String {
    format!("{version_dir}/{asset}")
}

/// Whether `name` is a cached server-version directory other than the current one.
fn is_outdated_version_dir(name: &str, current_version_dir: &str) -> bool {
    name.starts_with(SERVER_DIR_PREFIX) && name != current_version_dir
}

/// Under WASI, `std::env::current_dir()` returns a path that always starts with
/// `/`. On Windows that yields an invalid path like `/C:/...`, so strip the
/// leading slash there. See zed-industries/zed#15004.
fn sanitize_windows_path(path: std::path::PathBuf) -> std::path::PathBuf {
    match zed::current_platform() {
        (zed::Os::Windows, _) => path
            .to_string_lossy()
            .trim_start_matches('/')
            .to_string()
            .into(),
        _ => path,
    }
}

struct Hyperlinks;

impl Hyperlinks {
    fn user_settings(&self, worktree: &zed::Worktree) -> Option<zed::serde_json::Value> {
        LspSettings::for_worktree(SERVER_NAME, worktree)
            .ok()
            .and_then(|lsp| lsp.settings)
    }

    /// Returns the path to the cached server script, downloading it from the
    /// pinned GitHub release if it is not already present.
    fn server_script_path(&self, language_server_id: &LanguageServerId) -> Result<String> {
        let version_dir = version_dir(SERVER_VERSION);
        let relative_script = script_path(&version_dir, SERVER_ASSET);

        let already_cached = fs::metadata(&relative_script).map_or(false, |stat| stat.is_file());
        if already_cached {
            log(&format!("found cached server at '{relative_script}'"));
        } else {
            log(&format!(
                "server not cached; downloading release '{}' from {SERVER_REPO}",
                release_tag(SERVER_VERSION)
            ));
            zed::set_language_server_installation_status(
                language_server_id,
                &LanguageServerInstallationStatus::Downloading,
            );

            if let Err(err) = download_server(&version_dir, &relative_script) {
                log(&format!("ERROR downloading server: {err}"));
                zed::set_language_server_installation_status(
                    language_server_id,
                    &LanguageServerInstallationStatus::Failed(err.clone()),
                );
                return Err(err);
            }

            remove_outdated_versions(&version_dir);
            zed::set_language_server_installation_status(
                language_server_id,
                &LanguageServerInstallationStatus::None,
            );
            log(&format!("downloaded server to '{relative_script}'"));
        }

        // Zed launches the language server with the *project* directory as its
        // working directory, not the extension's. A relative path would be
        // resolved by Node against the wrong directory, so build an absolute
        // path rooted at the extension's working directory.
        let current_dir = std::env::current_dir()
            .map_err(|err| format!("failed to resolve extension working directory: {err}"))?;
        let absolute_script = sanitize_windows_path(current_dir.join(&relative_script))
            .to_string_lossy()
            .into_owned();

        if !fs::metadata(&relative_script).map_or(false, |stat| stat.is_file()) {
            return Err(format!(
                "language server script missing at '{relative_script}' \
                 (resolved to '{absolute_script}')"
            ));
        }

        log(&format!("launching server: '{absolute_script}'"));
        Ok(absolute_script)
    }
}

/// Writes a diagnostic line to stderr, which Zed forwards to its process output.
/// View these by launching Zed from a terminal with `zed --foreground`.
fn log(message: &str) {
    eprintln!("[hyperlinks-lsp] {message}");
}

/// Downloads the pinned `main.js` release asset into `version_dir`.
fn download_server(version_dir: &str, script_path: &str) -> Result<()> {
    let tag = release_tag(SERVER_VERSION);

    log(&format!("fetching release '{tag}' from {SERVER_REPO}"));
    let release = zed::github_release_by_tag_name(SERVER_REPO, &tag)
        .map_err(|err| format!("failed to find release '{tag}' in {SERVER_REPO}: {err}"))?;

    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name == SERVER_ASSET)
        .ok_or_else(|| format!("release '{tag}' has no '{SERVER_ASSET}' asset"))?;

    let _ = fs::create_dir_all(version_dir);

    log(&format!(
        "downloading '{}' -> '{script_path}'",
        asset.download_url
    ));
    zed::download_file(
        &asset.download_url,
        script_path,
        zed::DownloadedFileType::Uncompressed,
    )
    .map_err(|err| {
        format!(
            "failed to download '{SERVER_ASSET}' from {}: {err}",
            asset.download_url
        )
    })?;

    if !fs::metadata(script_path).map_or(false, |stat| stat.is_file()) {
        return Err(format!(
            "language server missing at '{script_path}' after download"
        ));
    }

    Ok(())
}

/// Best-effort removal of previously cached server versions.
fn remove_outdated_versions(current_version_dir: &str) {
    let Ok(entries) = fs::read_dir(".") else {
        return;
    };

    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if is_outdated_version_dir(&name, current_version_dir) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

impl zed::Extension for Hyperlinks {
    fn new() -> Self {
        Hyperlinks
    }

    fn language_server_command(
        &mut self,
        language_server_id: &LanguageServerId,
        _worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        let script_path = self.server_script_path(language_server_id)?;
        Ok(zed::Command {
            command: zed::node_binary_path()?,
            args: vec![script_path],
            env: Vec::new(),
        })
    }

    fn language_server_initialization_options(
        &mut self,
        _language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<Option<zed::serde_json::Value>> {
        Ok(self.user_settings(worktree))
    }

    fn language_server_workspace_configuration(
        &mut self,
        _language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<Option<zed::serde_json::Value>> {
        Ok(self.user_settings(worktree))
    }
}

zed::register_extension!(Hyperlinks);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_dir_is_prefixed() {
        assert_eq!(version_dir("0.0.1"), "hyperlinks-server-0.0.1");
        assert_eq!(version_dir("1.2.3"), "hyperlinks-server-1.2.3");
    }

    #[test]
    fn release_tag_is_v_prefixed() {
        assert_eq!(release_tag("0.0.1"), "v0.0.1");
        assert_eq!(release_tag("10.0.0"), "v10.0.0");
    }

    #[test]
    fn script_path_joins_dir_and_asset() {
        assert_eq!(
            script_path("hyperlinks-server-0.0.1", "main.js"),
            "hyperlinks-server-0.0.1/main.js"
        );
    }

    #[test]
    fn outdated_dirs_are_detected() {
        let current = version_dir("0.0.2");
        assert!(is_outdated_version_dir("hyperlinks-server-0.0.1", &current));
        assert!(is_outdated_version_dir("hyperlinks-server-0.9.9", &current));
    }

    #[test]
    fn current_and_unrelated_dirs_are_not_outdated() {
        let current = version_dir("0.0.2");
        assert!(!is_outdated_version_dir(
            "hyperlinks-server-0.0.2",
            &current
        ));
        assert!(!is_outdated_version_dir("target", &current));
        assert!(!is_outdated_version_dir(".git", &current));
        assert!(!is_outdated_version_dir("hyperlinks-other", &current));
    }

    #[test]
    fn pinned_constants_compose_consistently() {
        let dir = version_dir(SERVER_VERSION);
        assert_eq!(
            script_path(&dir, SERVER_ASSET),
            format!("{SERVER_DIR_PREFIX}{SERVER_VERSION}/{SERVER_ASSET}")
        );
        assert_eq!(release_tag(SERVER_VERSION), format!("v{SERVER_VERSION}"));
        assert!(!is_outdated_version_dir(&dir, &dir));
    }
}
