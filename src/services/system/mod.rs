//! System UI requests are scoped to an engine generation. ArkTS owns their
//! controllers on the window thread; late completions hold only weak routes.
//! Pure request/payload/picker helpers live in [`core`].

mod core;

use std::collections::BTreeMap;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, AtomicU32, Ordering},
};

use nsh_core::{Command, EventKind, EventPayload, PayloadValue};

#[allow(unused_imports)]
pub(crate) use self::core::{
    MAX_NOTIFICATION_ICON_DIM, OPEN_PATH_SNIFF_BYTES, PickedHandle, downscale_rgba_premul,
    format_ohos_open_filters, format_ohos_save_choices, is_utf8_text, open_path_mime_candidates,
    parse_file_request_paths, prepare_notification_actions, rewind_picked_file,
    validate_existing_file_request_path,
};
use self::core::{Request, insert_request};
use crate::app::{
    runtime::{Dispatcher, Message},
    session::{HostCommand, Services},
};

#[cfg_attr(not(feature = "clipboard"), allow(dead_code))]
pub(crate) use self::core::PasteTarget;

struct PendingNotificationIcon {
    route: Weak<Dispatcher>,
    request_id: u32,
    notification: nsh_core::notifications::Notification,
    cancelled: Arc<AtomicBool>,
}

#[derive(Default)]
struct NotificationIconState {
    waiting: nsh_core::notifications::WaitingIcons,
    pending: BTreeMap<u64, PendingNotificationIcon>,
}

fn cancel_notification_icon_locked(
    icons: &mut NotificationIconState,
    id: &str,
) -> Vec<(Weak<Dispatcher>, u32)> {
    icons.waiting.forget(id);
    let keys: Vec<u64> = icons
        .pending
        .iter()
        .filter_map(|(&k, entry)| (entry.notification.id == id).then_some(k))
        .collect();
    let mut cancelled = Vec::with_capacity(keys.len());
    for k in keys {
        if let Some(entry) = icons.pending.remove(&k) {
            entry.cancelled.store(true, Ordering::Release);
            cancelled.push((entry.route, entry.request_id));
        }
    }
    cancelled
}

fn clear_notification_icons_locked(
    icons: &mut NotificationIconState,
) -> Vec<(Weak<Dispatcher>, u32)> {
    icons.waiting.clear();
    let pending = std::mem::take(&mut icons.pending);
    pending
        .into_values()
        .map(|entry| {
            entry.cancelled.store(true, Ordering::Release);
            (entry.route, entry.request_id)
        })
        .collect()
}

#[derive(Default)]
pub(crate) struct System {
    next: AtomicU32,
    requests: Mutex<BTreeMap<u32, Request<Dispatcher>>>,
    notification_icons: Mutex<NotificationIconState>,
    clipboard: crate::services::clipboard::Clipboard,
}

impl System {
    /// Writes plain text (and optional HTML) to the system clipboard on the serialized worker
    /// without emitting a `ClipboardWrite` receipt to core.
    pub(crate) fn copy_clipboard(
        &self,
        text: String,
        html: Option<String>,
        #[cfg(feature = "dev")] test_clipboard: Option<
            &std::sync::Arc<dyn nsh_core::clipboard::ClipboardBackend>,
        >,
    ) -> napi_ohos::Result<()> {
        #[cfg(feature = "dev")]
        if let Some(cb) = test_clipboard {
            let mut item = nsh_core::element::ClipboardItem::default();
            item.text = text;
            item.html = html;
            cb.set_item(Some(item));
            return Ok(());
        }
        self.clipboard.copy_text(text, html)
    }

