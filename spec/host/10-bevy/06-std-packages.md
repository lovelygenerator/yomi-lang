## 10.6 演出のパッケージの状態と合図

- `audio`・`image`・`screen`（yomi-present）は、コマンドを実行しても止まらず、合図（`Package::Cues`）に足す（[3.6](../03-packages.md#36-ホストが状態を読む)）。プラグインは、実行が止まるたび（`YomiCommand` を出す前、`event::wait`・`flow::wait` に入る前、終わる前）に、`vm.cue_order()` の順で、合図を `YomiAudioCue`・`YomiImageCue`・`YomiScreenCue` として出す。台本で書いた順に出る。`event::emit`（yomi-std。[packages/event.md](../../packages/event.md)）の合図も、同じ順の中で `YomiEmitted` として出す。 <!-- rule: bevy-present.cues -->
- **補足**：状態そのもの（表示中の背景・鳴っている音など）は、`YomiRunner::vm()` から `package_state::<P>()` で読める（読むだけ）。
- ロードと巻き戻しの直後は、合図は空になる（古い合図は再生されない）。表示中の状態は、ゲームが `package_state` から作り直す。 <!-- rule: bevy-present.cues-cleared -->
