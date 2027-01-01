//! `nsh test --attach` sends selectors to the running app. NSH's Worker
//! resolves them against the live model and waits off the ArkUI thread.
use super::Mounter;
use crate::{
    app::{
        environment::NshEnvironment,
        runtime::Runtime,
        surface::{Message, Queue},
        testing::{Host, Session},
    },
    test_input::{self, Touch, drag_and_hold},
};
use napi_ohos::threadsafe_function::ThreadsafeFunctionCallMode;
use nsh_core::{
    NodeId, ROOT_ID,
    geometry::{Bounds, Point, Points, Size},
};
use nsh_dev::{DevClient, protocol::TestStep};
use nsh_testing::{
    DragOptions,
    agent::{Agent, Key, Model, Native, SystemName, Worker},
};
use std::{
    sync::{Arc, Weak, mpsc},
    time::Duration,
};

pub(crate) fn start(
    queue: Weak<Queue>,
    token: u64,
    desktop: bool,
    client: Weak<DevClient>,
) -> std::io::Result<Arc<Session>> {
    let model = Arc::new(Model::default());
    let native = Attached {
        queue,
        token,
        desktop,
        model: model.clone(),
    };
    let worker = Worker::spawn(
        Agent::new(model.clone(), Box::new(native)),
        move |id, outcome| {
            if let Some(client) = client.upgrade() {
                client.step_done(id, outcome);
            }
        },
    )?;
    Ok(Arc::new(Session {
        model,
        host: Host::Attached(worker),
    }))
}

struct Attached {
    queue: Weak<Queue>,
    token: u64,
    desktop: bool,
    model: Arc<Model>,
}

impl Attached {
    fn ui<T: Send + 'static>(
        &self,
        run: impl FnOnce(&Runtime) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let queue = self
            .queue
            .upgrade()
            .ok_or("the development surface closed")?;
        let (tx, rx) = mpsc::channel();
        queue.call(
            Message::TestInput {
                token: self.token,
                run: Box::new(move |runtime| {
                    let _ = tx.send(run(runtime));
                }),
            },
            ThreadsafeFunctionCallMode::NonBlocking,
        );
        rx.recv()
            .map_err(|_| "the development app is not running")?
    }

    fn mount<T: Send + 'static>(
        &self,
        run: impl FnOnce(&mut Mounter) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        self.ui(move |runtime| runtime.test_mount(run))
    }

    // Native has infallible reads and actions. Report their failures through
    // the same model as the application's own errors.
    fn report<T: Default>(&self, result: Result<T, String>) -> T {
        result.unwrap_or_else(|error| {
            self.model.error(error);
            T::default()
        })
    }

    fn read<T: Default + Send + 'static>(
        &self,
        read: impl FnOnce(&Mounter) -> T + Send + 'static,
    ) -> T {
        self.report(self.mount(move |m| Ok(read(m))))
    }

    fn touch(&self, action: Touch, at: Point<Points>) -> Result<(), String> {
        self.mount(move |m| m.test_touch(action, at.x.0, at.y.0))
    }
}

fn bounds([x, y, w, h]: [f32; 4]) -> Bounds<Points> {
    Bounds::new(
        Point::new(Points(x), Points(y)),
        Size::new(Points(w), Points(h)),
    )
}