    pub(crate) fn command(
        &self,
        host: &std::sync::Arc<Services>,
        route: Weak<Dispatcher>,
        images: &Arc<crate::media::image::Loader>,
        command: Command,
        #[cfg(feature = "dev")] test_clipboard: Option<
            &std::sync::Arc<dyn nsh_core::clipboard::ClipboardBackend>,
        >,
    ) -> napi_ohos::Result<()> {
        use nsh_core::notifications::NotificationCommand as N;
        #[cfg(feature = "dev")]
        if let Some(cb) = test_clipboard {
            match command {
                Command::SetClipboardItem(item) => {
                    cb.set_item(Some(item));
                    send_test_clipboard_written(route, true);
                    return Ok(());
                }
                Command::SetClipboard(text) => {
                    cb.set_text(Some(text));
                    send_test_clipboard_written(route, true);
                    return Ok(());
                }
                Command::SetClipboardImage(uri) => {
                    if let Some((_, bytes)) = nsh_core::platform::clipboard::decode_data_uri(&uri)
                        && let Some(img) = nsh_core::platform::clipboard::Image::sniff(&bytes)
                    {
                        cb.set_image(nsh_core::element::ClipboardImage {
                            url: uri,
                            size: nsh_core::geometry::Size::new(
                                nsh_core::geometry::DevicePixels(img.width as i32),
                                nsh_core::geometry::DevicePixels(img.height as i32),
                            ),
                        });
                    }
                    return Ok(());
                }
                Command::ReadClipboard { id, has_only } => {
                    let item = cb.item();
                    let has = item.is_some();
                    let mut fields = vec![
                        ("id", PayloadValue::Number(f64::from(id))),
                        ("has", PayloadValue::Bool(has)),
                    ];
                    if !has_only && let Some(item) = item {
                        fields.push(("text", PayloadValue::Str(item.text)));
                    }
                    send_test_clipboard_event(route, EventPayload::Map(fields));
                    return Ok(());
                }
                Command::ReadClipboardImage { id, has_only } => {
                    let payload = match cb.image() {
                        Some(_) if has_only => {
                            nsh_core::platform::clipboard::image_answer(id, true, None)
                        }
                        Some(image) => {
                            let bytes = nsh_core::platform::clipboard::decode_data_uri(&image.url)
                                .map(|(_, b)| b);
                            match bytes
                                .as_deref()
                                .and_then(nsh_core::platform::clipboard::Image::sniff)
                            {
                                Some(img) => {
                                    nsh_core::platform::clipboard::image_answer(id, true, Some(img))
                                }
                                None => EventPayload::Map(vec![
                                    ("id", PayloadValue::Number(f64::from(id))),
                                    ("has", PayloadValue::Bool(true)),
                                    ("uri", PayloadValue::Str(image.url)),
                                    ("width", PayloadValue::Number(f64::from(image.size.width.0))),
                                    (
                                        "height",
                                        PayloadValue::Number(f64::from(image.size.height.0)),
                                    ),
                                ]),
                            }
                        }
                        None => nsh_core::platform::clipboard::image_answer(id, false, None),
                    };
                    send_test_clipboard_event(route, payload);
                    return Ok(());
                }
                Command::ReadClipboardFiles { id } => {
                    send_test_clipboard_event(
                        route,
                        nsh_core::platform::clipboard::files_answer(id, &[]),
                    );
                    return Ok(());
                }
                _ => {}
            }
        }
        match command {
            Command::SetClipboardItem(item) => {
                return self.clipboard.write_text(route, item.text, item.html);
            }
            Command::SetClipboard(text) => {
                return self.clipboard.write_text(route, text, None);
            }
            Command::SetClipboardImage(uri) => {
                return self.clipboard.write_image(uri);
            }
            Command::ReadClipboard { id, has_only } => {
                return self.clipboard.read_text(host.clone(), route, id, has_only);
            }
            Command::ReadClipboardImage { id, has_only } => {
                return self.clipboard.read_image(host.clone(), route, id, has_only);
            }
            Command::ReadClipboardFiles { id } => {
                return self.clipboard.read_files(host.clone(), route, id);
            }
            _ => {}
        }
        let (kind, id, stream, data) = match command {
            Command::Notification(command) => {
                let (id, stream, data) = match command {
                    N::Permission { id, ask } => (
                        id,
                        false,
                        SystemCommand {
                            op: "notification-permission".into(),
                            ask: Some(ask),
                            ..Default::default()
                        },
                    ),
                    N::Show { id, notification } => {
                        if let Some(source) = notification.icon.clone() {
                            let (load_id, superseded) = {
                                let mut icons = self.notification_icons.lock().unwrap();
                                let load_id = icons.waiting.wait(&notification.id);
                                let old_keys: Vec<u64> = icons
                                    .pending
                                    .iter()
                                    .filter_map(|(&k, entry)| {
                                        (entry.notification.id == notification.id).then_some(k)
                                    })
                                    .collect();
                                let mut superseded = Vec::with_capacity(old_keys.len());
                                for k in old_keys {
                                    if let Some(old) = icons.pending.remove(&k) {
                                        old.cancelled.store(true, Ordering::Release);
                                        superseded.push((old.route, old.request_id));
                                    }
                                }
                                icons.pending.insert(
                                    load_id,
                                    PendingNotificationIcon {
                                        route: route.clone(),
                                        request_id: id,
                                        notification,
                                        cancelled: Arc::new(AtomicBool::new(false)),
                                    },
                                );
                                (load_id, superseded)
                            };
                            for (old_route, old_id) in superseded {
                                send_notification_shown(&old_route, old_id, true);
                            }
                            let cancel = images.load(
                                crate::media::image::Target::NotificationIcon { load_id },
                                source.uri.to_string(),
                                source.data,
                            );
                            if let Some(entry) = self
                                .notification_icons
                                .lock()
                                .unwrap()
                                .pending
                                .get_mut(&load_id)
                            {
                                entry.cancelled = cancel;
                            }
                            return Ok(());
                        }
                        let (superseded, submit_result) = {
                            let mut icons = self.notification_icons.lock().unwrap();
                            let superseded =
                                cancel_notification_icon_locked(&mut icons, &notification.id);
                            let res =
                                self.submit_notification_show(host, route, id, notification, None);
                            (superseded, res)
                        };
                        for (old_route, old_id) in superseded {
                            send_notification_shown(&old_route, old_id, true);
                        }
                        return submit_result;
                    }
                    N::Close(name) => {
                        let (superseded, submit_result) = {
                            let mut icons = self.notification_icons.lock().unwrap();
                            let superseded = cancel_notification_icon_locked(&mut icons, &name);
                            let res = self.submit(
                                host,
                                Request {
                                    route,
                                    kind: EventKind::Notification,
                                    id: 0,
                                    stream: false,
                                    answer: false,
                                    paste: None,
                                },
                                SystemCommand {
                                    op: "notification-close".into(),
                                    name: Some(name),
                                    ..Default::default()
                                },
                            );
                            (superseded, res)
                        };
                        for (old_route, old_id) in superseded {
                            send_notification_shown(&old_route, old_id, true);
                        }
                        return submit_result;
                    }
                    N::CloseAll => {
                        let (superseded, submit_result) = {
                            let mut icons = self.notification_icons.lock().unwrap();
                            let superseded = clear_notification_icons_locked(&mut icons);
                            let res = self.submit(
                                host,
                                Request {
                                    route,
                                    kind: EventKind::Notification,
                                    id: 0,
                                    stream: false,
                                    answer: false,
                                    paste: None,
                                },
                                SystemCommand {
                                    op: "notification-close-all".into(),
                                    ..Default::default()
                                },
                            );
                            (superseded, res)
                        };
                        for (old_route, old_id) in superseded {
                            send_notification_shown(&old_route, old_id, true);
                        }
                        return submit_result;
                    }
                    N::SetBadge(count) => (
                        0,
                        false,
                        SystemCommand {
                            op: "notification-badge".into(),
                            count: Some(count),
                            ..Default::default()
                        },
                    ),
                    N::Listen => (0, true, SystemCommand::notification_listener(command)),
                    _ => {
                        return Err(napi_ohos::Error::from_reason(
                            "unsupported notification command",
                        ));
                    }
                };
                (EventKind::Notification, id, stream, data)
            }
            _ => return Err(napi_ohos::Error::from_reason("unsupported system command")),
        };
        let answer = !matches!(
            data.op.as_str(),
            "notification-close"
                | "notification-close-all"
                | "notification-badge"
                | "notification-listen"
        );
        self.submit(
            host,
            Request {
                route,
                kind,
                id,
                stream,
                answer,
                paste: None,
            },
            data,
        )
    }

