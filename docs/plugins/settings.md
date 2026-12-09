# Settings, storage and cleanup

## Settings

`phoenix.settings.define` draws the plugin's page in **Rusty > Plugins > (plugin) > Settings** with Discord's own rows and returns an object whose properties read the current values:

```ts
const settings = phoenix.settings.define({
  enabled: { type: "switch", title: "Highlight mentions", default: true },
  color: {
    type: "select",
    title: "Color",
    options: [
      { value: "blurple", label: "Blurple" },
      { value: "green", label: "Green" },
    ],
    default: "blurple",
  },
  apiKey: { type: "secret", title: "API key" },
  reset: { type: "button", title: "Reset", onPress: () => phoenix.storage.delete("cache") },
});
```

- Read `settings.color` when you need it. Don't copy it into a variable at startup.
- `onChange(value)` runs when the user changes a setting.
- A credential the user gives the plugin (an API key for another service) must use `type: "secret"`: Rusty scrubs it from every console line.
- Text and number fields save when the keyboard's go key is pressed.

Component plugins declare settings in the macro's `settings` field and receive changes through `settings-handler`.

## Storage

`phoenix.storage` keeps JSON values per plugin, saved on every change. Handle values a previous version wrote: check fields before using them, and fall back to defaults.

## Cleanup

Every `register`, `add*`, `on`, `hook` and `onSend` returns a remover or is dropped with the plugin. Anything else the plugin starts (a loop with `phoenix.sleep`, a cache) is its own to stop in `phoenix.onUnload`:

```ts
let running = true;
phoenix.onUnload(() => {
  running = false;
});
(async () => {
  while (running) {
    await phoenix.sleep(60_000);
    // ...
  }
})();
```
