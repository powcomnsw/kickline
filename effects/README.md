# The effects library

Kickline shows everything in `list.json` on its **Effects library** page, read
from this folder on `main`. **Whatever is merged here reaches every user**, with
no new version of Kickline.

To add or change one:

1. Add the `.kickfx` file, named after its `id`. ([How to write one](../docs/effect-files.md).) If you're changing one, raise its `version` by one.
2. Run `cargo run --release -p lumen-app --bin fxcheck -- effects --write-list`
3. Open a pull request. The *Effects library* check must pass before it's merged.

A change that makes an effect look quite different should be a new effect with a
new `id`, so nobody's show changes under them.

The effects are [CC0](https://creativecommons.org/publicdomain/zero/1.0/): free to use for anything.