    pub(crate) fn notification_icon_ready(
        &self,
        host: &Arc<Services>,
        load_id: u64,
        result: std::result::Result<Arc<crate::media::image::Data>, String>,
    ) -> napi_ohos::Result<()> {
        let entry = {
            let mut icons = self.notification_icons.lock().unwrap();
            icons.pending.remove(&load_id)
        };
        let Some(entry) = entry else {
            return Ok(());
        };
        let still_waiting = self
            .notification_icons
            .lock()
            .unwrap()
            .waiting
            .is_waiting(&entry.notification.id, load_id);
        if !still_waiting {
            send_notification_shown(&entry.route, entry.request_id, true);
            return Ok(());
        }
        match result {
            Err(error) => {
                log::warn!("OHOS notification icon load failed: {error}");
                self.finish_notification_show(host, load_id, entry, None)
            }
            Ok(data) => {
                if let Ok(pool) = crate::services::executor::Executor::io() {
                    let slot = Arc::new(Mutex::new(Some(entry)));
                    let worker_slot = Arc::clone(&slot);
                    let worker_host = Arc::clone(host);
                    let submitted = pool.submit(move || {
                        let Some(entry) = worker_slot.lock().unwrap().take() else {
                            return;
                        };
                        let icon = prepare_notification_icon_rgba(&data);
                        if let Err(error) = worker_host.system.finish_notification_show(
                            &worker_host,
                            load_id,
                            entry,
                            icon,
                        ) {
                            log::warn!("OHOS notification publish failed: {error}");
                        }
                    });
                    if let Err(error) = submitted {
                        log::warn!("OHOS notification icon worker rejected job: {error}");
                        if let Some(entry) = slot.lock().unwrap().take() {
                            return self.finish_notification_show(host, load_id, entry, None);
                        }
                    }
                    return Ok(());
                }
                let icon = prepare_notification_icon_rgba(&data);
                self.finish_notification_show(host, load_id, entry, icon)
            }
        }
    }

