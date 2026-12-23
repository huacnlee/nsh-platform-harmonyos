export { moveToTrash } from "./src/main/ets/providers/NativeTrash";
export * from "./src/main/ets/providers/PlatformProviders";
export { createWebViews, createSpeech, createShare, createTray } from "./src/main/ets/core/NshFeatures";
export {
  NshWebContext, SpeechDriver, SpeechReply, WebViewsDriver, WebSettings, WebCommand, WebEventPayload,
  TrayCommand, TrayDriver, NativeTrayHost, SystemRequest, SystemReply, ShareDriver
} from "./src/main/ets/core/NshRuntimeTypes";
