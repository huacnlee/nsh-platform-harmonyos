//! Split modules and companion policy are scoped to the accepted HAP entry's directory.
//! Preloading is bounded and shared by source and trusted bytecode entries.
use std::sync::{Arc, Weak};

use nsh_engine::Bundle;

mod preload;

use preload::{preload_entry, valid_chunk_name};

use crate::{
    app::{
        runtime::{Dispatcher, Message},
        session::Services,
    },
    services::executor::Executor,
};
pub(crate) struct ResourceChunks {
    host: Arc<Services>,
    prefix: String,
    entry_file: String,
}
impl ResourceChunks {
    pub(crate) fn new(host: Arc<Services>, entry: &str) -> Arc<Self> {
        let (prefix, entry_file) = entry.rsplit_once('/').map_or_else(
            || (String::new(), entry.to_owned()),
            |(p, f)| (format!("{p}/"), f.to_owned()),
        );
        Arc::new(Self {
            host,
            prefix,
            entry_file,
        })
    }
    pub(crate) fn read_chunk(&self, id: &str) -> Result<nsh_engine::Chunk, String> {
        if !valid_chunk_name(id) {
            return Err("expected a chunk file name".into());
        }
        let name = format!("{}{id}", self.prefix);
        let bytes = self.host.resource(&name).map_err(|e| e.to_string())?;
        let code = String::from_utf8(bytes).map_err(|_| "chunk source must be UTF-8")?;
        let mut chunk = nsh_engine::Chunk::source(id.to_owned(), code);
        if let Ok(bytes) = self.host.resource(&format!("{name}.map"))
            && let Ok(map) = String::from_utf8(bytes)
            && !map.is_empty()
        {
            chunk.source_map = Some(map.into());
        }
        Ok(chunk)
    }
    pub(crate) fn preload(&self, bundle: &mut Bundle) -> Result<(), String> {
        preload_entry(bundle, &self.entry_file, |name| {
            self.host
                .resource(&format!("{}{name}", self.prefix))
                .map_err(|e| e.to_string())
        })
    }
    pub(crate) fn read_optional(&self, name: &str) -> Option<Vec<u8>> {
        self.host.resource(&format!("{}{name}", self.prefix)).ok()
    }
    pub(crate) fn load(self: &Arc<Self>, id: &str, route: Weak<Dispatcher>) -> bool {
        let id = id.to_owned();
        let loader = self.clone();
        let permit = match self.host.reserve_load() {
            Ok(p) => p,
            Err(e) => {
                if let Some(route) = route.upgrade() {
                    route.send(Message::Chunk(Err((id, e.to_string()))));
                }
                return true;
            }
        };
        let failed_route = route.clone();
        let failed_id = id.clone();
        let result = Executor::assets().and_then(|pool| {
            pool.submit(move || {
                let _permit = permit;
                let result = loader.read_chunk(&id);
                if let Some(route) = route.upgrade() {
                    route.send(Message::Chunk(result.map_err(|e| (id, e))));
                }
            })
        });
        if let Err(error) = result
            && let Some(route) = failed_route.upgrade()
        {
            route.send(Message::Chunk(Err((failed_id, error.to_string()))));
        }
        true
    }
    /// Loads a dynamic `import()` chunk directly to `EngineControl` before a
    /// UI-thread `Dispatcher` is attached (during preboot).
    pub(crate) fn load_to_control(
        self: &Arc<Self>,
        id: &str,
        control: nsh_engine::EngineControl,
    ) -> bool {
        let id = id.to_owned();
        let loader = self.clone();
        let permit = match self.host.reserve_load() {
            Ok(p) => p,
            Err(e) => {
                control.chunk_failed(id, e.to_string());
                return true;
            }
        };
        let failed_id = id.clone();
        let failed_control = control.clone();
        let result = Executor::assets().and_then(|pool| {
            pool.submit(move || {
                let _permit = permit;
                match loader.read_chunk(&id) {
                    Ok(chunk) => control.chunk_loaded(chunk),
                    Err(error) => control.chunk_failed(id, error),
                }
            })
        });
        if let Err(error) = result {
            failed_control.chunk_failed(failed_id, error.to_string());
        }
        true
    }
}

/// Result of loading a HAP rawfile bundle and resolving any active OTA package
/// and installed/shipped extensions.
pub(crate) struct LoadedResourceBundle {
    pub(crate) bundle: Bundle,
    pub(crate) assets: Option<Arc<dyn crate::services::assets::StreamAssets>>,
    pub(crate) is_package: bool,
}