    fn finish_notification_show(
        &self,
        host: &Services,
        load_id: u64,
        entry: PendingNotificationIcon,
        icon: Option<(u32, u32, Vec<u8>)>,
    ) -> napi_ohos::Result<()> {
        // Hold `notification_icons` across `waiting.take` and queueing the show
        // command so a concurrent `close`/`closeAll`/replacement cannot reorder
        // ahead of this show (#4).
        let mut icons = self.notification_icons.lock().unwrap();
        let publish = icons.waiting.take(&entry.notification.id, load_id);
        if !publish {
            drop(icons);
            send_notification_shown(&entry.route, entry.request_id, true);
            return Ok(());
        }
        self.submit_notification_show(
            host,
            entry.route,
            entry.request_id,
            entry.notification,
            icon,
        )
    }

    fn submit_notification_show(
        &self,
        host: &Services,
        route: Weak<Dispatcher>,
        id: u32,
        notification: nsh_core::notifications::Notification,
        icon: Option<(u32, u32, Vec<u8>)>,
    ) -> napi_ohos::Result<()> {
        if route
            .upgrade()
            .is_none_or(|d| !d.live.load(Ordering::Acquire))
        {
            return Ok(());
        }
        self.submit(
            host,
            Request {
                route,
                kind: EventKind::Notification,
                id,
                stream: false,
                answer: true,
                paste: None,
            },
            build_notification_show_command(notification, icon),
        )
    }

