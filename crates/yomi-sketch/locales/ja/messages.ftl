# 診断・エラーの文面（feature `messages`）。

std-error-gfx-color_out_of_range = { $command } の { $arg } は 0〜1（整数は 0〜255）でなければなりません: { $value }
std-error-gfx-negative_size = { $command } の { $arg } は負にできません: { $value }
std-error-gfx-not_image = { $command }: 画像の図形ではありません
std-error-gfx-too_few_points = { $command }: 点が足りません（{ $count } 点）
std-error-gfx-path_without_start = { $command }: パスは gfx::move_to で始めてください
std-error-frame-invalid_size = frame::size の大きさは 1 以上でなければなりません: { $width } × { $height }
std-error-frame-negative_delta = frame::next に返す経過時間は負にできません: { $value }
std-error-play-invalid_recording = 記録 '{ $name }' は、フレームの記録の形をしていません
std-error-play-negative_count = play::frames の数は負にできません: { $count }
std-error-play-nothing_waits = 次のフレームを待つ流れがありません（ゲームが終わったか、spawn で始めていません）
std-error-play-recording_not_found = 記録 '{ $name }' がありません（tests/recordings/{ $name }.json）
std-error-play-seed_mismatch = 記録 '{ $name }' の種は { $recorded } ですが、テストの種は { $seed } です。#[test(seed = { $recorded })] と書いてください
std-error-play-too_many_frames = テストが { $max } フレームを超えて進めました
std-error-play-too_many_waits = テストの中で終わった `flow::wait` の待ちが { $max } 回を超えました
std-error-play-unanswered = テストは停止点 { $stop } に答えられません（ゲームは play::frame・play::frames・play::recorded で進めます）