#[cfg(feature = "js")]
fn extract_shipped_extensions(
    host: &Services,
    chunks: &ResourceChunks,
) -> Option<std::path::PathBuf> {
    let raw_dir = format!("{}assets/extensions", chunks.prefix);
    let entries: Vec<String> = host
        .list_raw_dir(&raw_dir)
        .into_iter()
        .filter(|path| path.ends_with(".nshpkg"))
        .collect();
    if entries.is_empty() {
        return None;
    }
    let stage = host.cache_directory().join("shipped-extensions");
    if let Err(err) = std::fs::create_dir_all(&stage) {
        log::warn!("OHOS shipped extensions: cannot create staging dir: {err}");
        return None;
    }
    let mut keep = std::collections::HashSet::new();
    for raw_path in entries {
        let Some(file_name) = raw_path.rsplit('/').next() else {
            continue;
        };
        if file_name.is_empty() || file_name.contains('\0') || file_name.contains('\\') {
            continue;
        }
        match host.resource(&raw_path) {
            Ok(bytes) => {
                let dest = stage.join(file_name);
                if let Err(err) = std::fs::write(&dest, &bytes) {
                    log::warn!("OHOS shipped extensions: cannot stage {file_name}: {err}");
                } else {
                    keep.insert(file_name.to_owned());
                }
            }
            Err(err) => {
                log::warn!("OHOS shipped extensions: cannot read {raw_path}: {err}");
            }
        }
    }
    if let Ok(existing) = std::fs::read_dir(&stage) {
        for entry in existing.flatten() {
            if let Some(name) = entry.file_name().to_str()
                && !keep.contains(name)
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    (!keep.is_empty()).then_some(stage)
}

#[cfg(feature = "js")]
fn extension_asset_dirs(bundle: &Bundle) -> Vec<crate::services::assets::AssetDirectory> {
    bundle
        .extensions
        .iter()
        .filter_map(|ext| ext.assets.as_deref())
        .filter_map(
            |path| match crate::services::assets::AssetDirectory::from_path(path) {
                Ok(dir) => Some(dir),
                Err(err) => {
                    log::warn!(
                        "OHOS extension assets unusable at {}: {err}",
                        path.display()
                    );
                    None
                }
            },
        )
        .collect()
}

/// Reads a HAP rawfile entry (`bundle.nshc` or `bundle.js`), preloads its
/// companion `app.json`, `capabilities.json` and static chunks, and resolves
/// any newer signed package accepted by `nsh/updater`.
pub(crate) fn load_resource_bundle(
    host: &Arc<Services>,
    chunks: &Arc<ResourceChunks>,
    name: &str,
    granted: Option<nsh_engine::Capabilities>,
    has_custom_assets: bool,
    is_live: impl Fn() -> bool,
) -> napi_ohos::Result<LoadedResourceBundle> {
    let cancelled = || napi_ohos::Error::from_reason("surface load was cancelled");
    if !is_live() {
        return Err(cancelled());
    }
    let bytes = host.resource(name)?;
    if !is_live() {
        return Err(cancelled());
    }
    let mut bundle = if crate::services::assets::is_bytecode(&bytes) {
        // SAFETY: HAP raw resources are supplied by the embedding host,
        // with the same trusted-bytecode contract as its executable code.
        unsafe { Bundle::bytecode(bytes) }
    } else {
        Bundle::source(
            String::from_utf8(bytes)
                .map_err(|_| napi_ohos::Error::from_reason("source resource must be UTF-8"))?,
        )
    };
    chunks
        .preload(&mut bundle)
        .map_err(napi_ohos::Error::from_reason)?;
    bundle.policy.granted = granted;
    let updater = chunks.read_optional("assets/nsh-updater.json");
    #[cfg(feature = "js")]
    {
        let profile = nsh_engine::host_profile(&crate::ui_sets());
        let package = if !has_custom_assets {
            nsh_engine::updates::package_to_run(
                &mut bundle,
                updater,
                Some(&host.data_directory()),
                &profile,
            )
        } else {
            // External asset directories never inherit the installed app's updater config (#8372).
            bundle.updater_config = Some(Default::default());
            None
        };
        let shipped = (!has_custom_assets)
            .then(|| extract_shipped_extensions(host, chunks))
            .flatten();
        if let Some(mut run) = package {
            match crate::services::assets::AssetDirectory::from_path(&run.assets) {
                Ok(dir) => {
                    nsh_engine::updates::extensions_to_run(
                        &mut run.bundle,
                        shipped.as_deref(),
                        Some(&host.data_directory()),
                        &profile,
                    );
                    let ext_dirs = extension_asset_dirs(&run.bundle);
                    let assets: Arc<dyn crate::services::assets::StreamAssets> =
                        Arc::new(crate::services::assets::HostAssets::for_bundle(
                            host.clone(),
                            Some(dir),
                            ext_dirs,
                        ));
                    return Ok(LoadedResourceBundle {
                        bundle: run.bundle,
                        assets: Some(assets),
                        is_package: true,
                    });
                }
                Err(err) => {
                    log::warn!("cannot set the package's assets, running the app's own: {err}");
                }
            }
        }
        if !has_custom_assets {
            nsh_engine::updates::extensions_to_run(
                &mut bundle,
                shipped.as_deref(),
                Some(&host.data_directory()),
                &profile,
            );
            let ext_dirs = extension_asset_dirs(&bundle);
            let assets: Arc<dyn crate::services::assets::StreamAssets> = Arc::new(
                crate::services::assets::HostAssets::for_bundle(host.clone(), None, ext_dirs),
            );
            return Ok(LoadedResourceBundle {
                bundle,
                assets: Some(assets),
                is_package: false,
            });
        }
    }
    #[cfg(not(feature = "js"))]
    {
        let _ = host;
        bundle.updater_config = if has_custom_assets {
            Some(Default::default())
        } else {
            updater.map(Arc::from)
        };
    }
    Ok(LoadedResourceBundle {
        bundle,
        assets: None,
        is_package: false,
    })
}
