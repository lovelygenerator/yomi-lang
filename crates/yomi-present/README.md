# yomi-present

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-present/README.ja.md)

Packages for presenting scenes with Yomi at stop points: `audio` (sounds kept playing on channels, sound effects and voices), `image` (images placed in named slots) and `screen` (fades, shakes and flashes).

```
use present::audio
use present::image
use present::screen
use std::flow

label start {
    @audio::play("bgm", "town", fade: 1.0)
    @image::show("bg", "square")
    @screen::fade_in(seconds: 0.5)
    @flow::wait_input()
}
```

```rust
use yomi_present::audio::{Audio, AudioCue};

yomi_present::register(&mut registry)?;
// …compile and run; at a stop point:
for cue in vm.package_cues::<Audio>().unwrap() {
    if let AudioCue::Play { name, .. } = cue { /* start playing `name` */ }
}
let shown = vm.package_state::<yomi_present::image::Image>();
```

- Nothing here plays or draws. Each package keeps what is playing or shown in its state, which goes into saves, so the scene comes back after a load or a rollback; one-time events (start a sound, play a sound effect) are handed to the host as cues (`Vm::package_cues`).
- The commands do not stop, so a sketch that draws every frame can use them too.
- With the feature `reference`, `reference_texts()` gives the descriptions (English and Japanese) and examples of every command and type.

The specifications are `spec/packages/audio.md`, `spec/packages/image.md` and `spec/packages/screen.md`.

## License

MIT OR Apache-2.0
