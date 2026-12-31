import { UIAbility, Want } from "@kit.AbilityKit";
import { window } from "@kit.ArkUI";
import { deviceInfo } from "@kit.BasicServicesKit";
import {
  onAbilityWant,
  onLaunchWant,
  onNotificationWant,
  onPrepareToTerminateAsync,{{pushAbilityImport}}
} from "@nsh/harmonyos";

export default class EntryAbility extends UIAbility {
  onCreate(want: Want): void {
    onAbilityWant(want, "create");
    const isNotification =
      typeof want.parameters?.["nsh.notification"] === "string" ||
      typeof want.parameters?.["nsh.pushNotification"] === "string";
    onNotificationWant(want, this.context);{{onPushAbilityCreate}}
    const devUrl = want.parameters?.["nsh.devUrl"];
    if (typeof devUrl === "string" && devUrl.length > 0) {
      AppStorage.setOrCreate("nsh.devUrl", devUrl);
      return;
    }
    if (!isNotification) {
      onLaunchWant(this.context, want, true);
    }
  }

  onNewWant(want: Want): void {
    onAbilityWant(want, "new-want");
    const isNotification =
      typeof want.parameters?.["nsh.notification"] === "string" ||
      typeof want.parameters?.["nsh.pushNotification"] === "string";
    onNotificationWant(want, this.context);
    if (isNotification) {
      return;
    }
    const devUrl = want.parameters?.["nsh.devUrl"];
    if (typeof devUrl === "string" && devUrl.length > 0) {
      AppStorage.setOrCreate("nsh.devUrl", devUrl);
      this.context.eventHub.emit("nsh.devUrl", devUrl);
      return;
    }
    const hasLaunch = onLaunchWant(this.context, want, false);
    const rawArgs = want.parameters?.["nsh.args"];
    if (hasLaunch && !Array.isArray(rawArgs)) {
      return;
    }
    const args: string[] = [];
    if (Array.isArray(rawArgs)) {
      for (let i = 0; i < rawArgs.length; i++) {
        if (typeof rawArgs[i] === "string") {
          args.push(rawArgs[i] as string);
        }
      }
    }
    this.context.eventHub.emit("nsh.secondInstance", args);
  }

  onWindowStageCreate(windowStage: window.WindowStage): void {
    const deviceType = (deviceInfo.deviceType ?? "").trim().toLowerCase();
    const isDesktop = deviceType === "2in1" || deviceType === "pc" || deviceType === "desktop";
    let loaded = false;
    const loadPage = (): void => {
      if (loaded) {
        return;
      }
      loaded = true;
      try {
        windowStage
          .loadContent("pages/Index")
          .then((): void => {
            if (isDesktop) {
              return;
            }
            try {
              const mainWin = windowStage.getMainWindowSync();
              if (!mainWin.getWindowProperties().isLayoutFullScreen) {
                mainWin.setWindowLayoutFullScreen(true).catch((): void => {});
              }
            } catch {}
          })
          .catch((): void => {});
      } catch {}
    };
    if (isDesktop) {
      loadPage();
      return;
    }
    try {
      windowStage
        .getMainWindowSync()
        .setWindowLayoutFullScreen(true)
        .then(
          (): void => {
            loadPage();
          },
          (): void => {
            loadPage();
          },
        );
    } catch {
      loadPage();
    }
  }

  onPrepareToTerminateAsync(): Promise<boolean> {
    return onPrepareToTerminateAsync();
  }
}
