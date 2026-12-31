//! A host-selected asset directory; untrusted module URIs stay within it.

use std::{
    io::Read,
    path::{Component, Path, PathBuf},
};

use nsh_engine::Assets as _;

const MAX_ASSET: u64 = 64 << 20;

/// The engine's assets, with the streaming reads the video player and web
/// views take large files with.
pub(crate) trait StreamAssets: nsh_engine::Assets {
    /// The file behind `uri` when it is one on disk, opened.
    fn open_file(&self, _uri: &str) -> Option<Result<std::fs::File, String>> {
        None
    }

    /// A reader of `uri`'s bytes.
    fn reader(&self, uri: &str) -> Result<Box<dyn Read>, String> {
        self.read(uri)
            .map(|bytes| Box::new(std::io::Cursor::new(bytes)) as Box<dyn Read>)
    }

    /// Updates runtime-installed extension asset directories (`Extensions.install`).
    fn set_installed_extension_assets(&self, _dirs: &[PathBuf]) {}
}

/// Whether `bytes` are QuickJS bytecode (NSH's compiled bundles) rather than
/// source: bytecode starts with its format's version byte, which
/// `nsh_engine::BYTECODE_VERSION` names (`…/bc<N>/…`); source text never
/// starts with a control character.
pub(crate) fn is_bytecode(bytes: &[u8]) -> bool {
    #[cfg(feature = "js")]
    {
        let version = nsh_engine::BYTECODE_VERSION
            .split('/')
            .find_map(|part| part.strip_prefix("bc")?.parse::<u8>().ok());
        version.is_some_and(|version| bytes.first() == Some(&version))
    }
    #[cfg(not(feature = "js"))]
    {
        let _ = bytes;
        false
    }
}

fn is_extension_asset_uri(uri: &str) -> bool {
    uri.starts_with("asset:/ext/")
}

pub(crate) struct HostAssets {
    host: std::sync::Arc<crate::app::session::Services>,
    directory: Option<AssetDirectory>,
    extension_dirs: Vec<AssetDirectory>,
    installed_extension_dirs: std::sync::RwLock<Vec<AssetDirectory>>,
    fallback_to_host: bool,
}

impl HostAssets {
    pub(crate) fn new(
        host: std::sync::Arc<crate::app::session::Services>,
        directory: Option<AssetDirectory>,
    ) -> Self {
        let fallback_to_host = directory.is_none();
        Self {
            host,
            directory,
            extension_dirs: Vec::new(),
            installed_extension_dirs: std::sync::RwLock::new(Vec::new()),
            fallback_to_host,
        }
    }

    #[cfg(feature = "js")]
    pub(crate) fn for_bundle(
        host: std::sync::Arc<crate::app::session::Services>,
        package_directory: Option<AssetDirectory>,
        extension_dirs: Vec<AssetDirectory>,
    ) -> Self {
        let fallback_to_host = package_directory.is_none();
        Self {
            host,
            directory: package_directory,
            extension_dirs,
            installed_extension_dirs: std::sync::RwLock::new(Vec::new()),
            fallback_to_host,
        }
    }

    fn resolve_extension_file(&self, uri: &str) -> Option<std::fs::File> {
        if !is_extension_asset_uri(uri) {
            return None;
        }
        {
            let installed = self
                .installed_extension_dirs
                .read()
                .unwrap_or_else(|e| e.into_inner());
            for ext_dir in installed.iter() {
                if let Ok(path) = ext_dir.resolve(uri)
                    && let Ok(file) = std::fs::File::open(path)
                {
                    return Some(file);
                }
            }
        }
        for ext_dir in &self.extension_dirs {
            if let Ok(path) = ext_dir.resolve(uri)
                && let Ok(file) = std::fs::File::open(path)
            {
                return Some(file);
            }
        }
        None
    }

    fn read_extension_bytes(&self, uri: &str) -> Option<Vec<u8>> {
        if !is_extension_asset_uri(uri) {
            return None;
        }
        {
            let installed = self
                .installed_extension_dirs
                .read()
                .unwrap_or_else(|e| e.into_inner());
            for ext_dir in installed.iter() {
                if let Ok(bytes) = ext_dir.read(uri) {
                    return Some(bytes);
                }
            }
        }
        for ext_dir in &self.extension_dirs {
            if let Ok(bytes) = ext_dir.read(uri) {
                return Some(bytes);
            }
        }
        None
    }
}

