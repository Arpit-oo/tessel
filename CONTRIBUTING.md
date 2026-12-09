# Contributing to Tessel

Thanks for helping. Bug reports, ideas, docs fixes and code are all welcome.

Please follow the [Code of Conduct](CODE_OF_CONDUCT.md). Security problems go through
[SECURITY.md](SECURITY.md), not public issues.

## Before you start

- **Bugs:** open an issue with the bug template. Say whether it happens in the app, a browser deck
  or the PC settings window, and attach `%APPDATA%\Tessel\tessel.log` if you can (remove anything
  private first).
- **Features:** open an issue with the feature template before writing a lot of code, so we can
  agree on the shape first.
- **Small fixes** (typos, docs, an obvious bug) can go straight to a pull request.

## Set up

Follow [docs/dev/building.md](docs/dev/building.md). Remember the submodule:

```sh
git submodule update --init --recursive
```

[docs/dev/architecture.md](docs/dev/architecture.md) explains how the pieces fit.

## Making a change

1. Branch from `main`.
2. Keep the change focused: one fix or feature per pull request.
3. Add or update tests next to the code you change (`cargo test`, and `npm test` in `client/`).
4. Run the checks before you push:

   ```sh
   cargo test
   cargo clippy --all-targets
   cd client && npm test && npm run check
   ```

5. If the change is visible, add a screenshot or a short clip to the pull request.
6. Update the docs in `docs/guide/` when behaviour changes.

## Ground rules

- **Never weaken the safety rules** without discussing it first: hold-to-allow for `Bash`-class
  requests, Deny always working, nothing allowed automatically, the loopback-only settings window,
  the pinned TLS key.
- **Bountiful Lyrics** is a submodule. Don't patch files under `vendor/`. Changes to the lyric
  styles belong in the [Bountiful Lyrics](https://github.com/Arpit-oo/bountiful-lyrics) repository.
- **No real song lyrics** in code, tests, screenshots or docs. Use invented lines.
- **No secrets** in the repo: signing keystores, passwords, device tokens.
- UI text is short and plain. Fonts in the client are Plus Jakarta Sans, DM Sans, Space Grotesk
  and JetBrains Mono.

## Brand assets

The mascot is Grout. The SVGs in [assets/brand](assets/brand/) are drawn by hand. If you change
or add one, keep it hand-made SVG, use the Ember accent `#7c5cff`, and check that the icon still
reads at 48 px.

## Licence

By contributing you agree that your work is released under the [MIT licence](LICENSE).
