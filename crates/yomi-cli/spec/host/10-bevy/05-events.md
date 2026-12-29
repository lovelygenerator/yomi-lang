## 10.5 外部イベント

- ゲームは、`YomiEvent` を出して、`event::wait` で待っている実行へ、イベントを届ける。 <!-- rule: bevy-events.deliver -->
- `name` が、待っている `names` のどれでもなければ、その実行には届かない（捨てる。ほかの実行や、あとの待ちには持ち越さない）。 <!-- rule: bevy-events.unknown-name -->
- 届いた実行は、`event::Outcome` の `Arrived(name, data)` で再開する。期限が切れたら `TimedOut`。 <!-- rule: bevy-events.outcome -->