impl StreamAssets for HostAssets {
    fn open_file(&self, uri: &str) -> Option<Result<std::fs::File, String>> {
        let has_installed = !self
            .installed_extension_dirs
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty();
        if self.directory.is_none() && self.extension_dirs.is_empty() && !has_installed {
            return None;
        }
        if let Err(err) = self.host.check() {
            return Some(Err(err.to_string()));
        }
        if let Some(file) = self.resolve_extension_file(uri) {
            return Some(Ok(file));
        }
        if let Some(directory) = &self.directory {
            match directory.resolve(uri) {
                Ok(path) => return Some(std::fs::File::open(path).map_err(|e| e.to_string())),
                Err(err) if !self.fallback_to_host => return Some(Err(err)),
                Err(_) => {}
            }
        }
        None
    }
    fn reader(&self, uri: &str) -> Result<Box<dyn Read>, String> {
        if let Some(file) = self.open_file(uri) {
            return file.map(|file| Box::new(file) as Box<dyn Read>);
        }
        if !self.fallback_to_host {
            return Err(format!("asset not found: {uri}"));
        }
        let name = uri
            .strip_prefix("asset:/")
            .ok_or("expected an asset:/ URI")?;
        self.host
            .resource_reader(&format!("assets/{name}"))
            .map_err(|e| e.to_string())
    }
    fn set_installed_extension_assets(&self, dirs: &[PathBuf]) {
        let next: Vec<AssetDirectory> = dirs
            .iter()
            .filter_map(|path| match AssetDirectory::from_path(path) {
                Ok(dir) => Some(dir),
                Err(err) => {
                    log::warn!(
                        "OHOS installed extension assets unusable at {}: {err}",
                        path.display()
                    );
                    None
                }
            })
            .collect();
        *self
            .installed_extension_dirs
            .write()
            .unwrap_or_else(|e| e.into_inner()) = next;
    }
}

impl nsh_engine::Assets for HostAssets {
    fn read(&self, uri: &str) -> Result<Vec<u8>, String> {
        self.host.check().map_err(|error| error.to_string())?;
        if let Some(bytes) = self.read_extension_bytes(uri) {
            return Ok(bytes);
        }
        if let Some(directory) = &self.directory {
            match directory.read(uri) {
                Ok(bytes) => return Ok(bytes),
                Err(err) if !self.fallback_to_host => return Err(err),
                Err(_) => {}
            }
        }
        if !self.fallback_to_host {
            return Err(format!("asset not found: {uri}"));
        }
        let name = uri
            .strip_prefix("asset:/")
            .ok_or("expected an asset:/ URI")?;
        crate::app::session::resource_name(name).map_err(|error| error.to_string())?;
        self.host
            .resource(&format!("assets/{name}"))
            .map_err(|error| error.to_string())
    }
}

#[derive(Clone)]
pub(crate) struct AssetDirectory(PathBuf);

impl AssetDirectory {
    pub(crate) fn new(path: &str) -> Result<Self, String> {
        Self::from_path(Path::new(path))
    }
    pub(crate) fn from_path(path: &Path) -> Result<Self, String> {
        let path = path.canonicalize().map_err(|e| e.to_string())?;
        if !path.is_dir() {
            return Err("assetDirectory must name a directory".into());
        }
        Ok(Self(path))
    }
    pub(crate) fn resolve(&self, uri: &str) -> Result<PathBuf, String> {
        let relative = Path::new(
            uri.strip_prefix("asset:/")
                .ok_or("expected an asset:/ URI")?,
        );
        if relative
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
            || relative.as_os_str().is_empty()
        {
            return Err("invalid asset path".into());
        }
        let path = self
            .0
            .join(relative)
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !path.starts_with(&self.0) {
            return Err("asset escapes its directory".into());
        }
        Ok(path)
    }
}

impl StreamAssets for AssetDirectory {
    fn open_file(&self, uri: &str) -> Option<Result<std::fs::File, String>> {
        Some(
            self.resolve(uri)
                .and_then(|path| std::fs::File::open(path).map_err(|e| e.to_string())),
        )
    }
}

impl nsh_engine::Assets for AssetDirectory {
    fn read(&self, uri: &str) -> Result<Vec<u8>, String> {
        let file = std::fs::File::open(self.resolve(uri)?).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        file.take(MAX_ASSET + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_ASSET {
            return Err("asset exceeds 64 MiB".into());
        }
        Ok(bytes)
    }
}
