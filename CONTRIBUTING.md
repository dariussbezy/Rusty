# Contributing

Read [AGENTS.md](AGENTS.md) before changing code. It maps the crates, the build and debug loops, and the signing, privacy and style rules. For bug reports, see [Help](README.md#help) in the README.

## Sending a change

Open a pull request against `main` on [GitHub](https://github.com/dariussbezy/Rusty). CI ([`.github/workflows/build.yml`](.github/workflows/build.yml)) builds the Android and iOS loaders, the patcher and the plugins for every push, and a pull request merges once it builds and has been reviewed. Builds from `main` are published as releases.

To try a change on a phone before it merges, run the build workflow on your branch: branch builds attach the Android loader, the iOS dylib and the patcher to the run as artifacts and publish no release.

## Before opening a pull request

- Commit subjects read `area: lowercase imperative`, for example `runtime: add select settings`. A body is optional and explains why.
- Keep clippy clean on every target the change touches. AGENTS.md lists them.
- Test on a device for anything that touches the bridge, hooks or UI, and say in the pull request what you tested and on which phone. A clean build does not exercise them.
- Never include tokens, message content or private account details in commits, logs or screenshots.

## Plugins

Plugins don't need a change to Rusty. Publish them in a repository of your own, as [docs/plugins/repositories.md](docs/plugins/repositories.md) explains. If a plugin needs something the API lacks, open an issue describing it, so the API grows for every plugin rather than for one.
