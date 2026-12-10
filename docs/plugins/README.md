# Rusty plugin development

Rusty runs plugins inside Discord's Phoenix client on Android and iOS (and Desktop Phoenix). A plugin is one of two things:

| Kind | Language | Ships as | Reaches the app through |
| --- | --- | --- | --- |
| Script plugin | TypeScript, bundled to one `.js` | `<name>.js` | The `phoenix` global (`crates/runtime/phoenix.d.ts`) |
| Component plugin | Rust, compiled to WebAssembly | `<name>.wasm` | The `sunbird:plugin` WIT interfaces (`wit/*.wit`) through `sunbird-sdk` |

Both install the same ways: from a repository on Browse, from a link, or from a file (`.js`, `.wasm`, or a `.zip` that holds one, like Valenced's artifacts).

## Pages

- [Getting started](getting-started.md): the first script plugin and the first component plugin, start to finish.
- [API overview](api-overview.md): what each part of `phoenix` and each WIT interface does, and which permission or grant it needs.
- [Settings](settings.md): settings pages in titled groups, storage and cleanup.
- [Pages](pages.md): pages of a plugin's own, built from Discord's groups, rows and buttons.
- [Theme plugins](themes.md): color themes and icon packs for the Themes screen.
- [Repositories](repositories.md): publishing plugins, Rusty's index format and Valenced's, authors and versions.
- [Safety](safety.md): what Rusty refuses, what its plugin scanner flags, and the rules every plugin follows.
- [Porting with AI](porting-with-ai.md): a guide for AI assistants (and people) porting Valenced plugins to Rusty.

## Rules every plugin follows

- No self-bots: a plugin never sends messages, reactions or requests the user didn't make. No automation of user actions, no scraping.
- No credentials: a plugin never reads, logs, stores or sends the user's token, password or session headers. Rusty keeps session headers out of plugins' reach, and its scanner flags code that goes looking for them.
- Ask for the least: a script plugin lists only the `permissions` it uses, a component plugin only the `grants`. Anything left out is missing or refused.
- Clean up: every hook, button, decoration and subscription returns a remover. Remove what the plugin added in `phoenix.onUnload`, or let Rusty drop hooks and settings on its own.
- Never claim device testing you didn't do. A clean build proves nothing about the bridge.
