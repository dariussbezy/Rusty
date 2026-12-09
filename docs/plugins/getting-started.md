# Getting started

## A script plugin

A script plugin is a folder under `plugins/` with a manifest and an entry:

```text
plugins/hello-world/
  manifest.ts
  src/index.ts
```

`manifest.ts` exports a `Phoenix.Manifest`:

```ts
export default {
  description: "Says hello when Discord connects",
  version: "0.1.0",
  author: "You <123456789012345678> (https://github.com/you \"GitHub\")",
  permissions: ["gateway"],
} satisfies Phoenix.Manifest;
```

| Field | Meaning |
| --- | --- |
| `description`, `version`, `author` | Shown on Browse and in the plugin sheet. `author` takes the [contributor format](repositories.md#authors). |
| `permissions` | What `phoenix` reaches: `gateway`, `discord`, `http`, `messages`, `hooks`, `native`. See [API overview](api-overview.md). |
| `platform` | `mobile`, `desktop`, `android`, `ios`, ... Omit to run everywhere. |
| `enabled: false` | Stays off until the user turns it on. |
| `warning` | Shown before the user installs it. |
| `minSunbird` | The oldest loader it runs on, like `2026.11.27`. |

`src/index.ts` runs once when the plugin starts. There is no `start`/`stop` pair: the file is the start, and `phoenix.onUnload` is the stop.

```ts
const settings = phoenix.settings.define({
  greeting: {
    type: "text",
    title: "Greeting",
    default: "Hello from Rusty",
  },
});

phoenix.on(phoenix.gateway.ready, () => {
  phoenix.log.info(settings.greeting);
});

phoenix.onUnload(() => {
  phoenix.log.info("bye");
});
```

Build it into one file with the repository's bundler (esbuild on `PATH`, or `ESBUILD=path/to/esbuild`), which writes the manifest as the `// @` lines that open the bundle:

```sh
node web/tools/bundle-plugins.ts --out dist hello-world
```

Install the `.js` on your phone with **Plugins > Advanced > Install from file**, or serve it from a [repository](repositories.md).

Notes:

- QuickJS runs plugins: there is no DOM, no `setTimeout` (use `await phoenix.sleep(ms)`), and no Node APIs.
- `fetch` is `phoenix.fetch` and needs `http`.
- Read settings when you need them (`settings.greeting`), never cache them: the user can change them at any time.

## A component plugin

A component plugin is a Rust crate in the `plugins/` workspace, built as a `cdylib`:

```toml
[package]
name              = "hello-world"
version           = "0.1.0"
edition.workspace = true
publish.workspace = true

[lib]
crate-type = [ "cdylib" ]

[dependencies]
sunbird-sdk = { workspace = true }
```

`#[sunbird_sdk::plugin]` on the `impl Plugin` sets up the world, the bindings and the manifest:

```rust
use sunbird::plugin::{gateway::{Filter, Payload, subscribe}, log::{self, Level}};
use sunbird_sdk::Event;

struct HelloWorld;

#[sunbird_sdk::plugin(
   grants: [gateway],
   description: "Says hello when Discord connects",
   version: "0.1.0",
   author: "You <123456789012345678>",
)]
impl Plugin for HelloWorld {
   async fn init() -> Result<(), String> {
      let all = Filter { channel: None, guild: None, author: None };
      subscribe(0, Event::Ready.name(), all)?;
      Ok(())
   }

   async fn gateway_event(_tag: u32, payload: &Payload) {
      if payload.event() == Event::Ready.name() {
         log::write(Level::Info, "hello from Rusty");
      }
   }
}
```

| Macro field | Meaning |
| --- | --- |
| `grants` | `gateway`, `rewrite`, `discord_read`, `discord_write`, `http`, `messages`, `native`. Each adds its `with-*` world, so the component imports only what it may use. |
| `platform` | Like the script manifest's. |
| `tags`, `settings` | Hook tags and a settings schema; see `crates/sdk-macros/src/lib.rs`. |
| `description`, `version`, `author`, `enabled` | Like the script manifest's. |

Build it with the same bundler, which runs `plugin-pack` for Rust plugins: it compiles for `wasm32-unknown-unknown`, shrinks the module with binaryen's `wasm-opt`, wraps it as a component and prints its manifest:

```sh
node web/tools/bundle-plugins.ts --out dist hello-world
```

`dist/hello-world.wasm` installs like a script plugin. See `plugins/call-timer` and `plugins/clear-urls` for complete examples.

## Trying it on a phone

1. Build the plugin.
2. Put the `.js` or `.wasm` on the phone, or serve it from a repository.
3. **Settings > Rusty > Plugins > Advanced > Install from file**, then turn it on.
4. Read its log in **Rusty > Console**.

Check Android and iOS separately: the hosts differ, and a plugin that works on one can fail on the other.
