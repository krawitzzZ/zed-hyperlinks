use std::fs;

use zed_extension_api::{
    self as zed, settings::LspSettings, LanguageServerId, LanguageServerInstallationStatus, Result,
};

const SERVER_NAME: &str = "hyperlinks";
const SERVER_REPO: &str = "krawitzzZ/zed-hyperlinks-server";
const SERVER_ASSET: &str = "main.js";

/// Pinned version of the language server.
///
/// Bump this (and cut a matching `v<version>` release with a `main.js` asset in
/// the server repo) to ship an updated server. On startup the extension
/// downloads and caches this version, replacing any previously cached one.
const SERVER_VERSION: &str = "0.0.1";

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
        let version_dir = format!("hyperlinks-server-{SERVER_VERSION}");
        let script_path = format!("{version_dir}/{SERVER_ASSET}");

        let already_cached = fs::metadata(&script_path).map_or(false, |stat| stat.is_file());
        if already_cached {
            return Ok(script_path);
        }

        zed::set_language_server_installation_status(
            language_server_id,
            &LanguageServerInstallationStatus::Downloading,
        );

        if let Err(err) = download_server(&version_dir, &script_path) {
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

        Ok(script_path)
    }
}

/// Downloads the pinned `main.js` release asset into `version_dir`.
fn download_server(version_dir: &str, script_path: &str) -> Result<()> {
    let tag = format!("v{SERVER_VERSION}");

    let release = zed::github_release_by_tag_name(SERVER_REPO, &tag)
        .map_err(|err| format!("failed to find release '{tag}' in {SERVER_REPO}: {err}"))?;

    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name == SERVER_ASSET)
        .ok_or_else(|| format!("release '{tag}' has no '{SERVER_ASSET}' asset"))?;

    let _ = fs::create_dir_all(version_dir);

    zed::download_file(
        &asset.download_url,
        script_path,
        zed::DownloadedFileType::Uncompressed,
    )
    .map_err(|err| format!("failed to download '{SERVER_ASSET}' from {}: {err}", asset.download_url))?;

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
        if name.starts_with("hyperlinks-server-") && name != current_version_dir {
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
