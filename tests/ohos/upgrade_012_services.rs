//! Host-side unit and contract tests for Stage 2B NSH 0.12.0 upgrades:
//! - `fetch` `HttpBody::Shared` zero-copy upload (#8672)
//! - Notifications actions, icons, press action payload, CloseAll, mark & requestCodes (#7798, #7834, #8413, #8976, #7811)
//! - Image placeholder natural size (#7609, #7568)
//! - `<Video>` blob/data staging, background pause, HLS redirects, controls toggle & `AudioPlayer` redirect policy (#7801, #7858, #8574, #8898, #8991)
//! - `Clipboard.readFiles()` UDMF staging (#8918)
//! - WebView 0.12.0 security & behavior suite (#8758, #8307, #7451, #8334, #8456, #7556, #8454, #8473, #8971, #8899)
//! - `MountSink::run_on_main_thread`, in-place `restartToPackage()`, updater config isolation (#8357, #8560, #8372)
//! - `openFile` UTF-8 text sniffing (#9032), `mailto:` fallback (#8936), `Photos.pickVideo()` (#8722)

#[path = "../../src/media/web_policy.rs"]
#[allow(dead_code)]
mod web_policy;

use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use nsh_core::{
    ApproxTextEngine, EventKind, EventPayload, ImageData, MountBatch, PayloadValue,
    notifications::{NotificationAction, NotificationEvent},
    web_resource::{AppPage, WebUrlScheme},
};
use nsh_engine::{
    Capabilities, Engine, EngineConfig, FetchEvent, HttpBody, HttpRequest, MainThreadTask,
    MountSink, Network, Policy,
};

use super::{net, photos, preboot, system, video_mailbox};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read_repo_file(rel: &str) -> String {
    fs::read_to_string(repo_root().join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

// ---------------------------------------------------------------------------
// 1. fetch HttpBody::Shared zero-copy upload (#8672)
// ---------------------------------------------------------------------------

struct LocalNetRuntime;

impl net::NetRuntime for LocalNetRuntime {
    fn read_proxy(&self) -> Result<net::SystemProxy, Box<dyn std::error::Error>> {
        Ok(net::SystemProxy::none())
    }

    fn spawn_fetch(&self, job: Box<dyn FnOnce() + Send + 'static>) -> Result<(), String> {
        std::thread::spawn(job);
        Ok(())
    }

    fn spawn_stream(&self, job: Box<dyn FnOnce() + Send + 'static>) -> Result<(), String> {
        std::thread::spawn(job);
        Ok(())
    }
}

#[test]
fn fetch_http_body_shared_uploads_full_payload_without_dropping() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let (body_tx, body_rx) = mpsc::channel::<Vec<u8>>();

    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("accept");
        let mut reader = BufReader::new(stream);
        let mut content_length = 0usize;
        let mut line = String::new();
        loop {
            line.clear();
            let n = reader.read_line(&mut line).expect("read header");
            if n == 0 || line == "\r\n" {
                break;
            }
            if let Some((k, v)) = line.split_once(':')
                && k.trim().eq_ignore_ascii_case("content-length")
            {
                content_length = v.trim().parse().expect("content-length");
            }
        }
        let mut received = vec![0u8; content_length];
        reader.read_exact(&mut received).expect("read body");
        let _ = body_tx.send(received);
        let mut stream = reader.into_inner();
        let _ = stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
        let _ = stream.flush();
    });

    let payload: Vec<u8> = (0..180_000u32).map(|i| (i % 251) as u8).collect();
    let shared = ImageData::new(payload.clone());
    let network = net::UreqNetwork::with_runtime(Arc::new(LocalNetRuntime));
    let (ev_tx, ev_rx) = mpsc::channel::<FetchEvent>();
    let events = Box::new(move |ev| {
        let _ = ev_tx.send(ev);
    });
    let mut req = HttpRequest::new("PUT", format!("http://{addr}/upload"));
    req.body = HttpBody::Shared(shared);
    let _task = network.fetch(req, events);

    let got_body = body_rx
        .recv_timeout(Duration::from_secs(10))
        .expect("server did not receive body");
    assert_eq!(got_body.len(), payload.len());
    assert_eq!(got_body, payload);

    let mut status = None;
    let mut resp_bytes = Vec::new();
    while let Ok(ev) = ev_rx.recv_timeout(Duration::from_secs(10)) {
        match ev {
            FetchEvent::Head(head) => status = Some(head.status),
            FetchEvent::Data(chunk) => resp_bytes.extend_from_slice(&chunk),
            FetchEvent::End => break,
            FetchEvent::Failed(err) => panic!("unexpected fetch error: {err}"),
            _ => {}
        }
    }
    assert_eq!(status, Some(200));
    assert_eq!(resp_bytes, b"ok");
    server.join().expect("server thread");
}

// ---------------------------------------------------------------------------
// 2. Notifications (#7798, #7834, #8413, #8976, #7811, CloseAll)
// ---------------------------------------------------------------------------

#[test]
fn notification_actions_cap_at_two_and_truncate_on_utf8_boundary() {
    let make_action = |id: &str, label: String| {
        let mut a = NotificationAction::default();
        a.id = id.to_owned();
        a.label = label;
        a
    };
    let long_cjk = "回复消息".repeat(30); // 120 chars = 360 UTF-8 bytes
    let actions = vec![
        make_action("reply", long_cjk),
        make_action("", "Skip Empty Id".into()),
        make_action("mute", "Mute".into()),
        make_action("third", "Third Dropped".into()),
    ];
    let prepared = system::prepare_notification_actions(&actions);
    assert_eq!(prepared.len(), 2);
    assert_eq!(prepared[0].0, "reply");
    assert!(prepared[0].1.len() <= system::MAX_NOTIFICATION_ACTION_TITLE_BYTES);
    assert!(
        prepared[0].1.ends_with("回复")
            || prepared[0].1.ends_with("消息")
            || prepared[0].1.is_char_boundary(prepared[0].1.len())
    );
    assert_eq!(prepared[0].1.len() % 3, 0);
    assert_eq!(prepared[1], ("mute".to_owned(), "Mute".to_owned()));
}

#[test]
fn notification_icon_downscale_fits_128_and_preserves_aspect_ratio() {
    // 512x256 solid premultiplied color -> 128x64 (32 KiB <= 192 KiB limit)
    let mut wide = vec![0u8; 512 * 256 * 4];
    for px in wide.as_chunks_mut::<4>().0 {
        *px = [80, 120, 160, 200];
    }
    let (w, h, out) = system::downscale_rgba_premul(512, 256, &wide, 128).expect("downscale wide");
    assert_eq!((w, h), (128, 64));
    assert_eq!(out.len(), 128 * 64 * 4);
    assert!(out.len() <= 65_536);
    assert_eq!(&out[0..4], &[80, 120, 160, 200]);

    // 256x512 tall image -> 64x128
    let tall = vec![255u8; 256 * 512 * 4];
    let (tw, th, _) = system::downscale_rgba_premul(256, 512, &tall, 128).expect("downscale tall");
    assert_eq!((tw, th), (64, 128));

    // Small 64x48 image passes through unchanged
    let small = vec![42u8; 64 * 48 * 4];
    let (sw, sh, sout) = system::downscale_rgba_premul(64, 48, &small, 128).expect("keep small");
    assert_eq!((sw, sh), (64, 48));
    assert_eq!(sout, small);

    // Invalid inputs return None
    assert!(system::downscale_rgba_premul(0, 10, &[], 128).is_none());
    assert!(system::downscale_rgba_premul(4, 4, &[0u8; 12], 128).is_none());
}

#[test]
fn notification_press_payload_carries_optional_action_id() {
    let req = system::Request::<()> {
        route: std::sync::Weak::new(),
        kind: EventKind::Notification,
        id: 0,
        stream: true,
        answer: false,
        paste: None,
    };

    let body_tap = req
        .map_payload(system::SystemEvent {
            pressed: Some("msg-1".into()),
            ..Default::default()
        })
        .expect("body tap payload");
    assert_eq!(
        body_tap,
        EventPayload::Map(vec![(
            NotificationEvent::PRESSED,
            PayloadValue::Str("msg-1".into())
        )])
    );

    let button_tap = req
        .map_payload(system::SystemEvent {
            pressed: Some("msg-1".into()),
            action: Some("reply".into()),
            ..Default::default()
        })
        .expect("button tap payload");
    assert_eq!(
        button_tap,
        EventPayload::Map(vec![
            (
                NotificationEvent::PRESSED,
                PayloadValue::Str("msg-1".into())
            ),
            (NotificationEvent::ACTION, PayloadValue::Str("reply".into())),
        ])
    );
}

