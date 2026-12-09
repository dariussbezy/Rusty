# Safety

## What Rusty refuses

- Permissions: a script plugin reaches only what its manifest's `permissions` list, and a component plugin only what its `grants` import. Anything else is missing or throws.
- Session headers: `phoenix.discord` sends requests with the app's own session, and the plugin never sees the token or headers.
- Secrets in logs: settings of `type: "secret"` are scrubbed from every console line.
- Downloads: a repository's `sha256` must match what it serves, or the install fails.

## The plugin scanner

Every install, from Browse, a link, a file or an update, goes through Rusty's plugin scanner first (`crates/runtime/src/scan.rs`). It reads the plugin's text and runs nothing.

It blocks a plugin that:

- sends data to a Discord webhook (`discord.com/api/webhooks/`)
- reaches for the user's token (`getToken`, `localStorage.token`, Discord web's `webpackChunkdiscord_app`)
- reads or sets the `authorization` header
- reads Discord's stored login (`Local Storage/leveldb`)
- looks up the user's IP address
- carries something shaped like a Discord token

From Browse, the user can still choose **Install anyway**. Installs from a link or a file just fail with the reason.

It notes, in the install toast, a plugin that:

- runs code built at runtime (`eval`, `new Function`)
- decodes hidden text (`atob`, `String.fromCharCode`)
- reads the user's own account (`/users/@me`)
- talks to a paste site
- looks deliberately hidden (long runs of `\x` escapes)

The scanner is a net for the obvious, not a guarantee: a plugin that passes it can still misbehave. Install plugins from people you trust.

## If your plugin is flagged

A blocked plugin is doing something a plugin must not do: remove it. A noted one may have a reason; if it doesn't need `eval` or encoded strings, drop them and keep the source readable.
