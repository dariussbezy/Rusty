# Porting Valenced plugins to Rusty (guide for AI assistants)

This page is written for an AI assistant (or a person) asked to port a Valenced plugin to Rusty. Follow it in order. It exists so ports come out simple and without bugs.

## Why a port is needed

Valenced plugins run inside Discord's old React Native client: they render React components, find Metro modules and patch their functions. Rusty runs inside Phoenix, Discord's newer client written in Rust. Phoenix has no React, no Metro and no JavaScript of its own. A Valenced plugin's code can't run on Rusty unchanged; its behavior has to be rebuilt on Rusty's API (`crates/runtime/phoenix.d.ts`).

A port keeps what the plugin does and how it looks to the user. It never keeps how the Valenced code did it.

## Step 1: read the Valenced plugin

From `manifest.json` and `js/`:

1. List every user-visible feature: what triggers it, what the user sees, every setting and its default.
2. List every Discord interaction: Flux events it listens to, modules it patches, stores it reads, requests it sends.
3. Note platform branches (`Platform.OS`) and native parts (`dist.android`).

Write the list down. It's the port's acceptance checklist.

## Step 2: map each piece to Rusty

| Valenced | Rusty |
| --- | --- |
| `plugin({ start({ cleanup }) {...} })` | The top level of `src/index.ts`; cleanup in `phoenix.onUnload`, or nothing for hooks Rusty drops itself. |
| `manifest.json` (`id`, `name`, `author`, `version`, `dependencies`) | `manifest.ts` (`description`, `version`, `author`, `permissions`, `platform`). Keep the `author` string: both use the contributor format. |
| `jsonStorage` + `SettingsComponent` with `TableRowGroup`, `TableSwitchRow`, `TableRadioGroup`, `TextInput` | `phoenix.settings.define` with `heading` (one per `TableRowGroup`), `switch`, `select`, `text`, `number`, `button`, `notice`. |
| A screen of its own built from `Design` (`TableRowGroup`, `TableRow`, `TableSwitchRow`, `TableCheckboxRow`, `Button`) | `phoenix.ui.openPage({ root })` with `group`, `tableRow` and `button` nodes, redrawn with `update`. See [Pages](pages.md). |
| `ActionSheet` / `AlertModal` | `phoenix.ui.choose`: without `message` a sheet of options like Discord's, with it a dialog with up to three buttons. |
| `jsonStorage` used as plain storage | `phoenix.storage` |
| `onFluxEventDispatched('MESSAGE_CREATE', fn)` | `phoenix.on(phoenix.gateway.messageCreate, fn)` (needs `gateway`). |
| A `before` patch that changes or drops a Flux payload | `phoenix.hook(phoenix.gateway.<event>, { ... })` (needs `gateway`). |
| Patching the message send function | `phoenix.messages.onSend` (needs `messages`). |
| Adding a local/ephemeral message | `phoenix.messages.addLocal` / `updateLocal` / `deleteLocal`. |
| `Stores.UserStore`, `ChannelStore`, ... | `phoenix.stores` (read-only SQL over Phoenix's cache, needs `gateway`), or the data in gateway payloads. |
| REST calls through Discord's HTTP module | `phoenix.discord` (needs `discord`). Never build requests with the token: Rusty doesn't expose it, on purpose. |
| `fetch` to another service | `phoenix.fetch` (needs `http`). |
| Toast / Alert action creators | `phoenix.ui.toast(text)`. |
| Header or composer button (`afterJSX` on a header) | `phoenix.ui.addHeaderButton` / `addComposerButton`. |
| Text or an accessory under messages | `phoenix.ui.addMessageAccessory`. |
| Text after names in the member list | `phoenix.ui.addMemberDecoration`. |
| Slash command registration | `phoenix.commands.register`. |
| `setTimeout` / `setInterval` | `await phoenix.sleep(ms)` in a loop that stops in `onUnload`. |
| Native Kotlin code | `phoenix.native` (Android and Desktop only, the user must accept it) or, better, no native code. |
| `@valenced/hidden`, raw module finders | No equivalent. Find the behavior in the gateway, messages, ui or discord API instead. |

When a feature has no mapping, look in `phoenix.d.ts` and `wit/*.wit` first. If Rusty truly can't do it, leave it out and say so in the plugin's description and in your report. Never fake it.

## Step 3: write the port

- Start from the closest existing plugin under `plugins/` and copy its shape.
- One `manifest.ts`, one `src/index.ts`. Split into more files only when one is past a few hundred lines.
- Ask only for the permissions the mapping table says you need.
- Keep the Valenced plugin's setting titles, descriptions and defaults, so users find the same options.
- Every button, accessory, decoration and command returns a remover; keep them only if the plugin must update or remove them itself.
- Read settings when needed. Handle storage values a previous version wrote.
- English for code, comments, settings and UI text.

## Step 4: forbidden, always

- No self-bots: never send messages, reactions, joins or any request the user didn't trigger.
- No token, password or session-header handling. No reading of Discord's storage to find them.
- No scraping, no mass requests, no evasion of rate limits, CAPTCHAs or detection.
- No obfuscated or minified source in the repository, and no downloading and running code at runtime (`eval`, `new Function`, fetched scripts).

Rusty's plugin scanner flags these patterns before install (see [Safety](safety.md)). A port that trips it is wrong.

## Step 5: check the port

1. Build it: `node web/tools/bundle-plugins.ts --out dist <name>`, which bundles a script plugin and packs a Rust one.
2. Run the repository's CI for the branch and fix every error.
3. Go through the acceptance checklist from step 1 and mark each item ported, changed (and why), or impossible (and why).
4. Report what was verified (build, CI) and what the user must still check on Android and on iOS. Never claim device testing you didn't do.

## Porting prompt

Give an assistant this, with the paths filled in:

> Port the Valenced plugin in `<valenced plugin folder>` to Rusty as a script plugin in `plugins/<kebab-name>/`. Follow `docs/plugins/porting-with-ai.md` step by step: list every feature and setting first, map each with its table, ask only for the permissions you use, keep the settings' titles and defaults, and never add token handling or automation. Build it, run CI on a branch, and report the feature checklist with what still needs a device check on Android and iOS.