#[test]
fn entry_ability_checks_notification_want_before_consuming_it() {
    let ability = read_repo_file("template/entry/src/main/ets/entryability/EntryAbility.ets");
    let on_create = ability.split("onNewWant").next().expect("onCreate section");
    let check_pos = on_create
        .find("const isNotification =")
        .expect("onCreate must inspect want parameters before onNotificationWant");
    let consume_pos = on_create
        .find("onNotificationWant(want, this.context)")
        .expect("onCreate must invoke onNotificationWant");
    assert!(
        check_pos < consume_pos,
        "EntryAbility.onCreate must capture isNotification before onNotificationWant deletes want parameters"
    );

    let notif = read_repo_file("arkts/src/main/ets/features/NativeNotifications.ets");
    assert!(notif.contains("nsh.notificationMark"));
    assert!(!notif.contains("delete params["));
    assert!(notif.contains("params[PARAM_ID] = \"\""));
    assert!(notif.contains("params[PARAM_ACTION] = \"\""));
    assert!(notif.contains("params[PARAM_MARK] = \"\""));
    assert!(notif.contains("utf8ByteLength(direct) <= MAX_PREF_KEY_BYTES"));
    assert!(notif.contains("wantRequestCode(`${numId}:b`)"));
    assert!(notif.contains("wantRequestCode(`${numId}:a:${i}`)"));
    assert!(notif.contains("await largeIcon.release()"));
    assert!(notif.contains("await notification.cancelAll()"));
    assert!(notif.contains("\\u200B"));

    let editors = read_repo_file("arkts/src/main/ets/features/NativeEditors.ets");
    assert!(
        editors.contains("this.entry.settings.testClipboard === true")
            && editors.contains("TextMenuItemId.COPY")
            && editors.contains("this.entry.emit(\"edit-action\", \"copy\")"),
        "NativeEditors system menu must intercept Copy/Cut/Paste in test clipboard mode"
    );
}

// ---------------------------------------------------------------------------
// 3. Image placeholder natural size (#7609, #7568)
// ---------------------------------------------------------------------------

#[test]
fn image_view_tracks_placeholder_natural_size_and_prefers_explicit_source_size() {
    let image_rs = read_repo_file("src/media/image.rs");
    assert!(image_rs.contains("placeholder_data: RefCell<Option<Arc<Data>>>"));
    assert!(image_rs.contains("NotificationIcon {"));
    assert!(read_repo_file("src/render/mount.rs").contains("Target::NotificationIcon"));
    let fn_body = image_rs
        .split("fn natural_size_for(")
        .nth(1)
        .expect("natural_size_for helper");
    let explicit_pos = fn_body
        .find("source.and_then(|s| s.size)")
        .expect("explicit source.size check");
    let svg_pos = fn_body
        .find("if let Some(svg) = &data.svg")
        .expect("svg size fallback");
    assert!(
        explicit_pos < svg_pos,
        "natural_size_for must check explicit positive finite source.size before data.svg"
    );
}

// ---------------------------------------------------------------------------
// 4. Video mailbox background propagation & contract checks (#7801, #8574, #8898, #8991)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TestWindow(usize);

impl video_mailbox::RawWindow for TestWindow {
    fn raw_addr(&self) -> usize {
        self.0
    }
}

#[test]
fn video_mailbox_coalesces_background_transitions() {
    let mailbox = video_mailbox::VideoMailbox::<TestWindow>::new();
    mailbox.set_background(true);
    let batch = mailbox.wait_and_take(Duration::ZERO);
    assert_eq!(batch.background, Some(true));
    assert!(mailbox.wait_and_take(Duration::ZERO).is_empty());

    mailbox.set_background(true);
    mailbox.set_background(false);
    let batch = mailbox.wait_and_take(Duration::ZERO);
    assert_eq!(batch.background, Some(false));
}

#[test]
fn video_and_audio_enforce_012_media_contracts() {
    let player = read_repo_file("src/media/video/player.rs");
    assert!(
        !player.contains("access.media_url("),
        "Video read_source_task must not redundantly re-check props.source via access.media_url"
    );
    assert!(player.contains("access.media_redirect("));
    assert!(player.contains("is_hls_response("));
    assert!(player.contains("AudioSession::Default"));
    assert!(player.contains("playback.prepared && self.paused && !playback.seeking"));

    let audio = read_repo_file("src/services/audio.rs");
    let audio_relay = read_repo_file("src/services/audio_relay.rs");
    assert!(audio_relay.contains(".media_redirect("));
    assert!(audio_relay.contains("audio redirect is not granted by capabilities"));
    assert!(audio.contains("nsh-audio-check"));
    assert!(audio.contains("resolve_hls_playlist_url("));
    assert!(audio.contains("RestrictedAudioRelay::start("));
}

// ---------------------------------------------------------------------------
// 5. Clipboard.readFiles() UDMF staging (#8918)
// ---------------------------------------------------------------------------

#[test]
fn clipboard_read_files_stages_external_udmf_uris() {
    let rs = read_repo_file("src/services/clipboard.rs");
    assert!(rs.contains("submit_stage_clipboard_files"));

    let ets = read_repo_file("arkts/src/main/ets/features/NativeClipboard.ets");
    assert!(ets.contains("nsh-clipboard-files"));
    assert!(ets.contains("fs.openSync(uri, fs.OpenMode.READ_ONLY)"));
    assert!(ets.contains("`${batchDir}/${item.index}`"));
    assert!(ets.contains("pathToFileUrl(destPath)"));
}

// ---------------------------------------------------------------------------
// 6. WebView 0.12.0 security & behavior suite
// ---------------------------------------------------------------------------

#[test]
fn webview_rejects_javascript_schemes_case_insensitively() {
    assert!(web_policy::is_script_address("javascript:alert(1)"));
    assert!(web_policy::is_script_address("  \tJaVaScRiPt:void(0)"));
    assert!(web_policy::is_script_address("java\nscript:1"));
    assert!(!web_policy::is_script_address(
        "https://example.com/javascript:foo"
    ));
    assert!(!web_policy::is_script_address(
        "app-assets://app/index.html"
    ));
    assert!(!web_policy::is_script_address("about:blank"));
}

