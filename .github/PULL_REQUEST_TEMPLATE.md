<!-- One subject per pull request. For anything larger than a small repair, open an issue first, so that nobody builds what will not be taken. -->

## What changes

<!-- What a person who uses WowOS notices, or "nothing they see" and what it is for. Name the issue it closes, if there is one. -->

## How it was checked

<!-- CONTRIBUTING.md, "Check a change". Tick what you ran, and say for the rest why not. -->

- [ ] `cargo check --workspace --all-targets` and `cargo test --workspace`
- [ ] `npm run check` and `npm test`
- [ ] `npm run build` and `cargo check -p wowos --features custom-protocol --locked` (for a change to start-up, the windows or what ships)
- [ ] `node tools/licences.mjs --check` (for a new or updated crate or npm package)
- [ ] Looked at on the stage (`npm run dev`), in light and dark
- [ ] Tried in the running program

**Tried by hand:**

**Not tried, and why:**

<!-- This project writes down honestly how far a thing has been checked. "Only by the tests" is a good answer. A guess that reads like a fact is not. -->

## The rules

- [ ] It keeps the [rules for a change](https://github.com/prateeekranga/WowOS/blob/main/CONTRIBUTING.md#rules-for-a-change): the desktop stays recoverable, nothing waits on the interface thread, names stay out of the log.
- [ ] Everything in it is my own work, or is listed in [docs/ASSETS.md](https://github.com/prateeekranga/WowOS/blob/main/docs/ASSETS.md) with its author and a licence that allows it. Nothing is copied from another shell, or from Apple or Microsoft products.
- [ ] The documents say what is true after this change (README, docs/CHANGELOG.md for what people notice, docs/ROADMAP.md for how far it has been tried).
- [ ] I agree that this contribution is released under the project's [MIT licence](https://github.com/prateeekranga/WowOS/blob/main/LICENSE).