    pub(crate) fn open_app_settings(
        &self,
        host: &Services,
        route: Weak<Dispatcher>,
        id: u32,
    ) -> napi_ohos::Result<()> {
        self.submit(
            host,
            Request {
                route,
                kind: EventKind::OpenAppSettings,
                id,
                stream: false,
                answer: true,
                paste: None,
            },
            SystemCommand {
                op: "open-app-settings".into(),
                ..Default::default()
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paste_to_input(
        &self,
        host: &std::sync::Arc<Services>,
        route: Weak<Dispatcher>,
        node_id: u32,
        report_only: bool,
        paste_max_size: Option<u64>,
        expected_edit_gen: u64,
    ) -> napi_ohos::Result<()> {
        self.clipboard.paste_to_input(
            host.clone(),
            route,
            node_id,
            report_only,
            paste_max_size,
            expected_edit_gen,
        )
    }

    #[cfg(feature = "dev")]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paste_to_input_for_test(
        &self,
        host: &std::sync::Arc<Services>,
        route: Weak<Dispatcher>,
        node_id: u32,
        report_only: bool,
        paste_max_size: Option<u64>,
        expected_edit_gen: u64,
    ) -> napi_ohos::Result<()> {
        self.clipboard.paste_to_input_for_test(
            host.clone(),
            route,
            node_id,
            report_only,
            paste_max_size,
            expected_edit_gen,
        )
    }

    pub(crate) fn file_request(
        &self,
        host: &Arc<Services>,
        route: Weak<Dispatcher>,
        id: u32,
        request: nsh_core::file_dialog::FileRequest,
    ) -> napi_ohos::Result<()> {
        use nsh_core::file_dialog::FileRequest as F;
        let fail = |message: String| {
            if let Some(route) = route.upgrade() {
                route.send(Message::HostEvent(
                    EventKind::FileRequest,
                    EventPayload::file_failed(id, message),
                ));
            }
            Ok(())
        };
        let data = match request {
            F::OpenPath(path) => {
                if let Err(err) = validate_existing_file_request_path(&path) {
                    return fail(err);
                }
                let host = Arc::clone(host);
                let job_route = route.clone();
                let job_path = path.clone();
                let dispatched = crate::services::executor::Executor::io().and_then(|pool| {
                    pool.submit(move || {
                        let candidates = sniff_open_path_candidates(&job_path);
                        let cmd = SystemCommand {
                            op: "file-open-path".into(),
                            uri: Some(job_path.to_string_lossy().into_owned()),
                            paths: (!candidates.is_empty()).then_some(candidates),
                            ..Default::default()
                        };
                        let _ = host.system.submit(
                            &host,
                            Request {
                                route: job_route,
                                kind: EventKind::FileRequest,
                                id,
                                stream: false,
                                answer: true,
                                paste: None,
                            },
                            cmd,
                        );
                    })
                });
                if dispatched.is_ok() {
                    return Ok(());
                }
                let candidates = sniff_open_path_candidates(&path);
                SystemCommand {
                    op: "file-open-path".into(),
                    uri: Some(path.to_string_lossy().into_owned()),
                    paths: (!candidates.is_empty()).then_some(candidates),
                    ..Default::default()
                }
            }
            F::OpenDialog(dialog) => {
                let mode = match dialog.kind {
                    nsh_core::file_dialog::OpenDialogKind::Folders => "folders",
                    _ => "files",
                };
                let filters = format_ohos_open_filters(&dialog.filters);
                SystemCommand {
                    op: "file-open-dialog".into(),
                    name: Some(mode.into()),
                    count: Some(if dialog.multiple { 500 } else { 1 }),
                    paths: (!filters.is_empty()).then_some(filters),
                    uri: dialog.directory.map(|p| p.to_string_lossy().into_owned()),
                    title: dialog.title,
                    ..Default::default()
                }
            }
            F::SaveDialog(dialog) => {
                let choices = format_ohos_save_choices(&dialog.filters);
                SystemCommand {
                    op: "file-save-dialog".into(),
                    name: dialog.file_name,
                    paths: (!choices.is_empty()).then_some(choices),
                    uri: dialog.directory.map(|p| p.to_string_lossy().into_owned()),
                    title: dialog.title,
                    ..Default::default()
                }
            }
            F::RevealPath(path) => {
                if let Err(err) = validate_existing_file_request_path(&path) {
                    return fail(err);
                }
                SystemCommand {
                    op: "file-reveal-path".into(),
                    uri: Some(path.to_string_lossy().into_owned()),
                    ..Default::default()
                }
            }
            F::MoveToTrash(path) => {
                if let Err(err) = validate_existing_file_request_path(&path) {
                    return fail(err);
                }
                SystemCommand {
                    op: "file-move-to-trash".into(),
                    uri: Some(path.to_string_lossy().into_owned()),
                    ..Default::default()
                }
            }
            _ => return fail("unsupported file request on HarmonyOS".into()),
        };
        self.submit(
            host,
            Request {
                route,
                kind: EventKind::FileRequest,
                id,
                stream: false,
                answer: true,
                paste: None,
            },
            data,
        )
    }

    #[cfg(feature = "clipboard")]
    pub(crate) fn submit_clipboard_fallback(
        &self,
        host: &Services,
        route: Weak<Dispatcher>,
        id: u32,
        op: &str,
        paste: Option<PasteTarget>,
    ) -> napi_ohos::Result<()> {
        let max_bytes = paste
            .as_ref()
            .and_then(|p| p.paste_max_size)
            .map(|m| m as f64);
        self.submit(
            host,
            Request {
                route,
                kind: EventKind::Clipboard,
                id,
                stream: false,
                answer: paste.is_none(),
                paste,
            },
            SystemCommand {
                op: op.into(),
                max_bytes,
                ..Default::default()
            },
        )
    }

    #[cfg(feature = "clipboard")]
    pub(crate) fn submit_open_pasted_uris(
        &self,
        host: &Services,
        route: Weak<Dispatcher>,
        payload_json: String,
        paste: PasteTarget,
    ) -> napi_ohos::Result<()> {
        let max_bytes = paste.paste_max_size.map(|m| m as f64);
        self.submit(
            host,
            Request {
                route,
                kind: EventKind::Clipboard,
                id: 0,
                stream: false,
                answer: false,
                paste: Some(paste),
            },
            SystemCommand {
                op: "open-pasted-uris".into(),
                text: Some(payload_json),
                max_bytes,
                ..Default::default()
            },
        )
    }

    #[cfg(feature = "clipboard")]
    pub(crate) fn submit_stage_clipboard_files(
        &self,
        host: &Services,
        route: Weak<Dispatcher>,
        id: u32,
        uris: Vec<String>,
    ) -> napi_ohos::Result<()> {
        self.submit(
            host,
            Request {
                route,
                kind: EventKind::Clipboard,
                id,
                stream: false,
                answer: true,
                paste: None,
            },
            SystemCommand {
                op: "stage-clipboard-uris".into(),
                paths: Some(uris),
                ..Default::default()
            },
        )
    }

    fn submit(
        &self,
        host: &Services,
        request: Request<Dispatcher>,
        data: SystemCommand,
    ) -> napi_ohos::Result<()> {
        let key = match self
            .next
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
        {
            Ok(previous) => previous + 1,
            Err(_) => {
                let message = "system request IDs exhausted";
                Self::deliver(
                    request,
                    SystemEvent::failure(message, "ERR_NSH_QUOTA_EXCEEDED"),
                    crate::input::editor_state::PastedFilesPayload::new(None),
                );
                return Err(napi_ohos::Error::from_reason(message));
            }
        };
        let admitted = insert_request(
            &mut self.requests.lock().unwrap(),
            key,
            request.clone(),
            |d| d.live.load(Ordering::Acquire),
        );
        if let Err(message) = admitted {
            Self::deliver(
                request,
                SystemEvent::failure(&message, "ERR_NSH_QUOTA_EXCEEDED"),
                crate::input::editor_state::PastedFilesPayload::new(None),
            );
            return Err(napi_ohos::Error::from_reason(message));
        }
        if let Err(error) = host.send_host_command(HostCommand {
            kind: "system".into(),
            open_id: Some(key),
            system: Some(data),
            ..Default::default()
        }) {
            self.complete(
                key,
                SystemEvent::failure(&error.to_string(), "ERR_NSH_HOST_ERROR"),
                crate::input::editor_state::PastedFilesPayload::new(None),
            );
            return Err(error);
        }
        Ok(())
    }

    pub(crate) fn complete(
        &self,
        key: u32,
        value: SystemEvent,
        pasted_files: crate::input::editor_state::PastedFilesPayload,
    ) {
        let request = {
            let mut requests = self.requests.lock().unwrap();
            let Some(request) = requests.get(&key).cloned() else {
                return;
            };
            if !request.stream || value.phase.as_deref() == Some("end") {
                requests.remove(&key);
            }
            request
        };
        Self::deliver(request, value, pasted_files);
    }

    fn deliver(
        request: Request<Dispatcher>,
        value: SystemEvent,
        pasted_files: crate::input::editor_state::PastedFilesPayload,
    ) {
        let Some(route) = request
            .route
            .upgrade()
            .filter(|d| d.live.load(Ordering::Acquire))
        else {
            return;
        };
        if let Some(PasteTarget {
            node_id,
            report_only,
            paste_max_size: _,
            expected_edit_gen,
        }) = request.paste
        {
            let text = value.text.unwrap_or_default();
            let html = value.html.filter(|s| !s.is_empty());
            let files = value.files.filter(|s| !s.is_empty());
            let image = value.uri.filter(|s| !s.is_empty());
            let image_too_large = value
                .too_large
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v.round() as u64);
            if !text.is_empty()
                || html.is_some()
                || files.is_some()
                || pasted_files.is_some()
                || image.is_some()
                || image_too_large.is_some()
            {
                route.send(Message::InputPaste {
                    id: node_id,
                    text,
                    html,
                    files,
                    pasted_files,
                    image,
                    image_too_large,
                    report_only,
                    expected_edit_gen,
                });
            }
            return;
        }
        drop(pasted_files);
        let payload = if request.kind == EventKind::FileRequest {
            match value.error {
                Some(error) => EventPayload::file_failed(request.id, error),
                None => EventPayload::file_answer(
                    request.id,
                    parse_file_request_paths(value.files.as_deref()),
                ),
            }
        } else if request.kind == EventKind::Clipboard {
            if let Some(error) = value.error.as_deref() {
                log::warn!("OHOS clipboard request failed: {error}");
            }
            clipboard_payload(request.id, value)
        } else if request.kind == EventKind::OpenAppSettings {
            EventPayload::Map(vec![
                ("id", PayloadValue::Number(f64::from(request.id))),
                (
                    "opened",
                    PayloadValue::Bool(value.error.is_none() && value.opened.unwrap_or(false)),
                ),
            ])
        } else {
            if let Some(error) = value.error.as_deref() {
                route.send(Message::Error(format!("system service: {error}")));
            }
            let Some(payload) = request.map_payload(value.into_core()) else {
                return;
            };
            payload
        };
        route.send(Message::HostEvent(request.kind, payload));
    }

    pub(crate) fn retire(&self, host: &Services, route: &Weak<Dispatcher>) {
        {
            let mut icons = self.notification_icons.lock().unwrap();
            let keys: Vec<u64> = icons
                .pending
                .iter()
                .filter_map(|(&k, entry)| Weak::ptr_eq(&entry.route, route).then_some(k))
                .collect();
            for key in keys {
                if let Some(entry) = icons.pending.remove(&key) {
                    entry.cancelled.store(true, Ordering::Release);
                    icons.waiting.forget(&entry.notification.id);
                }
            }
        }
        let retired: Vec<u32> = {
            let mut requests = self.requests.lock().unwrap();
            let keys = requests
                .iter()
                .filter_map(|(&key, r)| Weak::ptr_eq(&r.route, route).then_some(key))
                .collect::<Vec<_>>();
            for key in &keys {
                requests.remove(key);
            }
            keys
        };
        for key in retired {
            let _ = host.send_host_command(HostCommand {
                kind: "system-cancel".into(),
                open_id: Some(key),
                ..Default::default()
            });
        }
    }
}

#[napi_derive_ohos::napi(object)]
#[derive(Clone, Debug, Default)]
pub(crate) struct NotificationActionWire {
    pub id: String,
    pub label: String,
}

/// Typed SDK request; fields cross N-API directly without a JSON envelope.
#[napi_derive_ohos::napi(object)]
#[derive(Default)]
pub(crate) struct SystemCommand {
    pub op: String,
    pub paths: Option<Vec<String>>,
    pub text: Option<String>,
    pub uri: Option<String>,
    pub name: Option<String>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub silent: Option<bool>,
    pub actions: Option<Vec<NotificationActionWire>>,
    pub icon_rgba: Option<napi_ohos::bindgen_prelude::Uint8Array>,
    pub icon_width: Option<u32>,
    pub icon_height: Option<u32>,
    pub count: Option<u32>,
    pub max_bytes: Option<f64>,
    pub ask: Option<bool>,
    pub lang: Option<String>,
    pub interim: Option<bool>,
    pub ephemeral: Option<bool>,
}

impl SystemCommand {
    fn notification_listener(command: nsh_core::notifications::NotificationCommand) -> Self {
        debug_assert!(matches!(
            command,
            nsh_core::notifications::NotificationCommand::Listen
        ));
        Self {
            op: "notification-listen".into(),
            ..Default::default()
        }
    }
}

/// Typed completion shared by clipboard, notification and system services.
#[napi_derive_ohos::napi(object)]
#[derive(Clone, Debug, Default)]
pub(crate) struct SystemEvent {
    pub permission: Option<String>,
    pub shown: Option<bool>,
    pub opened: Option<bool>,
    pub pressed: Option<String>,
    pub action: Option<String>,
    pub has: Option<bool>,
    pub denied: Option<bool>,
    pub text: Option<String>,
    pub html: Option<String>,
    pub uri: Option<String>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub too_large: Option<f64>,
    pub files: Option<String>,
    pub pasted_files: Option<String>,
    pub error: Option<String>,
    pub code: Option<String>,
    pub phase: Option<String>,
    #[napi(js_name = "final")]
    pub is_final: Option<bool>,
}

impl SystemEvent {
    fn failure(message: &str, code: &str) -> Self {
        Self {
            error: Some(message.into()),
            code: Some(code.into()),
            phase: Some("end".into()),
            ..Default::default()
        }
    }