#[test]
fn webview_document_start_script_seals_bridge_to_top_frame() {
    let token = web_policy::new_bridge_token().expect("bridge token");
    assert_eq!(token.len(), 32);
    assert!(
        token
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    assert_ne!(
        token,
        web_policy::new_bridge_token().expect("second bridge token")
    );

    let script = web_policy::build_document_start_script(&token, Some("window.__ran = 1;"));
    assert!(script.contains("window===window.top"));
    assert!(script.contains("delete window.__nshNative"));
    assert!(script.contains("__nshEvalDone"));
    assert!(script.contains(&token));
    assert!(script.contains("if(window===window.top){\nwindow.__ran = 1;\n}"));
}

#[test]
fn webview_cors_origin_and_app_page_navigation_policies() {
    assert_eq!(web_policy::cors_origin_for_page(""), None);
    assert_eq!(
        web_policy::cors_origin_for_page("https://Example.COM:443/app/index.html"),
        Some("https://example.com".into())
    );
    assert_eq!(
        web_policy::cors_origin_for_page("https://example.com:8443/app"),
        Some("https://example.com:8443".into())
    );
    assert_eq!(
        web_policy::cors_origin_for_page("app-assets://app/index.html"),
        Some("app-assets://app".into())
    );
    assert_eq!(
        web_policy::cors_origin_for_page("about:blank"),
        Some("null".into())
    );

    assert_eq!(
        web_policy::site_of("https://Example.COM:443/login"),
        Some("https://example.com".into())
    );
    assert_eq!(
        web_policy::site_of("http://localhost:8080/post"),
        Some("http://localhost:8080".into())
    );
    assert_eq!(web_policy::site_of("app-assets://app/page"), None);
    assert_eq!(web_policy::site_of("about:blank"), None);

    // Build a restricted Access granting webviews on `allowed.example` only.
    let declared = Capabilities::from_json(&serde_json::json!({
        "webview": { "hosts": ["allowed.example"] }
    }))
    .expect("capabilities");
    let access = Policy {
        harden: true,
        declared: Some(declared),
        granted: None,
    }
    .access();
    let schemes = vec![WebUrlScheme::new("app-assets", |_| {}).expect("valid scheme")];

    // Remote page cannot navigate into `app-assets:` when AppPage is empty (#7556).
    let remote_page = AppPage::default();
    assert!(!web_policy::allows_navigation(
        &access,
        "app-assets://app/secret.html",
        &remote_page,
        None,
        None,
    ));
    assert!(!web_policy::allows_navigation(
        &access,
        "javascript:alert(1)",
        &remote_page,
        None,
        None,
    ));
    assert!(web_policy::allows_navigation(
        &access,
        "https://allowed.example/next",
        &remote_page,
        None,
        None,
    ));
    assert!(!web_policy::allows_navigation(
        &access,
        "https://evil.example/steal",
        &remote_page,
        None,
        None,
    ));

    // Once the app itself opens an `app-assets:` page, links within `app-assets:` work.
    let app_page = AppPage::opened("app-assets://app/index.html", &schemes);
    assert!(web_policy::allows_navigation(
        &access,
        "app-assets://app/other.html",
        &app_page,
        None,
        None,
    ));
    assert!(web_policy::allows_app_load(
        &access,
        "app-assets://app/index.html",
        &schemes,
        None,
        None,
    ));
    assert!(!web_policy::allows_app_load(
        &access,
        "javascript:alert(1)",
        &schemes,
        None,
        None,
    ));

    // Media capture origin checks block cross-origin iframes (#8307).
    assert!(web_policy::may_capture_origin(
        &access,
        Some("https://allowed.example"),
        "https://allowed.example/room",
        &remote_page,
        None,
        None,
    ));
    assert!(!web_policy::may_capture_origin(
        &access,
        Some("https://evil.example"),
        "https://allowed.example/room",
        &remote_page,
        None,
        None,
    ));
    assert!(!web_policy::may_capture_origin(
        &access,
        None,
        "https://allowed.example/room",
        &remote_page,
        None,
        None,
    ));
    assert!(web_policy::may_capture_origin(
        &access,
        Some("app-assets://app"),
        "app-assets://app/index.html",
        &app_page,
        None,
        None,
    ));
}

#[test]
fn webview_arkts_handles_ssl_post_intercept_and_conditional_blur() {
    let ets = read_repo_file("arkts/src/main/ets/features/NativeWebViews.ets");
    assert!(ets.contains(".onSslErrorEvent("));
    assert!(ets.contains("event.handler.handleCancel()"));
    assert!(ets.contains("this.failedEpoch === this.epoch"));
    assert!(ets.contains(".onInterceptRequest("));
    assert!(ets.contains("noContentResponse()"));
    assert!(ets.contains("this.context.webShows"));
    assert!(ets.contains("this.controller.requestFocus()"));
    assert!(ets.contains("if (this.isWebFocused)"));
}

// ---------------------------------------------------------------------------
// 7. MountGate::on_main_thread & updater contracts (#8357, #8560, #8372)
// ---------------------------------------------------------------------------

#[test]
fn mount_gate_buffers_and_delivers_main_thread_tasks() {
    struct GateSink {
        gate: Arc<preboot::MountGate<mpsc::Sender<MainThreadTask>>>,
    }

    impl MountSink for GateSink {
        fn submit(&self, batch: MountBatch) {
            self.gate.on_submit(batch, |_, _| {});
        }

        fn run_on_main_thread(&self, task: MainThreadTask) {
            self.gate.on_main_thread(task, |tx, task| {
                let _ = tx.send(task);
            });
        }
    }

    use std::sync::Mutex;

    static ON_START: Mutex<Option<Box<dyn FnOnce() + Send>>> = Mutex::new(None);

    struct ProbeApp;
    impl nsh_core::element::Component for ProbeApp {
        type Props = ();
        type Event = nsh_core::element::NoEvent;
        fn view(
            _: (),
            _: nsh_core::element::Scope<Self::Event>,
        ) -> impl nsh_core::element::IntoElement {
            if let Some(work) = ON_START.lock().unwrap().take() {
                work();
            }
            nsh_core::element::view()
        }
    }

    let main_tid = std::thread::current().id();
    let gate = preboot::MountGate::<mpsc::Sender<MainThreadTask>>::new_buffering();
    let (done_tx, done_rx) = mpsc::channel::<std::thread::ThreadId>();

    // Phase 1: Buffering mode queues `run_on_main_thread` until `attach()`.
    *ON_START.lock().unwrap() = Some(Box::new(move || {
        nsh_core::element::spawn(async move {
            let tid = nsh_core::element::run_on_main_thread(|| std::thread::current().id())
                .await
                .expect("main thread task ran");
            let _ = done_tx.send(tid);
        });
    }));
    let config = EngineConfig::new(nsh_core::element::Root::new::<ProbeApp>(|| ()));
    let engine = Engine::start(config, || ApproxTextEngine, GateSink { gate: gate.clone() })
        .expect("start engine");

    // Wait for the engine to enqueue the buffered main-thread task.
    let (live_tx, live_rx) = mpsc::channel::<MainThreadTask>();
    let mut buffered_tasks = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(buffered) = gate.attach(live_tx.clone()) {
            buffered_tasks.extend(buffered.main_thread_tasks);
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    }
    // The task may arrive either in `buffered_tasks` (before `attach`) or on `live_rx` (after `attach`).
    if buffered_tasks.is_empty() {
        buffered_tasks.push(
            live_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("main thread task delivered"),
        );
    }
    for task in buffered_tasks {
        task.run();
    }
    let observed_tid = done_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("task completion");
    assert_eq!(observed_tid, main_tid);

    // Phase 2: Closed gate drops incoming tasks cleanly without hanging.
    let closed_gate = preboot::MountGate::<mpsc::Sender<MainThreadTask>>::new_buffering();
    closed_gate.close();
    let (err_tx, err_rx) = mpsc::channel::<bool>();
    *ON_START.lock().unwrap() = Some(Box::new(move || {
        nsh_core::element::spawn(async move {
            let outcome = nsh_core::element::run_on_main_thread(|| 1u32).await;
            let _ = err_tx.send(outcome.is_err());
        });
    }));
    let config2 = EngineConfig::new(nsh_core::element::Root::new::<ProbeApp>(|| ()));
    let engine2 = Engine::start(config2, || ApproxTextEngine, GateSink { gate: closed_gate })
        .expect("start engine2");
    assert!(
        err_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("closed gate resolved with Err")
    );
    drop(engine2);
    drop(engine);
}

#[test]
fn updater_relaunch_and_config_isolation_contracts() {
    let surface = read_repo_file("src/app/surface.rs");
    assert!(surface.contains("bundle.updater_config = Some(Default::default());"));
    assert!(surface.contains("bundle.with_relaunch("));
    assert!(surface.contains("await_engine_drop(Some(&host.data_directory()))"));

    let chunks = read_repo_file("src/app/chunks/mod.rs");
    assert!(chunks.contains("nsh_engine::updates::extensions_to_run("));
    assert!(chunks.contains("bundle.updater_config = Some(Default::default());"));
}

// ---------------------------------------------------------------------------
// 8. openFile UTF-8 sniffing (#9032), mailto (#8936), Photos.pickVideo (#8722)
// ---------------------------------------------------------------------------

#[test]
fn open_file_utf8_text_sniffing_handles_valid_truncated_nul_and_binary() {
    assert!(system::is_utf8_text(b""));
    assert!(system::is_utf8_text(
        b"fn main() { println!(\"hello\"); }\n"
    ));
    assert!(system::is_utf8_text("你好，鸿蒙！\n".as_bytes()));

    // A 3-byte UTF-8 character cut after 1 or 2 bytes at the 8192-byte prefix end is still text.
    let mut truncated = b"prefix ".to_vec();
    truncated.extend_from_slice(&"鸿".as_bytes()[..2]);
    assert!(system::is_utf8_text(&truncated));

    // NUL byte or invalid UTF-8 sequence is binary.
    assert!(!system::is_utf8_text(b"hello\0world"));
    assert!(!system::is_utf8_text(&[0xFF, 0xFE, 0x00, 0x41]));
    assert!(!system::is_utf8_text(b"\x80\x81invalid"));
}

#[test]
fn open_file_mime_candidates_route_text_and_typescript_safely() {
    // Unknown extension + UTF-8 text -> text/plain + general.plain-text
    assert_eq!(
        system::open_path_mime_candidates(Path::new("/tmp/README"), true),
        vec!["text/plain", "general.plain-text"]
    );
    assert_eq!(
        system::open_path_mime_candidates(Path::new("/tmp/main.rs"), true),
        vec!["text/plain", "general.plain-text"]
    );

    // TypeScript `.ts` text must NOT be routed as `video/mp2t`!
    let ts_text = system::open_path_mime_candidates(Path::new("/tmp/app.ts"), true);
    assert!(!ts_text.iter().any(|t| t.starts_with("video/")));
    assert!(ts_text.iter().any(|t| t == "text/plain"));
    assert!(ts_text.iter().any(|t| t == "general.plain-text"));

    // Binary PDF keeps `application/pdf` without `text/plain`.
    assert_eq!(
        system::open_path_mime_candidates(Path::new("/tmp/doc.pdf"), false),
        vec!["application/pdf"]
    );

    // Binary unknown extension yields empty list (falls straight to untyped viewData).
    assert!(system::open_path_mime_candidates(Path::new("/tmp/blob.bin"), false).is_empty());
}

#[test]
fn mailto_outgoing_fallback_tries_send_to_data() {
    let host = read_repo_file("arkts/src/main/ets/core/NshHost.ets");
    assert!(host.contains("ohos.want.action.sendToData"));
    assert!(host.contains("/^mailto:/i.test(url)"));
}

#[cfg(unix)]
#[test]
fn photos_pick_video_maps_unlinked_temp_file_handles_empty_cancel_and_enospc() {
    assert_eq!(
        photos::PhotosErrorKind::from_wire(Some(13_900_025), None, Some("disk full"), "fallback"),
        photos::PhotosErrorKind::NoSpace("disk full".into())
    );
    assert_eq!(
        photos::PhotosErrorKind::from_wire(None, Some("enospc"), Some("no space"), "fallback"),
        photos::PhotosErrorKind::NoSpace("no space".into())
    );

    // Orientation swaps dimensions for 90 / 270 / EXIF 5..=8.
    assert_eq!(
        photos::normalize_asset_dimensions(1920, 1080, 90),
        (1080, 1920)
    );
    assert_eq!(
        photos::normalize_asset_dimensions(1920, 1080, 270),
        (1080, 1920)
    );
    assert_eq!(
        photos::normalize_asset_dimensions(1920, 1080, 180),
        (1920, 1080)
    );

    let dir =
        std::env::temp_dir().join(format!("nsh-ohos-picked-video-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);

    // Non-empty video stream -> mmap'd ImageData with exact bytes and 0 leftover files.
    let video_bytes: Vec<u8> = (0..150_000u32).map(|i| (i % 253) as u8).collect();
    let cancelled = AtomicBool::new(false);
    let mut cursor = std::io::Cursor::new(video_bytes.clone());
    let data = photos::copy_and_map_picked_video(&mut cursor, &dir, &cancelled)
        .expect("copy_and_map")
        .expect("not cancelled");
    assert_eq!(data.bytes(), video_bytes.as_slice());
    let leftover: Vec<_> = fs::read_dir(&dir).expect("read dir").collect();
    assert!(
        leftover.is_empty(),
        "temp video file must be unlinked immediately"
    );

    // 0-byte file -> empty ImageData without failing mmap.
    let mut empty = std::io::Cursor::new(Vec::<u8>::new());
    let empty_data = photos::copy_and_map_picked_video(&mut empty, &dir, &cancelled)
        .expect("empty copy")
        .expect("not cancelled");
    assert!(empty_data.is_empty());

    // Real file descriptor seeked to EOF or mid-file (mirroring AVMetadataExtractor
    // advancing a shared kernel file offset before PickedDescriptor::retain) must
    // rewind to byte 0 instead of returning 0 bytes or truncated content.
    #[cfg(unix)]
    {
        use std::{
            io::{Seek as _, SeekFrom, Write as _},
            os::fd::AsRawFd as _,
        };
        let src_path = dir.join("real-source.mp4");
        fs::create_dir_all(&dir).expect("create dir");
        {
            let mut out = fs::File::create(&src_path).expect("create source video");
            out.write_all(&video_bytes).expect("write source video");
        }
        for seek_pos in [SeekFrom::End(0), SeekFrom::Start(1234)] {
            let mut src = fs::File::open(&src_path).expect("open source video");
            src.seek(seek_pos).expect("advance source fd");
            let handle =
                system::retain_picked_fd(src.as_raw_fd(), "clip.mp4".into()).expect("retain fd");
            drop(src);
            let mut dup_file = handle.into_file();
            let copied = photos::copy_and_map_picked_video(&mut dup_file, &dir, &cancelled)
                .expect("copy from seeked fd")
                .expect("not cancelled");
            assert_eq!(copied.bytes(), video_bytes.as_slice());
        }

        // All other PickedHandle readers (read_picked_files, read_picked_images_with)
        // must also rewind EOF-seeked descriptors cleanly.
        let mut src = fs::File::open(&src_path).expect("open for file pick");
        src.seek(SeekFrom::End(0)).expect("seek to EOF");
        let handle = system::retain_picked_fd(src.as_raw_fd(), "doc.bin".into()).expect("retain");
        let files =
            system::read_picked_files(vec![handle], &nsh_core::picker::FilePickRequest::default());
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].data.bytes(), video_bytes.as_slice());

        src.seek(SeekFrom::End(0)).expect("seek to EOF again");
        let img_handle =
            system::retain_picked_fd(src.as_raw_fd(), "pic.png".into()).expect("retain");
        let imgs = system::read_picked_images_with(
            vec![img_handle],
            &nsh_core::picker::PickRequest::default(),
            |bytes, name, _| {
                let mut picked = nsh_core::picker::PickedFile::default();
                picked.name = name.to_owned();
                picked.data = bytes.into();
                Some(picked)
            },
        );
        assert_eq!(imgs.len(), 1);
        assert_eq!(imgs[0].data.bytes(), video_bytes.as_slice());

        let _ = fs::remove_file(&src_path);
    }

    // Cancelled copy -> returns Ok(None) and leaves no file on disk.
    cancelled.store(true, Ordering::Release);
    let mut cursor2 = std::io::Cursor::new(vec![1u8; 4096]);
    assert!(
        photos::copy_and_map_picked_video(&mut cursor2, &dir, &cancelled)
            .expect("cancelled ok")
            .is_none()
    );
    let leftover2: Vec<_> = fs::read_dir(&dir).expect("read dir").collect();
    assert!(leftover2.is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn post_audit_services_contracts_and_clipboard_utf8_truncation() {
    // 1. Live Node execution of NativeClipboard.ets `sanitizeStagedFilename`:
    //    astral emoji must truncate by UTF-8 code points (<= 200 bytes) without lone surrogates.
    let script = r#"
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { stripTypeScriptTypes } = require('node:module');

const clipSrc = fs.readFileSync('arkts/src/main/ets/features/NativeClipboard.ets', 'utf8');
const start = clipSrc.indexOf('function sanitizeStagedFilename(');
const end = clipSrc.indexOf('function pathToFileUrl(');
assert.ok(start >= 0 && end > start);
const sanitize = new Function(
  stripTypeScriptTypes(clipSrc.slice(start, end)) + '\nreturn sanitizeStagedFilename;'
)();

// 60 four-byte emoji = 240 UTF-8 bytes; must truncate cleanly to 50 emoji = 200 bytes
// with zero lone surrogates so encodeURIComponent never throws URIError.
const emojis = '😀'.repeat(60);
const out = sanitize('file://media/' + encodeURIComponent(emojis), 'fallback');
assert.equal(Buffer.byteLength(out, 'utf8'), 200);
assert.equal([...out].length, 50);
assert.doesNotThrow(() => encodeURIComponent(out));

// 199 ASCII bytes + one 4-byte emoji -> 199 bytes (must not split surrogate pair).
const edge = 'a'.repeat(199) + '😀';
const outEdge = sanitize('file://media/' + encodeURIComponent(edge), 'fallback');
assert.equal(outEdge, 'a'.repeat(199));
assert.doesNotThrow(() => encodeURIComponent(outEdge));

// 2. NativeNotifications.ets: FIFO serialization queue, UTF-8 1024-byte key compaction,
//    and bounded slot-indexed requestCode keys (< 64 bytes, collision-free).
const notifSrc = fs.readFileSync('arkts/src/main/ets/features/NativeNotifications.ets', 'utf8');
assert.ok(notifSrc.includes('private enqueue<T>('), 'NativeNotifications must serialize show/cancel/cancelAll');
assert.ok(notifSrc.includes('this.wantRequestCode(`${numId}:b`)'), 'body requestCode must key by compact numeric id');
assert.ok(notifSrc.includes('this.wantRequestCode(`${numId}:a:${i}`)'), 'action requestCode must key by bounded slot index');
const keyStart = notifSrc.indexOf('const MAX_PREF_KEY_BYTES = 1024;');
const fnvStart = notifSrc.indexOf('function fnv1a64Hex(');
const keyEnd = notifSrc.indexOf('function lookupNotificationId(');
assert.ok(keyStart >= 0 && fnvStart > keyStart && keyEnd > fnvStart);
const prefNotificationIdKey = new Function(
  stripTypeScriptTypes(
    notifSrc.slice(keyStart, notifSrc.indexOf('\n', keyStart) + 1) +
    notifSrc.slice(fnvStart, keyEnd)
  ) + '\nreturn prefNotificationIdKey;'
)();
assert.equal(prefNotificationIdKey('a'.repeat(600)), 'id:' + 'a'.repeat(600));
assert.equal(prefNotificationIdKey('a'.repeat(1021)), 'id:' + 'a'.repeat(1021));
assert.ok(prefNotificationIdKey('a'.repeat(1022)).startsWith('idh:'));
assert.equal(prefNotificationIdKey('界'.repeat(340)), 'id:' + '界'.repeat(340));
assert.ok(prefNotificationIdKey('界'.repeat(341)).startsWith('idh:'));
assert.ok(Buffer.byteLength(prefNotificationIdKey('界'.repeat(341)), 'utf8') <= 1024);
assert.ok(prefNotificationIdKey('😀'.repeat(256)).startsWith('idh:'));

// 3. NativePhotos.ets: pickVideo uses a dedicated metadata fd with offset/length,
//    rewinds the delivered fd, and always delivers a terminal reply in finally.
const photosSrc = fs.readFileSync('arkts/src/main/ets/features/NativePhotos.ets', 'utf8');
assert.ok(photosSrc.includes('sendReply({ cancelled: true });'), 'pickVideo finally must send terminal cancelled reply');
assert.equal(photosSrc.includes('fs.openSync('), false, 'NativePhotos must remain async fs.open only');

const pickVideoStart = photosSrc.indexOf('  async pickVideo(');
const pickVideoEnd = photosSrc.indexOf('  close(): void {', pickVideoStart);
assert.ok(pickVideoStart >= 0 && pickVideoEnd > pickVideoStart);
const runPickVideoBody = photosSrc.slice(pickVideoStart, pickVideoEnd);

// Execute runPickVideo in Node with mock fs + media.AVMetadataExtractor that advances its fd to EOF.
const openFiles = [];
const closedFds = [];
let nextFd = 100;
let extractorSrc = null;
let extractorCreateCalls = 0;
let cancelDuringStat = false;
const deliveredReplies = [];

const MockPhotoHost = new Function(
  'photoAccessHelper',
  'fs',
  'media',
  'parseMetaNumber',
  'videoNameFromUri',
  'extractErrorCode',
  'classifyErrorKind',
  'extractErrorMessage',
  stripTypeScriptTypes(
    'class MockPhotos {\n' +
    runPickVideoBody +
    '\n}'
  ) + '\nreturn MockPhotos;'
)(
  {
    PhotoViewPicker: class {
      async select() { return { photoUris: ['file://media/Photo/1/clip.mp4'] }; }
    },
    PhotoSelectOptions: class {},
    PhotoViewMIMETypes: { VIDEO_TYPE: 'VIDEO' },
  },
  {
    OpenMode: { READ_ONLY: 0 },
    WhenceType: { SEEK_SET: 0 },
    async open() {
      const f = { fd: nextFd++, offset: 0, size: 2246 };
      openFiles.push(f);
      return f;
    },
    async stat(fd) {
      if (cancelDuringStat) {
        cancelDuringStat();
      }
      const f = openFiles.find((x) => x.fd === fd);
      return { size: f ? f.size : 0 };
    },
    lseek(fd, off) {
      const f = openFiles.find((x) => x.fd === fd);
      if (f) f.offset = off;
      return off;
    },
    async close(f) { closedFds.push(f.fd); },
    closeSync(f) { closedFds.push(f.fd); },
  },
  {
    async createAVMetadataExtractor() {
      extractorCreateCalls += 1;
      return {
        set fdSrc(v) { extractorSrc = v; },
        async fetchMetadata() {
          const f = openFiles.find((x) => x.fd === extractorSrc.fd);
          if (f) f.offset = f.size; // Simulate real HarmonyOS AVMetadataExtractor advancing to EOF
          return { videoWidth: '64', videoHeight: '64', duration: '1000', mimeType: 'video/mp4' };
        },
        async release() {},
      };
    },
  },
  (v) => Number(v) || 0,
  () => 'clip.mp4',
  () => 0,
  () => 'failed',
  (_e, d) => d,
);

// 4. NativeNotifications.ets: pre-check isNotificationEnabled and suppress 1600004/1600005/1600014/1600020
//    without leaking largeIcon or emitting system service errors; unexpected preflight errors propagate;
//    cancel ignores 1600007.
const notifHelpersStart = notifSrc.indexOf('const ERR_NOTIFICATION_DISABLED');
const notifHelpersEnd = notifSrc.indexOf('interface PendingNotificationPress');
assert.ok(notifHelpersStart >= 0 && notifHelpersEnd > notifHelpersStart);
const notifClassStart = notifSrc.indexOf('  async show(');
const notifClassEnd = notifSrc.indexOf('  async cancelAll(', notifClassStart);
assert.ok(notifClassStart >= 0 && notifClassEnd > notifClassStart);

let notifEnabled = false;
let preflightErr = null;
let publishErr = null;
let cancelErr = null;
let publishCalls = 0;
let wantAgentCalls = 0;
let pixelMapCreates = 0;
let pixelMapReleases = 0;

const MockNotifHost = new Function(
  'notification',
  'wantAgent',
  'image',
  'PARAM_ID',
  'PARAM_ACTION',
  'PARAM_MARK',
  'MAX_ACTION_BUTTONS',
  'MAX_POSITIVE_INT32',
  'prefNotificationIdKey',
  'prefNotificationMarkedKey',
  stripTypeScriptTypes(
    notifSrc.slice(notifHelpersStart, notifHelpersEnd) +
    '\nclass MockNotif {\n' +
    '  constructor() { this.queue = Promise.resolve(); this.mark = "m"; this.context = { abilityInfo: { bundleName: "b", name: "a" } }; this.store = new Map(); this.settings = { getSync: (k, d) => this.store.has(k) ? this.store.get(k) : d, putSync: (k, v) => this.store.set(k, v), flush: () => Promise.resolve() }; }\n' +
    '  enqueue(work) { const next = this.queue.then(work, work); this.queue = next.then(() => {}, () => {}); return next; }\n' +
    notifSrc.slice(notifClassStart, notifClassEnd) +
    '\n}'
  ) + '\nreturn MockNotif;'
)(
  {
    SlotType: { OTHER_TYPES: 0, SERVICE_INFORMATION: 1 },
    ContentType: { NOTIFICATION_CONTENT_BASIC_TEXT: 0 },
    async isNotificationEnabled() {
      if (preflightErr) throw preflightErr;
      return notifEnabled;
    },
    async publish() { publishCalls += 1; if (publishErr) throw publishErr; },
    async cancel() { if (cancelErr) throw cancelErr; },
  },
  {
    OperationType: { START_ABILITY: 1 },
    WantAgentFlags: { UPDATE_PRESENT_FLAG: 1 },
    async getWantAgent() { wantAgentCalls += 1; return {}; },
  },
  {
    PixelMapFormat: { RGBA_8888: 3 },
    AlphaType: { PREMUL: 2 },
    async createPixelMap() {
      pixelMapCreates += 1;
      return { async release() { pixelMapReleases += 1; } };
    },
  },
  'nsh.notification',
  'nsh.notificationAction',
  'nsh.notificationMark',
  2,
  0x7fffffff,
  (n) => 'id:' + n,
  (n) => 'mk:' + n,
);

(async () => {
  const photos = Object.assign(new MockPhotoHost(), {
    closed: false,
    activeRequests: new Set(),
    cancelledRequests: new Set(),
    beginInFlight: () => {},
    endInFlight: () => {},
    isRequestCancelled(id) { return this.cancelledRequests.has(id); },
  });
  await photos.pickVideo(1, (reply) => {
    const delivered = openFiles.find((x) => x.fd === reply.fd);
    deliveredReplies.push({ reply, offsetAtDelivery: delivered ? delivered.offset : -1 });
  });
  assert.equal(openFiles.length, 2, 'pickVideo must open separate FDs for delivery and metadata');
  assert.equal(extractorCreateCalls, 1);
  assert.notEqual(extractorSrc.fd, deliveredReplies[0].reply.fd, 'extractor must not share delivered fd');
  assert.deepEqual(extractorSrc, { fd: openFiles[1].fd, offset: 0, length: 2246 });
  assert.equal(deliveredReplies[0].offsetAtDelivery, 0, 'delivered fd must be at offset 0');
  assert.equal(deliveredReplies[0].reply.width, 64);
  assert.ok(closedFds.includes(openFiles[0].fd) && closedFds.includes(openFiles[1].fd), 'both FDs must be closed');

  // Cancellation during metaFile stat must skip AVMetadataExtractor, close both FDs, and send terminal cancelled reply.
  const cancelledReplies = [];
  cancelDuringStat = () => { photos.cancelledRequests.add(2); };
  await photos.pickVideo(2, (reply) => cancelledReplies.push(reply));
  cancelDuringStat = false;
  assert.equal(extractorCreateCalls, 1, 'cancelled request must not create AVMetadataExtractor');
  assert.deepEqual(cancelledReplies, [{ cancelled: true }]);
  assert.ok(closedFds.includes(openFiles[2].fd) && closedFds.includes(openFiles[3].fd), 'cancelled pick must close both FDs');

  const notif = new MockNotifHost();
  const icon = new Uint8Array(4);
  // 1) Disabled pre-check returns { shown: false } without creating WantAgent/PixelMap/publish.
  notifEnabled = false;
  assert.deepEqual(await notif.show('n1', 'T', 'B', false, undefined, icon, 1, 1), { shown: false });
  assert.equal(publishCalls, 0);
  assert.equal(wantAgentCalls, 0);
  assert.equal(pixelMapCreates, 0);

  // 1b) Suppressed preflight error (1600004) returns { shown: false }, while unexpected preflight
  //     error (1600003) propagates instead of silently masking a service failure.
  preflightErr = { code: 1600004, message: 'Notification disabled' };
  assert.deepEqual(await notif.show('n1b', 'T', 'B', false, undefined, icon, 1, 1), { shown: false });
  preflightErr = { code: 1600003, message: 'Failed to connect to service' };
  await assert.rejects(() => notif.show('n1c', 'T', 'B', false, undefined, icon, 1, 1));
  preflightErr = null;

  // 2) Mid-flight 1600004 Notification disabled returns { shown: false } and releases largeIcon.
  notifEnabled = true;
  publishErr = { code: 1600004, message: 'Notification disabled' };
  assert.deepEqual(await notif.show('n2', 'T', 'B', false, undefined, icon, 1, 1), { shown: false });
  assert.equal(pixelMapCreates, 1);
  assert.equal(pixelMapReleases, 1);

  // 3) Unexpected error still releases largeIcon and rethrows.
  publishErr = { code: 1600001, message: 'Internal error' };
  await assert.rejects(() => notif.show('n3', 'T', 'B', false, undefined, icon, 1, 1));
  assert.equal(pixelMapCreates, 2);
  assert.equal(pixelMapReleases, 2);

  // 4) cancel skips never-posted IDs without allocating, ignores 1600007 not-found on
  //    existing IDs, and rethrows unexpected errors on existing IDs.
  await notif.cancel('never-posted');
  assert.equal(notif.store.has('id:never-posted'), false);
  cancelErr = { code: 1600007, message: 'The notification does not exist' };
  await notif.cancel('n2');
  cancelErr = { code: 1600001, message: 'Internal error' };
  await assert.rejects(() => notif.cancel('n2'));
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
"#;
    let output = std::process::Command::new("node")
        .arg("-e")
        .arg(script)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run node for post-audit services ArkTS checks");
    assert!(
        output.status.success(),
        "post-audit services ArkTS check failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );

    // 4. Rust source contracts for OTA grant ceiling, Relaunch generation guard,
    //    dev updater_config isolation, header-only restricted audio, and Photos guard lifetime.
    let surface_rs =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app/surface.rs"))
            .unwrap();
    assert!(surface_rs.contains("if granted.is_some() {\n            app.grant(granted);"));
    assert!(surface_rs.contains("self.generation.load(Ordering::Acquire) != generation"));

    let dev_rs =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/app/dev.rs")).unwrap();
    assert!(dev_rs.contains("bundle.updater_config = Some(Default::default());"));

    let audio_rs = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/services/audio.rs"
    ))
    .unwrap();
    assert!(audio_rs.contains("nsh-audio-check"));
    assert!(audio_rs.contains("resolve_hls_playlist_url"));
    assert!(audio_rs.contains("RestrictedAudioRelay::start"));
    assert!(audio_rs.contains("restricts_hosts"));
    assert!(!audio_rs.contains("Executor::fetch"));

    let video_rs = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/media/video/player.rs"
    ))
    .unwrap();
    assert!(video_rs.contains("restricts_hosts"));

    let photos_rs = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/services/photos/mod.rs"
    ))
    .unwrap();
    assert!(photos_rs.contains("cancel_pick_video_request"));

    // 5. VideoMailbox::wait_and_take_opt(None) blocks until a command arrives without spinning.
    let mailbox = std::sync::Arc::new(crate::video_mailbox::VideoMailbox::<TestWindow>::new());
    let worker_box = mailbox.clone();
    let handle = std::thread::spawn(move || worker_box.wait_and_take_opt(None));
    std::thread::sleep(std::time::Duration::from_millis(15));
    mailbox.set_background(true);
    let batch = handle.join().expect("worker wakes on background command");
    assert_eq!(batch.background, Some(true));
}

