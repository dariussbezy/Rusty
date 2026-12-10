<div align="center">

<img src=".github/assets/rusty.png" width="96" alt="">

# Rusty

A Discord client mod for Android and iOS, built on Discord's native Phoenix client.

[Releases](https://github.com/dariussbezy/Rusty/releases/latest) · [Rusty Manager](https://github.com/dariussbezy/rusty-manager/releases/latest) · [Plugin docs](docs/plugins/README.md) · [Plugin API](crates/runtime/phoenix.d.ts) · [License](LICENSE)

</div>

Rusty adds plugins, themes, fonts and icon packs to Discord on your phone. Its settings live inside Discord, under Settings → Rusty, and look and work like Valenced's: the Plugins page with its options sheet, plugin repositories with versions and authors, a plugin browser, and a Themes page. Everything is drawn with Discord's own components, so it moves and feels like the rest of the app.

Rusty is a fork of [Sunbird](https://github.com/sunbird-tools/sunbird). The loader, the patcher and the plugin runtime come from Sunbird; Rusty changes the settings, adds Valenced-style repositories, a plugin scanner, theme plugins and iOS fonts, and ships its own builds.

## Install

- **Android:** install [Rusty Manager](https://github.com/dariussbezy/rusty-manager/releases/latest). It patches Discord with Rusty, installs it, and updates it when a new Rusty is out. Rusty itself tells you when an update is ready and opens the manager.
- **iOS:** the IPA is built from a decrypted Discord IPA prepared by Sunbird's patcher: [`scripts/assemble-ipa.py`](scripts/assemble-ipa.py) puts the `libphoenix.dylib` from the [latest release](https://github.com/dariussbezy/Rusty/releases/latest) and Rusty's icon into it. Sideload the result with AltStore, SideStore or Sideloadly. iOS apps can't update themselves, so install each new IPA over the old one; your login stays.

Then open Discord and go to **Settings → Rusty**.

Plugins update inside the app on both platforms. If a plugin breaks Discord, **Enter Recovery Mode** in Settings → Rusty starts it once with every plugin off.

## Plugins

Rusty installs plugins from repositories, the way Valenced does. The default repository is [plugins.dariussbezy.fun/rusty](https://plugins.dariussbezy.fun/rusty/index.json); add others from the gear on the **Plugins** page, under **Advanced**. From the plugin browser you can pick a plugin's older versions, see who made it, and read what it can reach. Before a plugin installs, Rusty scans it for token grabbing and other harmful code and asks before installing anything flagged.

Plugins are either a TypeScript bundle run in a sandboxed QuickJS runtime with a typed `phoenix` API, or a WebAssembly component written in Rust. Theme plugins can add color themes and icon packs to the Themes page.

## Writing plugins

Start with the [plugin docs](docs/plugins/README.md):

- [Getting started](docs/plugins/getting-started.md): a first plugin, from file to installed.
- [API overview](docs/plugins/api-overview.md): what `phoenix` offers, by task.
- [Settings](docs/plugins/settings.md): settings pages in titled groups, with Discord's own rows.
- [Pages](docs/plugins/pages.md): pages of a plugin's own, built from Discord's groups, rows and buttons.
- [Repositories](docs/plugins/repositories.md): publishing a repository Rusty and Valenced users can add.
- [Themes](docs/plugins/themes.md): theme plugins with color themes and icon packs.
- [Safety](docs/plugins/safety.md): what the scanner flags.
- [Porting with AI](docs/plugins/porting-with-ai.md): moving Valenced plugins to Rusty with an AI assistant.

[`crates/runtime/phoenix.d.ts`](crates/runtime/phoenix.d.ts) is the full TypeScript reference, and [`wit/`](wit/) defines the WebAssembly plugin interface. The plugins in [`plugins/`](plugins/) are working examples.

## How it works

- **Loader:** [`crates/loader`](crates/loader) is the native library that starts Rusty inside Discord: `libplm.so` in the Android APK, a dylib in the iOS app.
- **Runtime:** [`crates/runtime`](crates/runtime) runs the plugins and gives each a `phoenix` object limited to the permissions it declares. [`crates/runtime-mobile`](crates/runtime-mobile) draws the settings pages and the plugin UI through Phoenix's UI ops, using components captured from Discord itself.
- **Patcher:** [`crates/patcher`](crates/patcher) turns a Discord APK into Rusty: it adds the loader, forces the Phoenix client, sets Rusty's icon and signs the result. Rusty Manager runs it on the phone.

## Building

CI builds everything: [`.github/workflows/build.yml`](.github/workflows/build.yml) builds the Android loader and APK, the iOS dylib and IPA (assembled by [`scripts/assemble-ipa.py`](scripts/assemble-ipa.py)) and the patcher, and publishes a release from `main`. To build by hand, see [AGENTS.md](AGENTS.md), which maps the crates, build loops and code style.

The desktop crates come from Sunbird and are not built or supported by Rusty.

## Help

Report bugs in [GitHub Issues](https://github.com/dariussbezy/Rusty/issues). Include your platform, the Rusty version shown in Settings → Rusty, the plugin involved if there is one, and what you did before it happened. Remove tokens and private messages from any logs first.

<sub>Licensed under [EUPL-1.2](LICENSE), like Sunbird, whose authors keep their copyright. Not affiliated with Discord.</sub>