impl Native for Attached {
    fn target_window(&self, window: NodeId) -> Result<(), String> {
        self.mount(move |m| {
            if window == ROOT_ID || m.desktop.hosted_main_window == Some(window) {
                return Ok(());
            }
            Err("ERR_NSH_TEST_UNSUPPORTED: use hdc to drive a separate window".into())
        })
    }
    fn window_state(
        &self,
        window: NodeId,
    ) -> Result<Option<nsh_core::desktop::WindowState>, String> {
        self.mount(move |m| m.test_window_state(window))
    }
    fn bounds(&self, id: NodeId) -> Option<Bounds<Points>> {
        self.read(move |m| m.test_bounds(id).map(bounds))
    }
    fn layout_bounds(&self, id: NodeId) -> Option<Bounds<Points>> {
        self.read(move |m| m.test_layout_bounds_in_window(ROOT_ID, id).map(bounds))
    }
    fn text_bounds(&self, id: NodeId, start: u32, end: u32) -> Option<Bounds<Points>> {
        self.read(move |m| {
            m.test_text_bounds_in_window(ROOT_ID, id, start, end)
                .map(bounds)
        })
    }
    fn viewport(&self) -> Size<Points> {
        self.read(|m| {
            let frame = m.node(ROOT_ID).ok()?.frame.get();
            Some(Size::new(Points(frame.width), Points(frame.height)))
        })
        .unwrap_or_default()
    }
    fn native_header(&self) -> bool {
        !self.desktop
    }
    fn mouse(&self) -> bool {
        self.desktop
    }
    fn hover(&self, at: Point<Points>) -> Result<(), String> {
        self.mount(move |m| m.test_hover_at(ROOT_ID, at.x.0, at.y.0))
    }
    fn right_click(&self, at: Point<Points>) -> Result<(), String> {
        self.mount(move |m| m.test_right_click_at(ROOT_ID, at.x.0, at.y.0))
    }
    fn press(&self, at: Point<Points>) {
        self.long_press(at, nsh_testing::agent::FRAME);
    }
    fn long_press(&self, at: Point<Points>, hold: Duration) {
        self.report(self.touch(Touch::Down, at).and_then(|()| {
            std::thread::sleep(hold);
            self.drop_at(at)
        }));
    }
    fn scroll_room(&self, id: NodeId, horizontal: bool) -> Option<(Points, Points)> {
        self.read(move |m| {
            let node = m.node(id).ok()?;
            let [back, forward] = node
                .scroll
                .borrow()
                .as_ref()?
                .test_scroll_room(horizontal)?;
            Some((Points(back), Points(forward)))
        })
    }
    fn scroll_insets(&self, id: NodeId, horizontal: bool) -> (Points, Points) {
        let [start, end] = self.read(move |m| m.test_scroll_insets(id, horizontal));
        (Points(start), Points(end))
    }
    fn scroll(&self, at: Point<Points>, delta: Point<Points>) {
        let to = Point::new(at.x - delta.x, at.y - delta.y);
        self.report(
            self.drag_and_hold(at, to, DragOptions::default())
                .and_then(|()| {
                    // A scroll stops at its destination. A drag may fling on release.
                    std::thread::sleep(Duration::from_millis(
                        nsh_core::input::VELOCITY_WINDOW as u64,
                    ));
                    self.touch(Touch::Move, to)?;
                    self.drop_at(to)
                }),
        );
    }
    fn drag(
        &self,
        from: Point<Points>,
        to: Point<Points>,
        options: DragOptions,
    ) -> Result<(), String> {
        self.drag_and_hold(from, to, options)?;
        self.drop_at(to)
    }
    fn drag_and_hold(
        &self,
        from: Point<Points>,
        to: Point<Points>,
        options: DragOptions,
    ) -> Result<(), String> {
        drag_and_hold(from, to, options, |action, at| self.touch(action, at))
    }
    fn drop_at(&self, at: Point<Points>) -> Result<(), String> {
        self.touch(Touch::Up, at)
    }
    fn drop_files(&self, at: Point<Points>, uris: Vec<String>) -> Result<(), String> {
        self.mount(move |m| m.test_drop_files(ROOT_ID, at.x.0, at.y.0, uris))
    }
    fn focused(&self) -> Option<NodeId> {
        self.read(|m| m.focused_input().map(|(_, id)| id))
    }
    fn input_text(&self, id: NodeId) -> Option<String> {
        self.read(move |m| Some(m.node(id).ok()?.input.borrow().as_ref()?.test_text()))
    }
    fn type_text(&self, text: &str) {
        self.report(self.try_type_text(text));
    }
    fn try_type_text(&self, text: &str) -> Result<(), String> {
        let text = text.to_owned();
        self.mount(move |m| m.test_type(&text))
    }
    fn compose(&self, text: &str) -> Result<(), String> {
        let text = text.to_owned();
        self.mount(move |m| m.test_compose(&text))
    }
    fn paste(&self, content: &nsh_core::PasteEvent) -> Result<(), String> {
        let content = content.clone();
        self.mount(move |m| m.test_paste(content))
    }
    fn key(&self, key: Key) {
        self.report(self.try_key(key));
    }
    fn try_key(&self, key: Key) -> Result<(), String> {
        self.mount(move |m| m.test_key(test_input::edit_key(key)))
    }
    fn press_keys(&self, keys: &str) -> Result<(), String> {
        let keys = test_input::hardware_keys(keys)?;
        self.mount(move |m| m.test_key(&keys))
    }
    fn hold_keys(&self, keys: &str, down: bool) -> Result<(), String> {
        let keys = keys.to_owned();
        self.mount(move |m| m.test_step(TestStep::HoldKeys { keys, down }).map(drop))
    }
    fn back(&self) -> Result<(), String> {
        self.mount(|m| {
            m.host
                .handle_back()
                .then_some(())
                .ok_or_else(|| "the app did not handle back".into())
        })
    }
    fn answer_dialog(&self, button: Option<&str>) -> Result<(), String> {
        let button = button.map(str::to_owned);
        self.mount(move |m| {
            m.dialogs.test_point(button.as_deref())?;
            Err("ERR_NSH_TEST_UNSUPPORTED: use hdc to answer a system dialog".into())
        })
    }
    fn system_control(&self, name: SystemName<'_>) -> Option<Bounds<Points>> {
        let (id, label) = match name {
            SystemName::TestId(id) => (Some(id.to_owned()), None),
            SystemName::Label(label) => (None, Some(label.to_owned())),
            _ => return None,
        };
        self.read(move |m| {
            m.test_system_control(id.as_deref(), label.as_deref())
                .map(bounds)
        })
    }
    fn system_menu_open(&self) -> bool {
        self.read(Mounter::test_mobile_menu_open)
    }
    fn choose_menu_item(&self, path: &[String]) -> Result<(), String> {
        let path = path.to_owned();
        self.mount(move |m| m.test_choose_menu_item(&path))
    }
    fn close_menu(&self) -> Result<(), String> {
        self.mount(Mounter::test_close_menu)
    }
    fn animating(&self) -> bool {
        self.read(Mounter::test_animating)
    }
    fn opening(&self) -> bool {
        self.read(Mounter::test_opening)
    }
    fn screenshot(&self) -> Result<Vec<u8>, String> {
        self.mount(|m| {
            use ohos_image_native_binding::{ImagePacker, ImageString, PackingOptions};
            let root = m.node(ROOT_ID).map_err(|e| e.to_string())?;
            let pixels = root
                .mounted()
                .borrow()
                .snapshot()
                .map_err(|e| e.to_string())?;
            let encode = || {
                let info = pixels.image_info()?;
                let mut data =
                    vec![0; info.width()? as usize * info.height()? as usize * 4 + 65536];
                let mut options = PackingOptions::new()?;
                options.set_mime_type(&mut ImageString::from_str("image/png")?)?;
                let written = ImagePacker::new()?.pack_to_data_from_pixelmap(
                    &mut options,
                    &pixels,
                    &mut data,
                )?;
                data.truncate(written);
                Ok::<_, ohos_image_native_binding::ImageNativeError>(data)
            };
            encode().map_err(|e| format!("encoding the screenshot: {e:?}"))
        })
    }
    fn resize(&self, width: Points, height: Points) -> Result<(), String> {
        self.mount(move |m| {
            m.test_step(TestStep::SetViewport {
                width: width.0,
                height: height.0,
            })
            .map(drop)
        })
    }
    fn set_dark(&self, dark: bool) -> Result<(), String> {
        self.ui(move |runtime| {
            runtime
                .set_environment(NshEnvironment {
                    color_scheme: Some(if dark { "dark" } else { "light" }.into()),
                    ..Default::default()
                })
                .map_err(|e| e.to_string())
        })
    }
    // Closing an attached test leaves the development window running.
    fn quit(&self) {}
}
