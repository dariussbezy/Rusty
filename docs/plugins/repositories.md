# Repositories

A repository is one JSON index served over `https://`. Users add it under **Plugins > Advanced > Repositories** by URL, or by `owner/repo` for a GitHub repository whose latest release carries `external.json`. Its URL is its identity. Rusty reads two index formats.

## Rusty's format

A JSON array, one entry per plugin:

```json
[
  {
    "name": "hello-world",
    "description": "Says hello when Discord connects",
    "author": "You <123456789012345678> (https://github.com/you \"GitHub\")",
    "contributors": ["Someone Else <876543210987654321>"],
    "version": "0.1.0",
    "url": "hello-world.wasm",
    "sha256": "c960e5c37ad83710735d7f983c1a562303999314c91382d1f88ad763b997856b",
    "platform": "mobile",
    "warning": "Shown before installing"
  }
]
```

| Field | Meaning |
| --- | --- |
| `name` | The plugin's file name: letters, digits, `-` and `_`, at most 64. |
| `url` | Absolute, or relative to the index. Without it, `<name>.js` or `<name>.wasm` beside the index. |
| `sha256` | The download must match it, or Rusty refuses it. Always set it. |
| `format` | `js` or `wasm`. Guessed from `url` when missing. |
| `author`, `contributors` | See [Authors](#authors). |
| `version` | Shown on Browse. |

## Valenced's format

Rusty also reads a Valenced repository's `index.json`, so one repository can serve both mods' users:

```jsonc
{
  "format": 1,
  "name": "My Repository",
  "plugins": {
    "dev.you.hello-world": {
      "name": "Hello World",
      "description": "Says hello when Discord connects",
      "author": "You <123456789012345678>",
      "contributors": ["Someone Else <876543210987654321>"],
      "channels": { "latest": "1.1.0" },
      "versions": {
        "1.1.0": { "url": "pool/dev.you.hello-world@1.1.0.zip", "sha256": "..." },
        "1.0.0": { "url": "pool/dev.you.hello-world@1.0.0.zip", "sha256": "..." }
      }
    }
  }
}
```

- The plugin's file name is its `name` in kebab case (`hello-world`).
- Browse installs the version `channels.latest` points to, else the newest one without a pre-release label.
- Every listed version shows under **Versions** on the plugin's Browse sheet. Installing an older one keeps the plugin at that version until the user lets it update again; installing the latest one resumes updates.
- Artifacts are `.zip` files. Rusty unpacks the script `manifest.json`'s `dist.script` names (else an `index`/`plugin`/`main` script, else the only `.js` or `.wasm`), and compares updates by that script, not by the zip.
- A Valenced plugin's script is React Native code, which doesn't run on Rusty. Serve a Rusty build of the plugin in the zip (see [Porting with AI](porting-with-ai.md)).

## Authors

`author` and each `contributors` entry use Valenced's contributor format:

```
Name <DISCORD_ID> <ANOTHER_ID> (https://link "Label") (mailto:you@example.com)
```

- Discord IDs come before the first link. Links start with `https://`, `http://` or `mailto:`, with an optional quoted label.
- A plain `"Name"` is valid. A string that doesn't follow the format shows as plain text.
- On the plugin's sheet, the authors line opens a sheet with each person's Discord profiles and links, at most 5 of each.

## Publishing checklist

1. Build the plugin (`.js` from `bundle-plugins.ts`, or `.wasm` from `plugin-pack`).
2. Put it next to the index, or in a release.
3. Write its entry with the `sha256` of the exact file you serve.
4. Never reuse or lower a version number: updates compare the served file with the installed one.
5. Install it from Browse on Android and on iOS before announcing it.
