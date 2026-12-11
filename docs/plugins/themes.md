# Theme plugins

A theme plugin adds color themes and icon packs to Rusty's **Themes** screen, like a Valenced theme plugin. It is a script plugin that calls `phoenix.themePacks.register` and needs no permissions.

```ts
// manifest.ts
export default {
  description: "Ocean and Forest color themes, and round icons",
  version: "0.1.0",
  author: "You <123456789012345678>",
} satisfies Phoenix.Manifest;
```

```ts
// src/index.ts
phoenix.themePacks.register({
  colors: [
    {
      id: "ocean",
      name: "Ocean",
      description: "Deep blue surfaces with a cyan accent.",
      hue: 205,
      saturation: 0.45,
      darken: 0.85,
      accent: 0xff2bb3d9,
    },
    { id: "forest", name: "Forest", hue: 140, saturation: 0.3, accent: 0xff43b581 },
  ],
  iconPacks: [
    {
      id: "round",
      name: "Round",
      icons: {
        ic_mana_home: "https://example.com/round/home.png",
        ic_mana_chat: "https://example.com/round/chat.png",
      },
    },
  ],
});
```

## What happens

- The plugin's color themes show on **Themes > Colors** after the built-in ones, and its icon packs on **Themes > Icons**.
- From its first `register`, the plugin is a theme plugin: it leaves the **Plugins** page and shows under **Themes > Manage theme plugins**, where the user turns it on and off.
- When the plugin stops, reloads or is removed, its themes go away. A color theme or icon pack the user picked from it falls back to Discord's until the plugin runs again.
- `register` replaces whatever the plugin registered before; `clear` removes it all.

## Fields

| Color theme field | Meaning |
| --- | --- |
| `id` | Letters, digits, `-` and `_`. Unique within the plugin. |
| `name`, `description` | Shown on the Colors screen. |
| `hue`, `saturation` | Discord's grays move toward this hue (0 to 360) and saturation (0 to 1). Leave both out to keep the grays. |
| `darken` | 1 keeps the surfaces, lower darkens them (down to 0.2). |
| `accent` | ARGB number in place of blurple. |
| `dots` | Five ARGB colors for the preview: accent, darkest, dark, text, link. |

| Icon pack field | Meaning |
| --- | --- |
| `id`, `name` | Like a color theme's. |
| `icons` | Discord's icon names (see `docs/phoenix-356207.md` for the `ic_mana_*` list) to `https://` images, at most 2000. |

`register` throws on an invalid id, an out-of-range value or a link that isn't `https://`, so check the console after loading.

Color themes reach every screen after Discord reloads; Rusty asks for the reload when the user picks one.

## Emoji packs

A theme plugin can add emoji packs to **Themes > Emojis** next to the built-in ones (Twemoji, Apple, Google, Noto, OpenMoji). A pack is a link to a picture per Unicode emoji, with `{}` where the emoji's file name goes:

```ts
phoenix.themePacks.register({
  emojiPacks: [
    {
      id: "fluent-flat",
      name: "Fluent Flat",
      url: "https://example.com/fluent/{}.png",
      // How file names are spelled: "twemoji" (1f44d-1f3fb, the default), "unified"
      // (every code point, like emoji-datasource), "noto" (emoji_u1f44d_1f3fb) or
      // "openmoji" (1F44D-1F3FB).
      naming: "twemoji",
    },
  ],
});
```

Rusty draws each emoji in messages, reactions and names as the pack's picture, inline like a custom emoji. A picture that doesn't exist draws nothing, so name every file the way `naming` says.
