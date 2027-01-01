import { mount, signal, Text, View, WebView, type WebViewRef } from "nsh";

function WebFocus() {
  let web!: WebViewRef;
  const status = signal("loading");
  return (
    <View style={{ flex: 1, padding: 48 }}>
      <View testID="focus" onPress={() => web.focus()} style={{ padding: 16 }}>
        <Text>Focus page</Text>
      </View>
      <Text>{status()}</Text>
      <WebView
        ref={(node) => { web = node; }}
        accessibilityState={{ disabled: true }}
        html="<body>Page</body>"
        onLoad={() => status.set("ready")}
        onFocus={() => status.set("focused")}
        style={{ height: 120 }}
      />
    </View>
  );
}

mount(WebFocus);