#[test]
fn restricted_audio_relay_single_fetch_redirects_and_host_policy() {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::{
            Arc, Mutex,
            atomic::{AtomicUsize, Ordering},
        },
    };

    use nsh_core::access::Capabilities;
    use nsh_engine::Policy;

    let caps = |hosts: &[&str]| {
        Capabilities::from_json(&serde_json::json!({
            "network": { "hosts": hosts }
        }))
        .expect("valid capabilities")
    };
    let make_access = |declared: Capabilities, granted: Option<Capabilities>| {
        Policy {
            harden: true,
            declared: Some(declared),
            granted,
        }
        .access()
    };

    // 4. App with wildcard network hosts ("*") does not restrict hosts and bypasses the relay.
    let wildcard = make_access(caps(&["*"]), None);
    assert!(!crate::net::restricts_hosts(&wildcard));
    let restricted = make_access(caps(&["127.0.0.1"]), None);
    assert!(crate::net::restricts_hosts(&restricted));
    let granted_narrows = make_access(caps(&["*"]), Some(caps(&["127.0.0.1"])));
    assert!(crate::net::restricts_hosts(&granted_narrows));

    // Helper: spawn a minimal single-accept (or multi-accept) local HTTP server counting hits.
    let spawn_server = |responses: Vec<String>| -> (u16, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_bg = Arc::clone(&hits);
        std::thread::spawn(move || {
            for response in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                hits_bg.fetch_add(1, Ordering::AcqRel);
                let mut req = [0u8; 2048];
                let _ = stream.read(&mut req);
                let _ = stream.write_all(response.as_bytes());
                let _ = stream.flush();
            }
        });
        (port, hits)
    };

    let fetch_relay = |url: &str| -> (u16, Vec<u8>) {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .build()
            .into();
        let mut resp = agent.get(url).call().expect("call relay");
        let status = resp.status().as_u16();
        let body = resp.body_mut().read_to_vec().expect("read relay body");
        (status, body)
    };

    // 1. Non-redirecting sound in a host-restricted app hits the upstream server strictly ONCE.
    let (single_port, single_hits) = spawn_server(vec![
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: 9\r\nConnection: close\r\n\r\nONCEAUDIO"
            .to_owned(),
    ]);
    let relay1 = crate::audio_relay::RestrictedAudioRelay::start(
        format!("http://127.0.0.1:{single_port}/once.mp3"),
        Arc::new(make_access(caps(&["127.0.0.1"]), None)),
        crate::net::SystemProxy::none(),
        Box::new(|err| panic!("unexpected redirect error: {err}")),
    )
    .expect("start relay 1");
    let (status1, body1) = fetch_relay(relay1.url());
    assert_eq!(status1, 200);
    assert_eq!(body1, b"ONCEAUDIO");
    assert_eq!(
        single_hits.load(Ordering::Acquire),
        1,
        "single-use audio URL must only be requested once"
    );
    relay1.cancel();

    // 2. Redirect to another granted host validates media_redirect and hits each hop ONCE.
    let (target_port, target_hits) = spawn_server(vec![
        "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: 10\r\nConnection: close\r\n\r\nFINALAUDIO"
            .to_owned(),
    ]);
    let (jump_port, jump_hits) = spawn_server(vec![format!(
        "HTTP/1.1 302 Found\r\nLocation: http://localhost:{target_port}/final.mp3\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )]);
    let relay2 = crate::audio_relay::RestrictedAudioRelay::start(
        format!("http://127.0.0.1:{jump_port}/start"),
        Arc::new(make_access(caps(&["127.0.0.1", "localhost"]), None)),
        crate::net::SystemProxy::none(),
        Box::new(|err| panic!("unexpected redirect error: {err}")),
    )
    .expect("start relay 2");
    let (status2, body2) = fetch_relay(relay2.url());
    assert_eq!(status2, 200);
    assert_eq!(body2, b"FINALAUDIO");
    assert_eq!(jump_hits.load(Ordering::Acquire), 1);
    assert_eq!(target_hits.load(Ordering::Acquire), 1);
    relay2.cancel();

    // 3. Redirect to an ungranted host is blocked BEFORE contacting the ungranted host (0 hits!)
    //    and fires the redirect error callback (mapped to AudioError::Network).
    let (blocked_port, blocked_hits) = spawn_server(vec![
        "HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nSECRET".to_owned(),
    ]);
    let (evil_jump_port, evil_jump_hits) = spawn_server(vec![format!(
        "HTTP/1.1 302 Found\r\nLocation: http://localhost:{blocked_port}/secret.mp3\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )]);
    let reported_error = Arc::new(Mutex::new(None::<String>));
    let err_slot = Arc::clone(&reported_error);
    let relay3 = crate::audio_relay::RestrictedAudioRelay::start(
        format!("http://127.0.0.1:{evil_jump_port}/start"),
        Arc::new(make_access(caps(&["127.0.0.1"]), None)),
        crate::net::SystemProxy::none(),
        Box::new(move |msg| {
            *err_slot.lock().unwrap() = Some(msg);
        }),
    )
    .expect("start relay 3");
    let (status3, _body3) = fetch_relay(relay3.url());
    assert_eq!(status3, 403);
    assert_eq!(evil_jump_hits.load(Ordering::Acquire), 1);
    assert_eq!(
        blocked_hits.load(Ordering::Acquire),
        0,
        "ungranted redirect target must never be contacted"
    );
    assert!(
        reported_error
            .lock()
            .unwrap()
            .as_deref()
            .is_some_and(|m| m.contains("not granted")),
        "redirect failure callback must report capability denial"
    );
    relay3.cancel();

    // 5. Redirect setting `Set-Cookie` preserves cookies across a subsequent `Range` connection.
    let cookie_listener = TcpListener::bind("127.0.0.1:0").expect("bind cookie server");
    let cookie_port = cookie_listener.local_addr().unwrap().port();
    let cookie_hits = Arc::new(AtomicUsize::new(0));
    let cookie_hits_bg = Arc::clone(&cookie_hits);
    std::thread::spawn(move || {
        for _ in 0..3 {
            let Ok((mut stream, _)) = cookie_listener.accept() else {
                break;
            };
            cookie_hits_bg.fetch_add(1, Ordering::AcqRel);
            let mut req_buf = [0u8; 4096];
            let n = stream.read(&mut req_buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&req_buf[..n]);
            let first_line = req.lines().next().unwrap_or("");
            let has_cookie = req
                .lines()
                .any(|l| l.to_ascii_lowercase().starts_with("cookie:") && l.contains("sid=abc123"));
            let has_range = req
                .lines()
                .any(|l| l.to_ascii_lowercase().starts_with("range:") && l.contains("bytes=4-"));
            let resp = if first_line.starts_with("GET /start ") {
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{cookie_port}/track.mp3\r\nSet-Cookie: sid=abc123; Path=/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
            } else if first_line.starts_with("GET /track.mp3 ") && has_cookie && has_range {
                "HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mpeg\r\nContent-Range: bytes 4-9/10\r\nContent-Length: 6\r\nConnection: close\r\n\r\nRANGE!"
                    .to_owned()
            } else if first_line.starts_with("GET /track.mp3 ") && has_cookie {
                "HTTP/1.1 200 OK\r\nContent-Type: audio/mpeg\r\nContent-Length: 10\r\nConnection: close\r\n\r\n0123RANGE!"
                    .to_owned()
            } else {
                "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_owned()
            };
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });
    let relay4 = crate::audio_relay::RestrictedAudioRelay::start(
        format!("http://127.0.0.1:{cookie_port}/start"),
        Arc::new(make_access(caps(&["127.0.0.1"]), None)),
        crate::net::SystemProxy::none(),
        Box::new(|err| panic!("unexpected redirect error: {err}")),
    )
    .expect("start relay 4");
    let (status4a, body4a) = fetch_relay(relay4.url());
    assert_eq!(status4a, 200);
    assert_eq!(body4a, b"0123RANGE!");
    // Second connection with Range: bytes=4- hits cached /track.mp3 WITH sid=abc123 cookie!
    let range_agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .build()
        .into();
    let mut range_resp = range_agent
        .get(relay4.url())
        .header("Range", "bytes=4-")
        .call()
        .expect("call relay range");
    assert_eq!(range_resp.status().as_u16(), 206);
    assert_eq!(range_resp.body_mut().read_to_vec().unwrap(), b"RANGE!");
    // 1 hit to /start + 1 initial hit to /track.mp3 + 1 range hit to /track.mp3 = 3 hits total.
    assert_eq!(cookie_hits.load(Ordering::Acquire), 3);
    relay4.cancel();

    // 6. HTTPS-origin or Secure cookies are NOT sent on HTTP downgrade on the same host.
    let https_cookie =
        crate::audio_relay::parse_set_cookie("https://cdn.example.com/start", "tok=secret; Path=/")
            .expect("parse https cookie");
    assert!(https_cookie.secure_only);
    assert_eq!(
        crate::audio_relay::format_cookie_header(
            "https://cdn.example.com/audio.mp3",
            Some("cdn.example.com"),
            std::slice::from_ref(&https_cookie),
        )
        .as_deref(),
        Some("tok=secret")
    );
    assert_eq!(
        crate::audio_relay::format_cookie_header(
            "http://cdn.example.com/audio.mp3",
            Some("cdn.example.com"),
            std::slice::from_ref(&https_cookie),
        ),
        None,
        "HTTPS cookie must not be sent over plain HTTP"
    );
    let secure_flag_cookie = crate::audio_relay::parse_set_cookie(
        "http://cdn.example.com/start",
        "s=1; Secure; HttpOnly",
    )
    .expect("parse Secure cookie");
    assert!(secure_flag_cookie.secure_only);
    assert_eq!(
        crate::audio_relay::format_cookie_header(
            "http://cdn.example.com/audio.mp3",
            Some("cdn.example.com"),
            std::slice::from_ref(&secure_flag_cookie),
        ),
        None
    );

    // 7. `is_hls_playlist_url` checks only the path extension, never query strings.
    assert!(crate::audio_relay::is_hls_playlist_url(
        "https://cdn.example.com/live/stream.m3u8?token=abc"
    ));
    assert!(crate::audio_relay::is_hls_playlist_url(
        "https://cdn.example.com/live/stream.M3U"
    ));
    assert!(!crate::audio_relay::is_hls_playlist_url(
        "https://cdn.example.com/track.mp3?m3u8=false"
    ));
}

#[test]
fn pre_upgrade_markless_notification_tap_and_clipboard_limits_in_node() {
    let script = r#"
const assert = require('node:assert/strict');
const fs = require('node:fs');
const { stripTypeScriptTypes } = require('node:module');

// A. NativeNotifications.ets: pre-0.12.0 markless notification works once even after
//    "mark" is initialized, while a second markless tap and unknown forged Wants fail.
const notifSrc = fs.readFileSync('arkts/src/main/ets/features/NativeNotifications.ets', 'utf8');
const bodyStart = notifSrc.indexOf('const PREFS_NAME =');
assert.ok(bodyStart >= 0);
const strippedNotif = stripTypeScriptTypes(
  notifSrc
    .slice(bodyStart)
    .replaceAll('export function ', 'function ')
    .replaceAll('export class ', 'class ')
);

const storeMap = new Map([['id:legacy', 7], ['id:legacy-suppressed', 8], ['id:legacy-action', 9], ['id:legacy-cancel', 10]]);
const delivered = [];
let publishShouldFail = null;
const canceledCalls = [];
const mockPrefs = {
  getPreferencesSync: () => ({
    getSync: (k, d) => (storeMap.has(k) ? storeMap.get(k) : d),
    putSync: (k, v) => storeMap.set(k, v),
    flush: async () => {},
  }),
};
const mockNotification = {
  isNotificationEnabled: async () => true,
  publish: async () => { if (publishShouldFail) throw publishShouldFail; },
  cancel: async (id, label) => { canceledCalls.push({ id, label }); },
  cancelAll: async () => {},
  SlotType: { OTHER_TYPES: 0, SERVICE_INFORMATION: 1 },
  ContentType: { NOTIFICATION_CONTENT_BASIC_TEXT: 0 },
};
const mockWantAgent = {
  getWantAgent: async () => ({}),
  OperationType: { START_ABILITY: 1 },
  WantAgentFlags: { UPDATE_PRESENT_FLAG: 1 },
};
const mockUtil = { generateRandomUUID: () => 'uuid-012-mark' };
const mockImage = {
  createPixelMap: async () => ({ release: async () => {} }),
  PixelMapFormat: { RGBA_8888: 3 },
  AlphaType: { PREMUL: 2 },
};

const notifMod = new Function(
  'preferences',
  'notification',
  'wantAgent',
  'util',
  'image',
  strippedNotif + '\nreturn { NativeNotifications, onNotificationWant, isNotificationWant };'
)(mockPrefs, mockNotification, mockWantAgent, mockUtil, mockImage);

const ctx = {
  abilityInfo: { bundleName: 'com.test.app', name: 'EntryAbility' },
  eventHub: { emit: () => {} },
};

// Initialize NativeNotifications (creates & persists "mark" = 'uuid-012-mark').
const driver = new notifMod.NativeNotifications(ctx);
driver.listen((reply) => delivered.push(reply));
assert.equal(storeMap.get('mark'), 'uuid-012-mark');

// 1) Pre-upgrade notification 'legacy' (in prefs as id:legacy=7, not yet marked) with no mark:
const legacyWant = { parameters: { 'nsh.notification': 'legacy' } };
assert.equal(notifMod.onNotificationWant(legacyWant, ctx), true);
assert.deepEqual(delivered, [{ pressed: 'legacy' }]);
// Parameters were cleared on first read:
assert.equal(legacyWant.parameters['nsh.notification'], '');
assert.equal(notifMod.isNotificationWant(legacyWant), false);

// 2) Second markless spoofed Want for 'legacy' is rejected (one-shot allowance consumed):
assert.equal(
  notifMod.onNotificationWant({ parameters: { 'nsh.notification': 'legacy' } }, ctx),
  false
);
assert.equal(delivered.length, 1);

// 3) Unknown / forged markless Want is rejected:
assert.equal(
  notifMod.onNotificationWant({ parameters: { 'nsh.notification': 'forged' } }, ctx),
  false
);
assert.equal(delivered.length, 1);

// 4) Markless Want carrying an action button is rejected even for a legacy ID
//    (pre-0.12.0 notifications never had action buttons):
assert.equal(
  notifMod.onNotificationWant(
    { parameters: { 'nsh.notification': 'legacy-action', 'nsh.notificationAction': 'reply' } },
    ctx
  ),
  false
);
assert.equal(delivered.length, 1);
assert.equal(storeMap.has('mk:legacy-action'), false);

// B. NativeClipboard.ets: directory warnings & MAX_STAGED_FILE_BYTES enforcement.
const clipSrc = fs.readFileSync('arkts/src/main/ets/features/NativeClipboard.ets', 'utf8');
assert.ok(clipSrc.includes('const MAX_STAGED_FILE_BYTES = 256 * 1024 * 1024;'));
assert.ok(clipSrc.includes('const MAX_STAGED_BATCH_BYTES = 512 * 1024 * 1024;'));
assert.ok(clipSrc.includes('skipping non-regular file or folder on clipboard'));

const clipFnStart = clipSrc.indexOf('const STAGED_CLIPBOARD_SUBDIR =');
const clipFnEnd = clipSrc.indexOf('interface PastedFileDescriptor');
assert.ok(clipFnStart >= 0 && clipFnEnd > clipFnStart);
const strippedClip = stripTypeScriptTypes(clipSrc.slice(clipFnStart, clipFnEnd));

const warns = [];
const unlinked = [];
const mockFs = {
  OpenMode: { READ_WRITE: 1, CREATE: 2, TRUNC: 4 },
  statSync: (p) => ({
    isDirectory: () => p.endsWith('/folder'),
    isFile: () => p.endsWith('/ok.txt'),
    size: 10,
    mtime: 0,
  }),
  openSync: () => ({ fd: 99 }),
  closeSync: () => {},
  unlinkSync: (p) => unlinked.push(p),
  read: async (_fd, buf, opts) => {
    const remaining = 200 - opts.offset;
    if (remaining <= 0) return 0;
    const chunk = Math.min(remaining, 80, opts.length);
    new Uint8Array(buf, 0, chunk).fill(65);
    return chunk;
  },
  write: async (_fd, _buf, opts) => opts.length,
};

const clipHelpers = new Function(
  'fs',
  'console',
  strippedClip + '\nreturn { localSandboxFileUrl, copyFdChunked };'
)(mockFs, { warn: (m) => warns.push(String(m)) });

(async () => {
  // cancel('never-posted') does NOT allocate an unmarked ID or call notification.cancel:
  await driver.cancel('never-posted');
  assert.equal(storeMap.has('id:never-posted'), false);
  assert.equal(canceledCalls.length, 0);

  // cancel('legacy-cancel') marks the legacy ID so subsequent markless taps are rejected:
  await driver.cancel('legacy-cancel');
  assert.equal(canceledCalls.length, 1);
  assert.deepEqual(canceledCalls[0], { id: 10, label: 'legacy-cancel' });
  assert.equal(storeMap.get('mk:legacy-cancel'), true);
  assert.equal(
    notifMod.onNotificationWant({ parameters: { 'nsh.notification': 'legacy-cancel' } }, ctx),
    false
  );

  // Suppressed publish (1600005) does NOT mark a still-visible pre-upgrade notification:
  publishShouldFail = { code: 1600005, message: 'Notification slot disabled' };
  assert.deepEqual(await driver.show('legacy-suppressed', 'T', 'B'), { shown: false });
  publishShouldFail = null;
  assert.equal(storeMap.has('mk:legacy-suppressed'), false);
  assert.equal(
    notifMod.onNotificationWant({ parameters: { 'nsh.notification': 'legacy-suppressed' } }, ctx),
    true
  );
  assert.deepEqual(delivered[1], { pressed: 'legacy-suppressed' });

  // 0.12.0 show('fresh') marks 'fresh' after publish succeeds so markless Wants are rejected,
  // while matching mark succeeds:
  await driver.show('fresh', 'Hi', 'Body');
  assert.equal(
    notifMod.onNotificationWant({ parameters: { 'nsh.notification': 'fresh' } }, ctx),
    false
  );
  assert.equal(
    notifMod.onNotificationWant(
      { parameters: { 'nsh.notification': 'fresh', 'nsh.notificationMark': 'uuid-012-mark' } },
      ctx
    ),
    true
  );
  assert.deepEqual(delivered[2], { pressed: 'fresh' });

  // Local sandbox directory remains readable (matching Rust fast path in clipboard.rs):
  const dirRes = clipHelpers.localSandboxFileUrl('file:///cache/folder', '/cache', '/files');
  assert.equal(dirRes, 'file:///cache/folder');
  assert.equal(warns.length, 0);

  // Sandbox regular file succeeds:
  const fileRes = clipHelpers.localSandboxFileUrl('file:///cache/ok.txt', '/cache', '/files');
  assert.equal(fileRes, 'file:///cache/ok.txt');

  // Streaming provider fd exceeding maxBytes aborts and unlinks partial destination:
  const copyRes = await clipHelpers.copyFdChunked(42, '/tmp/staged-big.bin', 100, () => true);
  assert.equal(copyRes.status, 'too-large');
  assert.ok(unlinked.includes('/tmp/staged-big.bin'));
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
"#;
    let output = std::process::Command::new("node")
        .arg("-e")
        .arg(script)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run node for notification migration & clipboard limit tests");
    assert!(
        output.status.success(),
        "Node test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
