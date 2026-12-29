# 診断・エラーの文面（feature `messages`）。

std-error-ui-duplicate_id = { $command } に渡した木に、id "{ $id }" の部品が 2 つあります
std-error-ui-invalid_columns = { $command } に渡した ui::{ $part } の { $arg } は 1 以上でなければなりません（{ $value }）
std-error-ui-invalid_date = { $command } に渡した ui::{ $part } の { $arg } が、日付ではありません（{ $value }）
std-error-ui-invalid_index = { $command } に渡した ui::{ $part } の { $arg } が、選択肢の番号ではありません（{ $value }）
std-error-ui-invalid_weekdays = { $command } に渡した ui::{ $part } の { $arg } には名前が 7 つ要ります（{ $value }）
std-error-ui-invalid_zoom = { $command } に渡した ui::{ $part } の { $arg } は 0 より大きくなければなりません（{ $value }）
std-error-ui-misplaced_link = { $command } に渡した木で、"{ $from }" から "{ $to }" への ui::link が、ui::graph の子ではありません
std-error-ui-negative_size = { $command } に渡した ui::{ $part } の { $arg } は 0 以上でなければなりません（{ $value }）
std-error-ui-not_finite = { $command } に渡した ui::{ $part } の { $arg } は有限の数でなければなりません（{ $value }）
std-error-ui-nothing_shown = ui::show・ui::frame で待っている流れがないので、答えられません
std-error-ui-out_of_unit_range = { $command } に渡した ui::{ $part } の { $arg } は 0.0 から 1.0 の間でなければなりません（{ $value }）
std-error-ui-range_reversed = { $command } に渡した ui::{ $part } の { $arg } が、max より大きくなっています（{ $value }）
std-error-ui-reserved_key = { $command } に渡した ui::canvas の keys に "{ $key }" は書けません（キャンバスから出るためのキーです）
std-error-ui-unknown_anchor = { $command } に渡した木に、ui::popover のそばに置く部品 "{ $id }" がありません
std-error-ui-unknown_id = { $command } が見せている木に、id "{ $id }" で答えられる部品がありません
std-error-ui-unknown_link = { $command } に渡した木で、ui::link の端の部品 "{ $id }" が、同じ ui::graph の子にありません
