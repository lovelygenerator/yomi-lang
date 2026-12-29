# Texts of diagnostics and errors (feature `messages`).

std-error-gfx-color_out_of_range = { $command }: { $arg } must be from 0 to 1 (from 0 to 255 for integers): { $value }
std-error-gfx-negative_size = { $command }: { $arg } must not be negative: { $value }
std-error-gfx-not_image = { $command }: the shape is not an image
std-error-gfx-too_few_points = { $command }: too few points ({ $count })
std-error-gfx-path_without_start = { $command }: a path must start with gfx::move_to
std-error-frame-invalid_size = the size of frame::size must be 1 or more: { $width } × { $height }
std-error-frame-negative_delta = the elapsed time returned to frame::next must not be negative: { $value }
std-error-play-invalid_recording = the recording '{ $name }' is not a recording of frames
std-error-play-negative_count = the count of play::frames must not be negative: { $count }
std-error-play-nothing_waits = no flow waits for the next frame (the game has ended, or was not started with spawn)
std-error-play-recording_not_found = there is no recording '{ $name }' (tests/recordings/{ $name }.json)
std-error-play-seed_mismatch = the recording '{ $name }' was made with the seed { $recorded }, but the test runs with { $seed }: write #[test(seed = { $recorded })]
std-error-play-too_many_frames = the test gave more than { $max } frames
std-error-play-too_many_waits = more than { $max } waits of `flow::wait` ended in the test
std-error-play-unanswered = a test cannot answer the stop point { $stop } (it takes the game on with play::frame, play::frames and play::recorded)
