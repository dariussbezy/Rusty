# API overview

The full reference is the source: `crates/runtime/phoenix.d.ts` for script plugins and `wit/*.wit` for component plugins. This page says what each part is for and what it needs.

## Script plugins: `phoenix`

| Member | What it does | Needs |
| --- | --- | --- |
| `phoenix.log` | `debug`/`info`/`warn`/`error` lines in **Rusty > Console**. | - |
| `phoenix.storage` | Per-plugin JSON storage: `get`, `set`, `delete`, `keys`. Written to disk on every change. | - |
| `phoenix.settings.define(schema)` | The plugin's settings page. Types: `switch`, `text`, `secret`, `select`, `multiselect`, `number`, `button`, `notice`, and `heading` to start a titled group. See [Settings](settings.md). | - |
| `phoenix.themePacks` | Color themes and icon packs for the Themes screen. See [Theme plugins](themes.md). | - |
| `phoenix.onUnload(fn)` | Runs when the plugin is turned off, reloaded or removed. | - |
| `phoenix.sleep(ms)` | Waits, at most an hour. QuickJS has no `setTimeout`. | - |
| `phoenix.platform` | `android`, `ios`, `windows`, `linux` or `macos`. | - |
| `phoenix.commands.register` | Slash commands. Return text to send it, or use `ctx.reply` to show text only to the user. | - |
| `phoenix.ui` | Header and composer buttons, message accessories, member and channel decorations, menus and dialogs (`choose`), pages built from Discord's components (`openPage({ root })`, see [Pages](pages.md)), and `toast(text)`. The raw view tree needs `hooks`. | - |
| `phoenix.gateway`, `phoenix.on`, `phoenix.hook` | Gateway events (`phoenix.gateway.ready`, `messageCreate`, ...). `on` observes after the client handled an event; `hook` can change or drop it. | `gateway` |
| `phoenix.dispatch`, `phoenix.enqueue` | Feed a payload to the client's own handler. | `gateway` |
| `phoenix.stores` | Read-only SQL over Phoenix's cache, at most 10000 rows. | `gateway` |
| `phoenix.messages` | Local messages (`addLocal`, `updateLocal`, `deleteLocal`), `onSend`, emoji and sticker picks. | `messages` |
| `phoenix.discord` | Discord's API with the app's own session. The plugin never sees the session headers. | `discord` |
| `phoenix.fetch` | HTTP to any host. | `http` |
| `phoenix.bridge` | Raw host modules and view tree. | `hooks` |
| `phoenix.native` | The plugin's own native library, after the user accepts a warning. | `native` |

Permissions are listed in the manifest's `permissions`. Anything left out is missing (`undefined`) or throws.

## Component plugins: WIT interfaces

Every component imports the `base` world: `host`, `log`, `storage`, `settings`, `ui`, `design` (Discord's groups, rows and buttons, see [Pages](pages.md)), `tweaks`, `appearance`, `commands`, `regex` and `json`. A grant adds its world:

| Grant | Imports | Like the script permission |
| --- | --- | --- |
| `gateway` | `gateway`, `stores` | `gateway` |
| `rewrite` | `gateway`, `stores`, `rewrite` | `gateway` with `phoenix.hook` |
| `discord_read` | `discord`, `entities` | `discord` (reads) |
| `discord_write` | `discord`, `entities`, `discord-write` | `discord` (writes) |
| `http` | `http` | `http` |
| `messages` | `messages` | `messages` |
| `native` | `native` | `native` |

A component exports `lifecycle.init` and any handlers it implements: `settings-handler`, `ui-handler`, `menu-handler`, `commands-handler`, `arguments-handler`, `gateway-handler`, `rewrite-handler`, `discord-handler`, `discord-write-handler`, `messages-handler`, `gif-handler`. The `sunbird-sdk` macro writes these from the `impl Plugin` methods.

## Platform differences

- Mobile hosts (Android, iOS) and Desktop Phoenix draw different parts of the UI. Each `phoenix.ui` member says where it draws; some do nothing on mobile.
- iOS can't load native code, so `native` is Android and Desktop only. Feature-detect `phoenix.native` and say in the UI when something is Android-only.
- Check both mobile platforms before publishing.