    fn into_core(self) -> core::SystemEvent {
        core::SystemEvent {
            permission: self.permission,
            shown: self.shown,
            opened: self.opened,
            pressed: self.pressed,
            action: self.action,
            has: self.has,
            denied: self.denied,
            text: self.text,
            html: self.html,
            uri: self.uri,
            width: self.width,
            height: self.height,
            too_large: self.too_large,
            files: self.files,
            error: self.error,
            code: self.code,
            phase: self.phase,
        }
    }
}

#[napi_derive_ohos::napi(object)]
pub(crate) struct PickedDescriptor {
    pub fd: i32,
    pub name: String,
}

impl PickedDescriptor {
    pub(crate) fn retain(self) -> std::io::Result<PickedHandle> {
        core::retain_picked_fd(self.fd, self.name)
    }
}

pub(crate) fn read_picked(
    picked: Vec<PickedHandle>,
    request: &nsh_core::picker::Pick,
) -> Vec<nsh_core::picker::PickedFile> {
    core::read_picked_with(picked, request, crate::extensions::prepare_image_owned)
}

pub(crate) fn clipboard_payload(id: u32, value: SystemEvent) -> nsh_core::EventPayload {
    core::clipboard_payload(id, value.into_core())
}

fn send_notification_shown(route: &Weak<Dispatcher>, id: u32, shown: bool) {
    if let Some(route) = route.upgrade().filter(|d| d.live.load(Ordering::Acquire)) {
        route.send(Message::HostEvent(
            EventKind::Notification,
            EventPayload::Map(vec![
                ("id", PayloadValue::Number(f64::from(id))),
                ("shown", PayloadValue::Bool(shown)),
            ]),
        ));
    }
}

fn build_notification_show_command(
    notification: nsh_core::notifications::Notification,
    icon: Option<(u32, u32, Vec<u8>)>,
) -> SystemCommand {
    let actions: Vec<NotificationActionWire> = prepare_notification_actions(&notification.actions)
        .into_iter()
        .map(|(id, label)| NotificationActionWire { id, label })
        .collect();
    let (icon_width, icon_height, icon_rgba) = match icon {
        Some((w, h, bytes)) => (
            Some(w),
            Some(h),
            Some(napi_ohos::bindgen_prelude::Uint8Array::new(bytes)),
        ),
        None => (None, None, None),
    };
    SystemCommand {
        op: "notification-show".into(),
        name: Some(notification.id),
        title: Some(notification.title),
        body: Some(notification.body),
        silent: Some(notification.silent),
        actions: (!actions.is_empty()).then_some(actions),
        icon_rgba,
        icon_width,
        icon_height,
        ..Default::default()
    }
}

fn prepare_notification_icon_rgba(data: &crate::media::image::Data) -> Option<(u32, u32, Vec<u8>)> {
    match data.bitmap() {
        Ok(bitmap) => {
            let scaled = downscale_rgba_premul(
                bitmap.width(),
                bitmap.height(),
                bitmap.pixels(),
                MAX_NOTIFICATION_ICON_DIM,
            );
            if scaled.is_none() {
                log::warn!("OHOS notification icon had invalid bitmap dimensions");
            }
            scaled
        }
        Err(error) => {
            log::warn!("OHOS notification icon decode failed: {error}");
            None
        }
    }
}

fn sniff_open_path_candidates(path: &std::path::Path) -> Vec<String> {
    use std::io::Read as _;
    let raw = path.to_string_lossy();
    let local_path = if raw.contains("://") {
        crate::services::net::local_file_url_path(&raw)
    } else {
        Some(path.to_path_buf())
    };
    let is_text = local_path
        .as_deref()
        .and_then(|p| std::fs::File::open(p).ok())
        .is_some_and(|mut file| {
            let mut head = [0u8; OPEN_PATH_SNIFF_BYTES];
            let mut read = 0;
            while read < head.len() {
                match file.read(&mut head[read..]) {
                    Ok(0) => break,
                    Ok(n) => read += n,
                    Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => return false,
                }
            }
            is_utf8_text(&head[..read])
        });
    open_path_mime_candidates(path, is_text)
}

#[cfg(feature = "dev")]
fn send_test_clipboard_written(route: Weak<Dispatcher>, written: bool) {
    if let Some(route) = route.upgrade()
        && route.live.load(Ordering::Acquire)
    {
        route.send(Message::HostEvent(
            EventKind::ClipboardWrite,
            EventPayload::Map(vec![("written", PayloadValue::Bool(written))]),
        ));
    }
}

#[cfg(feature = "dev")]
fn send_test_clipboard_event(route: Weak<Dispatcher>, payload: EventPayload) {
    if let Some(route) = route.upgrade()
        && route.live.load(Ordering::Acquire)
    {
        route.send(Message::HostEvent(EventKind::Clipboard, payload));
    }
}
