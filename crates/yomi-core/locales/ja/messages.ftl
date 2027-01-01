# 診断・エラーの文面（feature `messages`）。

severity-error = エラー
severity-warning = 警告
vm-cost_limit_exceeded = 1 回の実行の仕事の量（コスト）の上限を超えました
vm-interrupted = 実行が中断されました
vm-call_depth_exceeded = 呼び出し（call・fn）の入れ子が、深さの上限を超えました
vm-value_too_large = 値が大きさの上限を超えました
vm-memory_limit_exceeded = 変数が持つ値の合計が、大きさの上限を超えました
vm-index_out_of_range = list の添字 { $index } が範囲外です（要素は { $len } 個）
vm-key_not_found = map にキー { $key } がありません
vm-integer_overflow = 整数がオーバーフローしました
vm-division_by_zero = 0 で割りました
vm-non_finite_float = 小数の演算の結果が、数として表せません（NaN か無限大）
vm-float_out_of_range = 小数が、整数の範囲に収まりません
vm-not_stopped = 台本は停止していません
vm-already_stopped = 台本はすでに停止しています
vm-fiber-failed = 流れ { $fiber } が実行時エラーで終わりました（ほかの流れは続きます）：{ $error }
vm-ended = 台本はすでに終わっています
vm-poisoned = エラーのあとは、台本を続けられません
vm-bad_input = 入力の型が合いません（期待: { $expected }、実際: { $found }）
vm-start_label_not_found = 開始のラベル '{ $name }' がありません
vm-command_missing = プログラムが使うコマンドか変数 '{ $name }' が登録されていません
vm-command_failed = { $code }
vm-unknown_variable = 変数 '{ $name }' がありません
vm-unknown_frame = フレーム { $frame } はありません（call_stack の範囲の外です）
vm-save_too_large = セーブが大きすぎて書き出せません（スキーマ表かペイロードが 4 GiB 以上です）
vm-corrupt_program = バイト列から読んだコンパイル済みのプログラムが壊れています。命令が扱えない値に出会いました（壊れていないバイト列から読み直してください）
vm-requires_failed = { $name } に入るときの条件 { $condition } が成り立ちません（{ $values }）
vm-ensures_failed = { $name } から戻るときの条件 { $condition } が成り立ちません（{ $values }）
vm-invariant_failed = モジュール { $name } の不変条件 { $condition } が成り立ちません（{ $values }）
vm-slice_serialize = パッケージ '{ $name }' の状態を保存できません
vm-invalid_random_range = random の最小（{ $min }）が最大（{ $max }）より大きいです
vm-invalid_random_stream = 乱数の系列の名前は 1〜64 バイトにしてください（'{ $name }'）
vm-too_many_random_streams = 1 つの VM で使える名前つきの乱数の系列は { $limit } 個までです
vm-invalid_clamp_range = clamp の下限（{ $lo }）が上限（{ $hi }）より大きいです
vm-negative_divisor = unsigned_rem の割る数が負です（{ $n }）
vm-negative_exponent = pow の指数が負です（{ $exp }）
vm-negative_sqrt = 負の数（{ $x }）の平方根は求められません
vm-empty_remap_range = remap の元の範囲が空です（両端が { $from }）
vm-invalid_count = { $method } に数 { $value } は渡せません（{ $method ->
    [chunks] 1 以上
    [windows] 1 以上
    [step_by] 1 以上
    [rotate_left] 0 以上で、要素の数以下
    [rotate_right] 0 以上で、要素の数以下
   *[other] 0 以上
}）
vm-empty_pattern = { $method } には空の文字列を渡せません
vm-too_many_fibers = 同時に生きているファイバーは { $limit } 個までです
vm-deadlock = { $reason ->
    [self_join] 流れが自分自身の手札を join したので、終わらない待ちになりました（行き詰まり）
    [recv] すべての流れが join・recv・send で待っていて、どれも動けません（行き詰まり）。ファイバー { $receiving } が、閉じていないチャネルの recv で待っています（close() で閉じます。defer で閉じると忘れません）
    [recv_main] すべての流れが join・recv・send で待っていて、どれも動けません（行き詰まり）。流れ { $receiving }（0 は本流）が、閉じていないチャネルの recv で待っています（close() で閉じます。defer で閉じると忘れません）
    [send] すべての流れが join・recv・send で待っていて、どれも動けません（行き詰まり）。ファイバー { $receiving } が、満杯の容量つきチャネルの send で待っています（受け手が recv() する必要があります。待たずに送るには try_send() を使います）
    [send_main] すべての流れが join・recv・send で待っていて、どれも動けません（行き詰まり）。流れ { $receiving }（0 は本流）が、満杯の容量つきチャネルの send で待っています（受け手が recv() する必要があります。待たずに送るには try_send() を使います）
   *[waiting] すべての流れが join・recv・send で待っていて、どれも動けません（行き詰まり）
}
vm-fiber_not_stopped = ファイバー { $fiber } は停止点で止まっていません
vm-channel_closed = 閉じたチャネルに send しました
vm-channel_full = 容量つきチャネルが満杯です
vm-not_broadcast_channel = ブロードキャストチャネルではないため subscribe できません
vm-not_implemented = まだ実装されていません：{ $message }
vm-not_implemented-bare = まだ実装されていません
vm-lambda_not_saveable = モジュールの変数 { $name } に、ラムダ式の値は入れられません（名前のある fn だけを入れられます）
vm-assertion_failed = 検査が通りません：{ $condition }
vm-assertion_failed-message = 検査が通りません：{ $condition }：{ $message }
vm-assertion_failed-values = 検査が通りません：{ $condition }（左：{ $left }、右：{ $right }）
vm-assertion_failed-values-message = 検査が通りません：{ $condition }：{ $message }（左：{ $left }、右：{ $right }）
vm-answer_out_of_range = 入力がホストの決めた範囲の外です（{ $place } = { $value }、範囲 { $range }）
vm-invalid_radix = 基数 { $radix } は範囲の外です（2〜36）
vm-str_index = 文字列のバイト位置 { $index } が、範囲の外か文字の途中です（文字列は { $len } バイト）
vm-invalid_shift = シフトの量 { $amount } は範囲の外です（0〜63。回転は 0 以上）
vm-no_sources = バイト列から読んだコンパイル済みのプログラムはソースを持たないので、REPL と式の評価には使えません
vm-snapshot_mismatch = スナップショットは、別のプログラムのものです
vm-persistent_data = 永続データを読めません: { $reason }
vm-no_choice_available = 選べる選択肢が 1 つもありません（if がすべて偽か、once の選び済みです）
vm-choice_out_of_range = 選択の番号 { $index } が範囲外です（選択肢は { $count } 個）
vm-located = { $message }（{ $label } の { $line } 行目）
vm-located-label = { $message }（{ $label }）
std-error-core-state_type_mismatch = パッケージ { $package } の状態の型が合いません
std-error-core-persistent_type_mismatch = パッケージ { $package } の永続スライスの型が合いません
std-error-core-dep_not_declared = パッケージ { $package } は、{ $dep } を DEPENDS に宣言していません
std-error-core-dep_not_registered = 依存先のパッケージ { $dep } が登録されていません
std-error-core-dep_is_self = 自分自身は dep で読めません（state を使う）
std-error-core-bad_args = コマンド { $name } の引数の型が合いません
std-error-core-arg_out_of_range = コマンド { $command } の引数 { $param } が範囲の外です（{ $value }、範囲 { $range }）
std-error-core-return_out_of_range = コマンド { $command } の戻り値が範囲の外です（{ $value }、範囲 { $range }）
std-error-core-package_slice_missing = パッケージの状態スライスが見つかりません
std-error-core-decl_only_function = 宣言ファイルから作った登録表では、コマンドを実行できません
load-bad_magic = この種類の Yomi のファイル（セーブ・永続データ・コンパイル済みのプログラム）ではありません
load-unsupported_version = 知らない形式の版です（{ $version }）
load-checksum_mismatch = ファイルが壊れています（チェックサムが合いません）
load-corrupt = ファイルが壊れています
load-label_not_found = 保存したラベル '{ $name }' が、この台本にありません
load-module_mismatch = このセーブは、台本にないモジュール '{ $name }' のものです
load-command_missing = 台本が使うコマンドか変数 '{ $name }' が登録されていません
load-package_slice = セーブから、パッケージ '{ $name }' の状態を戻せません
load-save_from_newer_version = このセーブは、台本より新しい版（{ $saved }）のものです（台本の版は { $current }）
load-save_version_unsupported = このセーブの版（{ $saved }）は古すぎて読めません（読める最も古い版は { $min }）
load-save_from_newer_version-package = このセーブのパッケージ '{ $package }' の版（{ $saved }）は、プログラムの版（{ $current }）より新しいです
load-save_version_unsupported-package = このセーブのパッケージ '{ $package }' の版（{ $saved }）は古すぎて読めません（読める最も古い版は { $min }）
load-schema_mismatch = 変数の型が、セーブと台本で合いません: { $vars }
load-migrate_failed = 変数の移行（migrate）に失敗しました: { $vars }
load-stop_args_failed = 保存した停止点の引数を作り直せませんでした
load-version_mismatch = このコンパイル済みのプログラムは Yomi { $version } で書き出したものです。この版でコンパイルし直してください
load-registry_mismatch = このコンパイル済みのプログラムは、違うコマンド・型の宣言で作ったものです。コンパイルし直してください
load-header_checksum_mismatch = ファイルが壊れています（ヘッダのチェックサムが合いません）
load-unsupported_flags = 知らないフラグを持つファイルです（{ $flags }）
load-unsupported_revision = 新しい Yomi で書いたファイルです（追補 { $revision }）。Yomi を更新してください
load-length_mismatch = ファイルが途中で切れているか、後ろに余分なバイトがあります
load-position_lost = '{ $label }' の位置を、この台本では保てないので、ロードしませんでした（保存した停止点のまわりの台本が変わっています。始め直してよいときは、Lenient でロードします）
load-position_lost-locals = '{ $label }' の位置を、この台本では保てないので、ロードしませんでした（停止点の後で使う変数の値が、セーブにありません: { $locals }。始め直してよいときは、Lenient でロードします）
decl-error-at = { $message }（場所: { $path }）
decl-error-syntax = 宣言ファイルが JSON として読めません（{ $line } 行 { $col } 桁）
decl-error-too_large = 宣言ファイルが大きすぎます
decl-error-too_deep = 宣言ファイルの入れ子が深すぎます
decl-error-not_decls = Yomi の宣言ファイルではありません（format が "yomi-decls" でなければなりません）
decl-error-unsupported_version = 読めない版数の宣言ファイルです: { $version }
decl-error-missing_field = 必要な項目がありません
decl-error-wrong_type = 項目の JSON の型が合いません
decl-error-invalid_type = 型の名前が正しくありません: { $found }
decl-error-invalid_value = 値が正しくありません
decl-error-registry = 宣言が登録表として正しくありません: { $reason }
decl-error-out_of_range = 値 { $value } が範囲 { $range } の外です
vm-decl_only_registry = 宣言ファイルから作った登録表では、台本を実行できません（検査だけに使えます）
vm-value_too_deep = 値の入れ子が上限（{ $limit } 段）を超えました
vm-fixed_overflow = fixed の演算の結果が、fixed の範囲を超えました
vm-fixed_out_of_range = to_fixed の結果が、fixed の範囲に収まりません
vm-not_idle = 今はラベルを始められず、fn も呼べません（`start_label` は待機中だけ、`jump_label`・`call_fn` は待機中と停止中だけ）
vm-entry_not_found = ラベルか fn '{ $name }' がありません
vm-entry_not_callable = '{ $name }' は、ホストから始められない・呼べません（{ $reason ->
    [yields] ブロックを受け取るラベルです
    [generic] 型引数を持つ fn です
    [mut_ref] 書き換える引数（&mut）を持つ fn です
   *[other] { $reason }
}）
vm-arg_mismatch = '{ $name }' の引数が合いません（{ $position } 番目: { $expected } が要りますが、{ $found } でした）
vm-arg_count = '{ $name }' の引数は { $expected } 個ですが、{ $found } 個渡されました
load-decl_only_registry = 宣言ファイルから作った登録表では、セーブをロードできません（検査だけに使えます）
text-error-invalid_escape = { $key } の訳文に、使えないエスケープがあります: { $found }
text-error-invalid_placeholder = { $key } の訳文に、${"{n}"}（n は 1 以上の整数）でない埋め込みがあります: { $found }
text-error-missing_tab = キーと訳文を分ける TAB がありません
text-error-empty_key = キーが空です
text-error-duplicate_key = キー { $key } が 2 度あります
text-error-unknown_directive = 知らない指示です: @{ $name }（使えるのは @lang だけです）
text-issue-missing = { $key } の訳がありません
text-issue-unused = { $key } の訳は使われていません（台本にその行がありません）
text-issue-stale = { $key } の原文は、訳したあとに変わっています
text-issue-bad_number = { $key } の訳が ${"{"}{ $number }{"}"} を使っていますが、原文の埋め込みは { $count } 個です
diag-unexpected_token = 思いがけない字句です: { $found }{ $found ->
    [as] （as の変換はありません。to_int(x)・to_float(x)・to_fixed(x) で書きます）
   *[other] {""}
}
diag-unterminated_string = 文字列リテラルが閉じていません
diag-unterminated_comment = ブロックコメントの /* が、*/ で閉じていません
diag-invalid_escape = 使えないエスケープです: { $found }
diag-invalid_number = 数値として読めません: { $text }
diag-full_width_space = コードの中に全角スペースがあります
diag-unknown_name = 宣言されていない名前です: '{ $name }'
diag-unknown_name-jumped = （label '{ $jumped_from }' の同じ名前の変数は、jump で破棄されています。モジュールの変数に入れてください）
diag-unknown_command = '{ $name }' という fn も、登録されたコマンドもありません{ $name ->
    [print] （文字を出すときは、label の中で @ui::say("…") と書きます）
    [println] （文字を出すときは、label の中で @ui::say("…") と書きます）
    [max] （メソッドで a.max(b) と書きます）
    [min] （メソッドで a.min(b) と書きます）
   *[other] {""}
}
diag-invalid_command_use = { $reason ->
    [select_arm] 'select' の腕に書けるコマンドは停止型だけです。'{ $name }' は止まりません
    [query_with_at] 問い合わせ型のコマンド '{ $name }' には、'@' を付けません。式の中で '{ $name }(…)' と書きます
    [needs_at] { $kind ->
        [stop] 停止型
       *[other] 副作用型
    }のコマンド '{ $name }' は、式の中では呼べません。'@{ $name }(…)' と文で書くか、'let'・'=' の右辺・'return' の値・文の 'match'・'if let'・'while let' の対象の全体に書きます
    [mid_expr] { $kind ->
        [fn] 式の途中には '@' を書けません。fn '{ $name }' の値を使うときは、'@' を付けずに '{ $name }(…)' と書きます
        [query] 式の途中には '@' を書けません。問い合わせ型のコマンド '{ $name }' は、'@' を付けずに '{ $name }(…)' と書きます
       *[other] { $kind ->
        [stop] 停止型
       *[other] 副作用型
    }のコマンド '{ $name }' は、式の途中では呼べません。'@{ $name }(…)' と文で書くか、'let'・'=' の右辺・'return' の値・文の 'match'・'if let'・'while let' の対象の全体に書きます
    }
    [compound_assign] { $kind ->
        [fn] '+=' などの複合代入の右辺には、'@' を書けません。fn '{ $name }' は、'@' を付けずに '{ $name }(…)' と書きます
        [query] '+=' などの複合代入の右辺には、'@' を書けません。問い合わせ型のコマンド '{ $name }' は、'@' を付けずに '{ $name }(…)' と書きます
       *[other] '+=' などの複合代入の右辺には、'@' の呼び出し（'{ $name }'）を書けません。先に 'let' で受けてから代入します
    }
   *[other] '+=' などの複合代入の右辺には、'@' の呼び出し（'{ $name }'）を書けません。先に 'let' で受けてから代入します
}
diag-stop_call_without_at = '{ $name }' はここで止まります。止まる場所が見えるように、'@' を付けて呼びます（`@{ $name }(…)`）
diag-possible_missing_at = '{ $name }' の呼び出しに見える素の行です。呼ぶときは '@' を付けます（本文のままにするときは、行頭に '\' を付けます）
diag-possible_mistyped_statement = '{ $name }' で始まるこの素の行は、打ち間違えた文に見えますが、本文として表示されます。文を直すか、本文のままにするときは行頭に '\' を付けます
diag-possible_missing_dollar = {"'{"}{ $name }{"}'"} は、ただの文字です。値を埋め込むときは {"'${"}{ $name }{"}'"} と書きます
diag-expected_call_after_at = '@' の後ろには、呼び出し（'名前(…)'・'パス::名前(…)'・'受け手.メソッド(…)'）を書きます（'( )' は省けません）
diag-expected_arg_separator = 引数の後ろには ',' か ')' を書きます（見つかったもの: { $found }）
diag-arg_type_mismatch = '{ $name }' の引数 '{ $arg }' の型が合いません（期待: { $expected }、実際: { $found }）
diag-assign_to_read_only = '{ $name }' は読み取り専用なので、代入できません
diag-unknown_label = 存在しないラベルです: '{ $name }'
diag-unknown_type = 知らない型の名前です: '{ $name }'
diag-unknown_type-new = （'{ $new }' と書きます）
diag-unknown_type-advice = { $form ->
    [width] （整数・小数の幅は 1 つだけです。{ $near } と書きます）
    [set] （集合の型はありません。map<T, ()> か list の unique で書きます）
    [sorted] （map<K, V> を使います。挿入した順を保つので、順が要るところでキーを並べ替えます）
    [holder] （値をそのまま持ちます。{ $name }<T> の代わりに T と書きます）
    [tuple] （タプルの型 (A, B) で書きます）
    [any] （どの値でも入る型はありません。入りうる型を並べた enum か、型引数で書きます）
    [fn] （関数の型 fn(A, B) -> R で書きます）
   *[type] {""}
}
diag-type_mismatch = 型が合いません（期待: { $expected }、実際: { $found }）
diag-condition_not_bool = 条件式は bool でなければなりませんが、{ $found } です
diag-arg_count = '{ $name }' の引数は { $expected } 個ですが、{ $found } 個渡されています
diag-unknown_argument = '{ $name }' には、'{ $arg }' という名前の引数がありません
diag-duplicate_argument = '{ $name }' の引数 '{ $arg }' を 2 回渡しています
diag-missing_argument = '{ $name }' の引数 '{ $arg }' が渡されていません
diag-argument_out_of_order = '{ $name }' の名前つきの引数 '{ $arg }' は、宣言の順に書いてください
diag-positional_after_named = '{ $name }' の名前つきの引数の後ろに、位置で渡す引数があります
diag-required_after_default = '{ $name }' の引数 '{ $arg }' は既定値を持たないので、既定値を持つ引数の後ろには置けません
diag-duplicate_name = 名前 '{ $name }' はすでに定義されています。別の名前にしてください
diag-fn_signature_changed = fn '{ $name }' は、引数と戻り値の型が前と同じときだけ書き直せます。型を変えるときは、別の名前にしてください
diag-duplicate_stable_id = 安定 ID '{ $id }' が、同じラベルの中で重なっています
diag-invalid_stable_id = 安定 ID '{ $id }' の形が正しくありません（英小文字・数字・_ で 32 文字まで）
diag-stable_id_not_allowed = { $reason ->
    [effect] 副作用型コマンドの行に、安定 ID '{ $id }' は付けられません（安定 ID を付けられるのは、本文の行・選択肢・停止型コマンドの行です）
   *[fn] 関数を呼ぶ行に、安定 ID '{ $id }' は付けられません（安定 ID を付けられるのは、本文の行・選択肢・停止型コマンドの行です）
}
diag-unbound_sugar = { $kind ->
    [plain] 素の行
    [quote] 引用行
   *[choice] 選択肢
}に、コマンドが束縛されていません
diag-unterminated_block = ブロックが閉じていません
diag-unexpected_close = 対応する開きのない { "}" } があります
diag-else_without_if = 'if' のない 'else' です
diag-statement_outside_label = ラベルの外に、文や本文があります（モジュール全体の変数は 'save var 名前: 型 = 値' と書きます）
diag-not_constant = ここには定数（コンパイルのときに値が決まる式）を書きます
diag-name_not_callable = '{ $name }' は関数ではないので、'{ $name }(…)' の形では呼べません
diag-not_callable = '{ $type }' の値は、関数ではないので呼べません
diag-unused_type_param = 型引数 '{ $name }' が、引数・戻り値・フィールドの型にも impl の対象の型にも現れません（型を決められません）
diag-constraint_not_met = { $form ->
    [type] 型 '{ $type }' が、{ $constraint } を満たしません
   *[param] 型引数 '{ $name }' に入る型 '{ $type }' が、{ $constraint } を満たしません
}
diag-missing_impl_method = '{ $type }' への '{ $trait }' の impl に、'{ $name }' がありません
diag-cannot_delegate = { $reason ->
    [const] '{ $trait }' の関連定数 '{ $name }' は、by でフィールドに任せられません。impl に値を書いてください
    [mut_param] '{ $trait }' の '{ $name }' は、by でフィールドに任せられません（&mut の引数があります）。impl に書いてください
    [self_inside] '{ $trait }' の '{ $name }' は、by でフィールドに任せられません（Option<Self> のように Self を中に持つ型を使っています）。impl に書いてください
    [other_fields] '{ $trait }' の '{ $name }' は、by でフィールドに任せられません（self を取らずに Self を返すのに、型にほかのフィールドがあります）。impl に書いてください
    [no_field_type] '{ $trait }' の '{ $name }' は、by でフィールドに任せられません（self を取らない関数で、フィールドの型が分かりません）。impl に書いてください
   *[other] '{ $trait }' の '{ $name }' は、by でフィールドに任せられません。impl に書いてください
}
diag-missing_supertrait_impl = '{ $type }' は '{ $trait }' を実装していますが、その親トレイト '{ $supertrait }' を実装していません
diag-cyclic_supertrait = トレイト '{ $name }' が、自分の親トレイトになっています
diag-unknown_impl_method = トレイト '{ $trait }' に、'{ $name }' はありません
diag-impl_signature_mismatch = '{ $name }' の引数か戻り値の型が、トレイトの宣言と違います
diag-invalid_impl_target = { $reason ->
    [type_args] '{ $type }' の型引数には、impl の型引数をそのまま並べて書きます（impl<A, B> … for Pair<A, B>）
    [inherent] '{ $type }' には、固有の impl を書けません（書けるのは、同じモジュールで宣言した struct・enum だけです）
   *[type] '{ $type }' には impl を書けません
}
diag-structural_trait_impl = Key・Serializable は型の形で決まるので、'{ $type }' に impl を書けません
diag-invalid_operator_type = 演算子のトレイトの右辺の型・Output に、'{ $type }' は書けません（関数の型・dyn などは書けません）
diag-orphan_impl = '{ $type }' への '{ $trait }' の impl は、型かトレイトのモジュールに書きます
diag-duplicate_impl = '{ $type }' への '{ $trait }' の impl は、すでにあります
diag-invalid_dyn = { $reason ->
    [associated_fn] '{ $trait }' は self を取らない関数を持つので、dyn にできません
    [generic_method] '{ $trait }' は型引数を持つメソッドを持つので、dyn にできません
    [associated_type] '{ $trait }' の関連型 { $name } の型を書いてください（dyn { $trait }<{ $name } = …>）
    [operator] '{ $trait }' は演算子のトレイトなので、dyn にできません
    [structural] '{ $trait }' は型の形で決まるトレイトなので、dyn にできません（制約にだけ書けます）
   *[other] '{ $trait }' は self 以外で Self を使うので、dyn にできません
}
diag-dyn_pattern_type = ここに '{ $type }' の型のパターンは書けません
diag-generic_fn_value = 型引数を持つ '{ $name }' は、関数の値にできません
diag-private_item = { $vis ->
    [restricted] '{ $name }' は公開範囲の外なので、このモジュールからは使えません（宣言の pub(…) の公開範囲を広げます）
   *[private] '{ $name }' は非公開なので、ほかのモジュールからは使えません（宣言に pub を付けると公開されます）
}
diag-private_field = { $vis ->
    [restricted] '{ $type }' のフィールド '{ $field }' は公開範囲の外なので、このモジュールからは使えません（フィールドの pub(…) の公開範囲を広げます）
   *[private] '{ $type }' のフィールド '{ $field }' は非公開なので、ほかのモジュールからは使えません（フィールドに pub を付けると公開されます）
}
diag-pub_not_allowed = { $what ->
    [reexport] pub use では、std::f64::consts そのものは再公開できません（定数を pub use std::f64::consts::PI や ::* で再公開します）
    [trait_method] trait のメソッドには pub を書けません（trait を公開すればメソッドも公開されます）
    [trait_impl_method] trait の impl のメソッドには pub を書けません（trait を公開すればメソッドも公開されます）
    [variant] enum のバリアントには pub を書けません（enum を公開すればバリアントも公開されます）
    [variant_field] enum のバリアントのフィールドには pub を書けません（enum を公開すればフィールドも公開されます）
   *[other] '{ $what }' の前には pub を書けません
}
diag-private_removed = private はなくなりました。宣言は pub を付けない限り非公開です（private を消してください）
diag-invalid_visibility = pub( ) の中には crate・super・self か、in と crate・self・super で始まるパスを書きます
diag-visibility_not_ancestor = { $path } は、この宣言を含むモジュールではありません（pub(in …) には、宣言のあるモジュールか、その上のモジュールを書きます）
diag-unexpected_eol = 行が途中で終わっています
diag-too_deep = 式の入れ子が深すぎます（{ $limit } 段まで）
diag-expr_too_long = 式が長すぎます（項は { $limit } 個まで）
diag-type_too_deep = 型の入れ子が深すぎます（{ $limit } 段まで）
diag-type_too_large = 型が大きすぎます（中に入る型や値は { $limit } 個まで）
diag-const_too_large = 定数と初期値の値が、合わせて大きすぎます（{ $limit } バイトまで）
diag-type_param_unknown = 'impl { $trait }' の本体では、'{ $name }' が何の型かで決まるもの（'{ $name }::default()' など）を使えません。この実装は値だけを見て選ばれるので、'{ $name }' の型が分かりません
diag-block_too_deep = ブロックの入れ子が深すぎます（{ $limit } 段まで）
diag-too_many_registers = ラベル・fn 1 つが使うレジスタが多すぎます（{ $limit } 個まで）
diag-invalid_operation = この型には '{ $op }' を使えません: { $type }
diag-declaration_not_allowed = { $what ->
    [impl_const] 型引数を持つ impl には、関連定数を書けません
   *[other] ラベル・fn の中には、'{ $what }' の宣言を書けません
}
diag-outside_loop = '{ $what }' はループ（while・for・loop）の中だけで使えます
diag-shadowed_builtin = 組み込み関数と同じ名前 '{ $name }' の変数を宣言しています（組み込み関数は使えなくなります）
diag-import_not_first = 'use' は、ほかの宣言より前に書きます
diag-legacy_import = 'import' は旧い書き方です。'use' と書きます
diag-legacy_path_dot = '{ $written }' は旧い書き方です。'{ $suggestion }' と書きます（モジュール・パッケージ・型の中の名前は '::' でたどります）
diag-legacy_math_function = '{ $name }' は数の型のメソッドに置き換わりました。'{ $suggestion }' と書きます
diag-operator_trait_constraint = 制約 '{ $trait }' には、結果の型を書きます（`{ $trait }<Output = T>`）
diag-invalid_infix_fn = infix fn '{ $name }' は、既定値のない引数 2 つと戻り値の型が要り、名前に文脈つきの語は使えません
diag-invalid_const_fn = { $reason ->
    [type_params] const fn '{ $name }' は型引数を持てません
   *[other] const fn '{ $name }' はトレイトの宣言の中に書けません（トレイトの impl に書きます）
}
diag-const_fn_violation = { $what ->
    [fn] const fn の中では const fn だけを呼べます。'{ $name }' は const fn ではありません
    [command] const fn の中ではコマンド '{ $name }' を呼べません
    [builtin] const fn の中では '{ $name }' を呼べません
    [variable] const fn の中では変数 '{ $name }' を読めません（定数だけ）
    [trait] const fn の中ではトレイトの実装 '{ $name }' を使えません
   *[other] const fn の中では '{ $name }' を値として使えません
}
diag-invalid_type_arg = { $reason ->
    [not_struct] '{ $type }' は '{ $name }' の型引数にできません（struct でなければなりません）
    [generic] '{ $type }' は '{ $name }' の型引数にできません（型引数を持たない struct でなければなりません）
   *[other] '{ $type }' は '{ $name }' の型引数にできません（フィールド `{ $field }` がありません）
}
diag-invalid_break_value = { $reason ->
    [while] while は値を持って抜けられません（値を返せるのは式の loop だけ）
    [for] for は値を持って抜けられません（値を返せるのは式の loop だけ）
    [stmt] この loop は文なので、値を持って抜けられません（値を受ける位置に書きます：let x = loop {"{"}）
    [missing] この break は式の loop を抜けるので、値が要ります（break 値）
   *[other] この式の loop には、値を持って抜ける break がありません
}
diag-unlabeled_break_in_block = '{ $what }' ではラベルつきのブロックを抜けられません（break 'ラベル 値 と書きます）
diag-duplicate_discriminant = バリアント '{ $name }' の判別値 { $value } が、ほかのバリアントと重なっています
diag-ambiguous_name = '{ $name }' は、ここでは複数の名前を指せます: { $candidates }（パスを付けて書きます）
diag-cyclic_type_alias = 型の別名 '{ $name }' が、ほかの別名を通して自分自身を指しています
diag-open_range_not_allowed = 端のない範囲は、list・str の部分の添字（xs[2..]）、get の引数（s.get(2..)）とパターンにだけ書けます
diag-char_literal_too_long = 文字（char）のリテラルには 1 文字だけ書けます。文字列は "{ $text }"（str）と書きます
diag-not_infix = '{ $name }' は中置の関数ではありません。呼び出しの形で書くか、'infix fn' で宣言します
diag-builtin_name = '{ $name }' は値を作る組み込みの名前なので、名前には使えません
diag-internal_command = '{ $name }' は、そのパッケージのソースの中からだけ呼べます
diag-value_not_allowed = '{ $value }' は、'{ $command }' の '{ $param }' に許された値ではありません
diag-literal_required = '{ $command }' の '{ $param }' には、リテラルを書いてください（変数や式は書けません）
diag-key_not_allowed = '{ $key }' は、'{ $command }' の '{ $param }' に、'{ $value }' のときに許されたキーではありません
diag-value_out_of_range = { $value } は、'{ $command }' の '{ $param }' の範囲 { $range } の外です
diag-invalid_package_source = パッケージ '{ $package }' のソースには、{ $what ->
    [variable] 変数
   *[identity] 'identity'
}を宣言できません
diag-unknown_module = 存在しないモジュールです: '{ $name }'{ $name ->
    [map] （空の map は map {"{}"} と書きます）
    [Map] （空の map は map {"{}"} と書きます）
    [list] （空の list は [] と書きます）
    [List] （空の list は [] と書きます）
   *[other] {""}
}
diag-unexpected_package = '{ $name }' はパッケージなので、ここには書けません（ここに書けるのはモジュールです）
diag-unknown_item = '{ $name }' が指すものがありません（そのモジュール・パッケージに、最後の名前がありません）
diag-not_an_enum = '{ $name }' の型は enum ではありません（use でバリアントを入れられるのは enum だけです）
diag-module_not_imported = モジュール '{ $name }' を use していません（'use { $path }' と書きます）
diag-duplicate_module = モジュール名 '{ $name }' が重なっています
diag-unknown_dsl = DSL '{ $name }' はありません（ファイル名は 名前.yomi か 名前.script.yomi にします）
diag-dialect_converter_missing = 方言 '{ $name }' の変換のモジュールが、設定にありません（yomi.toml の [dialects] などに書きます）
diag-dialect_feature_disabled = 方言 '{ $name }'（ファイルとブロックの埋め込み）は、feature unstable-dialect がないので使えません
diag-dialect_not_formattable = 方言 '{ $name }' のファイルは、その変換が整えます（コアのソースの整形には渡せません）
diag-dialect_cycle = 方言 '{ $dialect }' の変換が、その方言で書いたモジュール '{ $module }' を使っています
diag-dialect_failed = 方言 '{ $dialect }' の文字列を変換できません（{ $reason ->
    [reserved_name] 方言の名前が予約されています
    [converter_not_found] 変換のモジュールが見つかりません
    [no_lower] 変換に fn lower(input: dialect::Input) -> dialect::Lowered がありません
    [runtime_error] 変換が { $detail } で止まりました
    [bad_result] 変換が dialect::Lowered でない値を返しました
    [lines_mismatch] 行の対応の数が変換後のソースの行数と合いません
   *[other] { $reason }
}）
diag-dialect_error = { $message }（方言 '{ $dialect }'）
diag-dialect_warning = { $message }（方言 '{ $dialect }'）
diag-invalid_embed_head = ブロックの埋め込みは、script 方言の名前 {"{"} か script {"{"} と書き、{"{"} で行を終えます
diag-unclosed_embed = ブロックの埋め込みが閉じていません（script の行と同じ字下げで、{"}"} だけの行を書きます）
diag-embed_not_allowed = ブロックの埋め込みは、コア言語のファイル（.yomi）の最上位にだけ書けます（埋め込みの中と台本DSLのファイルには書けません）
diag-script_syntax_in_core = コア言語のファイル（.yomi）に台本DSLの構文（{ $what ->
    [plain] 素の行
    [quote] 引用行
    [id] 安定 ID の #id
    [jump] jump の文
    [once] 選択肢の once
   *[choice_text] 選択肢の文
}）があります。{ $what ->
    [plain] 文として読めない行です。綴りを確かめるか、台本DSLの本文のつもりなら、ファイル名を 名前.script.yomi に変えてください
   *[other] ファイル名を 名前.script.yomi に変えてください
}
diag-rust_only_syntax = { $what ->
    [mod] '{ $name }' は Rust の書き方です。モジュールはファイル（a.yomi・a/b.yomi）で、'use a' で使います
    [static] '{ $name }' は Rust の書き方です。変わらない値は 'const'、セーブに入る変数は 'save var' で書きます
    [extern_crate] '{ $name }' は Rust の書き方です。パッケージは yomi.toml の [dependencies] に書きます
    [attribute] '{ $name }' のような属性は Rust の書き方で、書けません。#[derive(…)] は要りません（比較・表示・写しは組み込みです）
    [assert] '{ $name }' は Rust の書き方です。Yomi では関数なので、'!' を取って書きます（assert(条件)・assert_eq(左, 右)・assert_ne(左, 右)）
    [macro] '{ $name }' のようなマクロは Rust の書き方です。println!・print! は @ui::say(…) か "…${"{"}x{"}"}…" の文字列、format! は "…${"{"}x{"}"}…"、vec! は […]、panic! は todo(…) か Result で書きます
    [unsafe] '{ $name }' は Rust の書き方で、要りません。台本はいつもホストの中で安全に動きます
    [lifetime] { $name } のようなライフタイムは Rust の書き方です。参照の型はないので書きません（&T は値と同じです）
   *[box] '{ $name }' は Rust の書き方です。値をそのまま持ちます（再帰する型もそのまま書けます）
}
diag-foreign_syntax = { $form ->
    [await_fiber] '{ $what }' はほかの言語の書き方です。ファイバーの終わりを待つときは、'join 手札' か '手札.join()' と書きます
    [await_channel] '{ $what }' はほかの言語の書き方です。チャネルの次の値を待つときは、'recv 受ける側' か '受ける側.recv()' と書きます
    [await_label] '{ $what }' はほかの言語の書き方です。ラベルを呼んで終わりを待つときは、'call ラベル(…)' と書きます
    [await_command] '{ $what }' はほかの言語の書き方です。止まるコマンドは、'@コマンド(…)' と書くだけで終わりを待ちます
    [await_nothing] '{ $what }' はほかの言語の書き方です。ここでは要らないので、'{ $what }' を消します
    [await] '{ $what }' はほかの言語の書き方です。ファイバーは 'join 手札'、チャネルは 'recv 受ける側'、ラベルは 'call ラベル(…)'、止まるコマンドは '@コマンド(…)' で待ちます
    [declare] '{ $what }' はほかの言語の書き方です。書き換える変数は、label・fn の中では 'let mut'、外では 'save var 名前: 型 = 値' で宣言します
    [replace] '{ $what }' はほかの言語の書き方です。'{ $new }' と書きます
    [not] '{ $what }' はほかの言語の書き方です。'!' と書きます（!a・!(a && b)）
    [function] '{ $what }' はほかの言語の書き方です。'fn 名前(引数: 型) -> 型 {"{"} … {"}"}' と書きます
    [nullable_type] 値がないことのある型は 'T?' ではなく Option<T> と書きます
    [bracket_type] 型引数は '[…]' ではなく '<…>' で囲みます
    [array_type] リストの型は '[T]' ではなく list<T> と書きます
    [union_type] 'A | B' のような型はありません。値がないことがあるなら Option<T>、いくつかの型のどれかなら enum で書きます
    [function_type] 関数の型は 'fn(A, B) -> R' と書きます
   *[choice_title] choice に問いは書けません。前の行に @ui::say("…") と書き、'choice {"{"}' と続けます
}
diag-foreign_syntax-new = （'{ $new }' と書きます）
diag-invalid_module_name = '{ $name }' はモジュール名として使えません（予約語でない識別子にしてください）
diag-own_module_path = モジュールの中では、自分の名前 '{ $name }' は書きません。名前だけで書くか、'self::' を付けます
diag-import_hides_builtin_type = 'use { $path }' の名前 '{ $name }' は、組み込みの型 '{ $name }' を隠してしまいます。'as' で別の名前を付けてください
diag-import_hides_builtin_type-std = '{ $name }' は組み込みの型です。'use { $path }' は要りません
diag-package_alias = パッケージ '{ $name }' に 'as' で別名は付けられません
diag-duplicate_import = '{ $name }' はすでに use しています（'as' で別名を付けられます）
diag-unused_import = '{ $name }' を use していますが、使っていません
diag-unused_variable = '{ $name }' を宣言していますが、読んでいません
diag-unused_mut = '{ $name }' に mut を付けていますが、書き換えていません（mut を消します）
diag-jump_to_callable_label = '{ $name }' は引数か戻り値の型を持つか、ブロックを受け取るので、jump できません（call を使います）
diag-jump_in_returning_label = 戻り値の型を持つラベル '{ $name }' の中では、jump できません
diag-call_in_expression = call は、式の途中には書けません（止まりうるので、文・let・= の右辺・return の値の全体か、文の match・if let・while let の対象の全体に書きます）
diag-spawn_in_expression = spawn は、式の途中には書けません（let・= の右辺か、文として書きます）
diag-spawn_yields_label = ブロックを受け取るラベル { $name } は spawn できません（ブロックは別のファイバーでは動けません）
diag-join_next_not_local = 'join_next' を呼べる一覧は、ローカル変数（とそのフィールド）だけです。待っている間に書き換わらないように、先にローカル変数へ入れてください（'let mut hs = …'）
diag-select_else_with_command = 停止型コマンドの腕がある 'select' には、'else' を書けません。コマンドはすぐには終わらないので、いつも 'else' が選ばれます
diag-label_not_value = ブロックを受け取るラベル { $name } は値にできません（値にできるのは、ブロックを受け取らないラベルだけです）
diag-wait_in_expression = { $what } は、式の途中には書けません（待つので、文・let・= の右辺・return の値の全体か、文の match・if let・while let の対象の全体に書きます）
diag-not_allowed_in_defer = { $what ->
        [plain] 素の行
        [quote] 引用行
        [choice] 選択肢
       *[other] '{ $what }'
    } は、defer の本体には書けません（本体はブロックを抜けるときに動くので、止まる・待つ・呼ぶ・本体の外へ抜ける文は書けません）
diag-call_without_value = '{ $name }' は戻り値を持たないので、受け取る値は () です
diag-missing_return = ラベルか fn '{ $name }' は戻り値の型を持ちますが、return しないまま末尾に達することがあります
diag-missing_return_value = このラベル（か fn）は戻り値の型（{ $expected }）を持つので、return に値が要ります
diag-unexpected_return_value = このラベル（か fn）は戻り値の型を持たないので、return に値は書けません
diag-label_falls_through = ラベル '{ $name }' は開始ラベルではなく、どこからも call・jump されず、末尾が jump・return・end で終わっていません
diag-start_label_not_startable = 開始ラベル '{ $name }' は、そのままでは始められません：{ $reason ->
    [yields] ブロックを受け取るラベルは、'call' でしか呼べません
   *[other] 既定値のない引数があります（既定値を付けるか、ホストから引数を渡して始めてください）
}
diag-unterminated_quote = 引用の「 が、」 で閉じていません
diag-unclosed_bracket = 開き括弧 '{ $open }' が閉じていません
diag-text_after_quote = 」 の後ろに、空白と安定 ID 以外の文字があります
diag-once_without_id = 'once' を付けた選択肢には、安定 ID（#id）が要ります
diag-empty_choice = 'choice' に選択肢が 1 つもありません
diag-schema_name_outside_migrations = '{ $name }'（版つきのスキーマの名前）は、migrations モジュールの中でだけ書けます
diag-invalid_schema_file = 凍結スキーマのファイル '{ $path }' の名前かヘッダが正しくありません
diag-duplicate_migrations = 移行のファイルが 2 つ以上あります（'{ $path }'）。1 つにまとめてください
diag-misplaced_migrations = 移行のファイル '{ $path }' は、探すディレクトリの直下に置いてください
diag-legacy_migration_file = '{ $path }' は旧い名前です。移行のファイルは 名前.migrations.yomi、凍結スキーマは schema/vN.schema.yomi に名前を変えてください
diag-schema_hash_mismatch = 凍結スキーマ v{ $version } の内容が、記録したハッシュと合いません（凍結スキーマは手で直さないでください）
diag-duplicate_migrate = 'migrate { $version }' のブロックが複数あります
diag-invalid_migrate_version = 'migrate { $version }' は正しくありません（版は 2 以上です）
diag-invalid_min_save_version = 'min_save_version { $version }' は正しくありません（先頭に 1 回だけ、1 以上で現在の版以下の値を書きます）
diag-unknown_schema_name = '{ $name }' は、版 { $version } のスキーマにありません
diag-migrate_kind_mismatch = rename で、'{ $name }' を save var と persistent var の間で移せません
diag-migrate_type_mismatch = '{ $name }' の型は { $found } と書かれていますが、スキーマでは { $expected } です
diag-rename_type_mismatch = '{ $name }' への rename の旧い変数と新しい変数の型が違います（旧い変数は { $expected }、新しい変数は { $found }）
diag-duplicate_migrate_target = '{ $name }' を、この migrate の中で 2 回扱っています
diag-missing_field_default = '{ $name }' を捨てていますが、新しい型の同じ名前のフィールドに既定値がありません
diag-convert_type_needs_args = convert type には、'{ $name }' の型引数を書いてください（{ $name }<int> など）
diag-convert_type_recursive = '{ $name }' は自分自身を含むので、convert type で変換できません
diag-migrate_impure_expr = 変換の式には、{ $what ->
    [fn] fn の呼び出し
    [variable] 変数
    [host_variable] ホストの変数
    [command] コマンド
    [random] 乱数
    [seen] 'seen'
    [visited] 'visited'
   *[other] '{ $what }'
}を使えません
diag-missing_frozen_schema = 版 { $version } の凍結スキーマがありません
diag-missing_migrate = 'migrate { $version }' のブロックがありません（変更がなければ、空のブロックを書きます）
diag-migrate_foreign_package = '{ $name }' はパッケージ '{ $package }' のものです（'crate' はルートのパッケージ。パッケージの移行と凍結スキーマには、そのパッケージの変数・型・モジュールだけを書けます）
diag-unhandled_type_change = '{ $name }' の型が版 { $version } で変わりましたが、migrate が扱っていません
diag-schema_changed_since_freeze = 版 { $version } を凍結したあとにスキーマが変わりましたが、より新しい migrate がありません
diag-ambiguous_identity = identity '{ $name }' が複数の use 先にあります: { $candidates }（モジュール::名前 で書き分けます）
diag-identity_typo = '{ $name }' は宣言された identity ではないので、素の行として扱います
diag-unknown_position = seen に渡した位置 '{ $position }' は、台本にありません
diag-unknown_label_literal = visited に渡したラベル '{ $label }' は、台本にありません
diag-non_exhaustive_match = match がすべての値を網羅していません（足りないもの: { $missing }）
diag-repeated_tuple_index = { $name } に .番号 を 3 か所以上使っています。let (a, b) = { $name } で分解するか、struct にしてください
diag-unreachable_pattern = この腕は、前の腕がすでに網羅しているので、選ばれることがありません
diag-unknown_field = 型 '{ $type }' にフィールド '{ $name }' はありません
diag-unknown_variant = 型 '{ $type }' にバリアント '{ $name }' はありません
diag-path_after_value = '{ $type }' は型ではないので、後ろに '::{ $name }' は書けません（値のフィールド・メソッドは '.' で書きます）
diag-missing_field = '{ $type }' のリテラルに、フィールド '{ $name }' がありません
diag-duplicate_field = フィールド '{ $name }' が 2 度書かれています
diag-recursive_type = 型 '{ $name }' は、既定値を作るのに自分自身が要ります（自分自身は、list・map・Option の中か、最初でない enum のバリアントで持ちます）
diag-cannot_infer_type = この式の型を決められません（型注釈か、型引数を付けます。例: `let xs: list<int> = []`・`f::<int>()`）
diag-unknown_method = 型 '{ $type }' にメソッド '{ $name }' はありません{ $name ->
    [unwrap] （let … else・if let・match・'?'・unwrap_or で書きます）
    [expect] （let … else・if let・match・'?'・unwrap_or で書きます）
    [as_str] （'str' はそのまま使えます。'.as_str()' は要りません）
    [iter_mut] （list・map の要素は、for x in &mut 場所 で書き換えます）
    [values_mut] （map の値は、for (k, v) in &mut 場所 で書き換えます）
    [get_mut] （要素は、場所[添字] に直接書くか、&mut 場所[添字] を渡して書き換えます）
    [as_mut] （中身は、if let Some(x) = &mut 場所 で書き換えます）
    [to_owned] （'str' は値で、写して渡ります。'.to_owned()' は要りません。'.to_string()' でも書けます）
   *[other] {""}
}
diag-ambiguous_method = '{ $name }' に当たる関数が複数あります：{ $candidates }
diag-question_outside_fn = '?' は、戻り値の型が Option か Result の fn・ラベルの本体の中だけで書けます
diag-question_return_type = { $reason ->
    [lambda] ラムダ式の戻り値の型に合わないので、'?' は使えません（Option の '?' は戻り値が Option、Result の '?' は戻り値が Result のラムダ式で使えます）
    [label] ラベル '{ $name }' の戻り値の型に合わないので、'?' は使えません（Option の '?' は戻り値が Option、Result の '?' は戻り値が Result のラベルで使えます）
   *[fn] fn '{ $name }' の戻り値の型に合わないので、'?' は使えません（Option の '?' は戻り値が Option、Result の '?' は戻り値が Result の fn で使えます）
}
diag-question_no_from = '?' はエラーの型 '{ $from }' を '{ $to }' に変えられません（impl From<{ $from }> for { $to } を書くか、map_err で変えます）
diag-conflicting_impl = '{ $type }' の '{ $trait }' の impl が、すでにある実装と重なっています（impl From<A> for B があれば A は Into<B> を満たし、どの型も自分自身の From を満たします）
diag-let_else_not_diverging = 'let … else' の else は、すべての経路で抜けなければなりません（return・jump・end・break・continue）
diag-never_returns = fn かラベル '{ $name }' は戻り値の型が '!' ですが、return するか末尾に達することがあります
diag-misplaced_never_type = '!' は、fn とラベルの戻り値の型にだけ書けます（トレイトの fn には書けません）
diag-invalid_let_condition = 条件の 'let' は、'if'・'while' の条件の一番外で '&&' でつないだ項にだけ書けます（'( )' の中・'||' の項・式の途中には書けません）
diag-refutable_pattern = { $reason ->
    [nested] この let の中に書けるのは、名前と '_' だけです。中の値をさらに分解するときや、値と比べるときは、match か let … else で書きます
   *[no_match] ここには、合わないことがあるパターンを書けません（合わないときの扱いは、let … else か match で書きます）
}
diag-if_without_else = 値として使う if には else が必要です
diag-value_block_without_value = ブロックの最後に、値になる式を書いてください
diag-not_allowed_in_value_block = 値になるブロックの中には { $what ->
        [plain] 素の行
        [quote] 引用行
        [choice] 選択肢
       *[other] '{ $what }'
    } を書けません
diag-block_argument_type = { $name } にはブロック引数を渡せません（最後の引数の型が { $type } で、list でも関数の型でもありません）
diag-block_params_not_allowed = { $name } のブロック引数は list を集めるので、引数を書けません
diag-yield_outside_yields_label = yield は、yields を宣言したラベル（ブロックを受け取るラベル）の中にだけ書けます
diag-missing_label_block = { $name } はブロックを受け取るラベルです。call のあとにブロックを書いてください
diag-unexpected_label_block = { $name } はブロックを受け取らないラベルなので、ブロックを付けて呼べません
diag-not_allowed_in_label_block = call のブロックの中には { $what ->
        [plain] 素の行
        [quote] 引用行
        [choice] 選択肢
       *[other] '{ $what }'
    } を書けません
diag-block_argument_in_head = let … else の右辺に、複数行のブロック引数（{ $name }）を書けません。呼び出しを ( ) で囲んでください
diag-brace_kind_mismatch = { $expected ->
    [variant_fields] { $name } はフィールドに名前のある列挙子です。{ $name } {"{"} 名前: 値, … {"}"} の形で書きます
    [variant_args] { $name } はフィールドに名前のない列挙子です。{"{"} … {"}"} ではなく、引数を ( ) で書くか、名前だけを書きます
    [not_struct] { $name } は struct ではない型なので、{"{"} … {"}"} のリテラルでは値を作れません
    [struct] { $name } は型なので、{"{"} … {"}"} は struct のリテラルです。フィールドを「名前: 値」か「名前」で、, で区切って書きます
   *[block] { $name } は型ではないので、{"{"} … {"}"} はブロック引数です。項目は改行か ; で区切り、フィールドの形（名前: 値）は書けません
}
diag-stop_in_block_argument = 集めるブロックに { $what ->
        [plain] 素の行
        [quote] 引用行
        [choice] 選択肢
       *[other] '{ $what }'
    } を書けるのは、その呼び出しが文の全体（let・= の右辺、@ の文、外側の集めるブロックの行）のときだけです
diag-unused_block_value = この式の値は使われません（値になるのは、関数のブロック・fn の本体・ブロック式の最後の行だけです）
diag-spread_outside_collect = '..' の行は、集めるブロックの中にだけ書けます（関数のブロック・値のブロックには書けません）
diag-or_pattern_bindings = '|' のどの選択肢でも、'{ $name }' を同じ型で束縛してください
diag-const_cycle = 定数が循環しています：{ $names }
diag-const_eval_failed = 定数の計算が失敗します：{ $error }
diag-const_eval_failed-too_deep = const fn の呼び出しが深すぎます
diag-assign_to_const = '{ $name }' は定数なので、変えられません
diag-assign_to_immutable = '{ $name }' は書き換えられません（{ $decl_line } 行 { $decl_col } 桁の宣言に mut を付けます）
diag-legacy_sort_value = { $method ->
    [dedup] '{ $method }()' はその場で重複を除き、値を返しません（文として書きます）
   *[other] '{ $method }()' はその場で書き換え、値を返しません。新しい列は '{ $new }()' で作ります
}
diag-unqualified_variant_pattern = '{ $type }' のバリアント '{ $name }' は型名をつけて '{ $expected }' と書きます
diag-assign_in_lambda = ここでは '{ $name }' を変えられません。ラムダ式の本体・'select' のコマンドの腕の引数・'spawn' のブロックは、外側の変数の写しを受け取ります
diag-mut_ref_required = '{ $name }' の引数 '{ $arg }' は呼び出し元の場所を書き換えるので、&mut 場所 で渡します
diag-unexpected_mut_ref = { $arg ->
        [value] &mut は、書き換える引数に渡すときと、for・if let・while let・文の match の先頭にだけ書けます
       *[other] '{ $name }' の引数 '{ $arg }' は場所を書き換えないので、&mut を付けずに値で渡します
    }
diag-mut_ref_not_place = '{ $name }' は渡されたものを書き換えるので、場所（変数・フィールド・添字・タプルの要素）を渡します
diag-mut_ref_conflict = { $what ->
        [head] '{ $name }' は、&mut で回している（調べている）場所と重なるので、ここでは書き換えられません（書き換えたあとに、その場所の名前を使わなければ書けます。for の本体では、つねに書けません）
        [alternatives] '{ $name }' は、'|' の選択肢ごとに違う位置の場所を指すので、&mut では束縛できません（選択肢ごとに腕を分けます）
       *[call] 1 つの呼び出しで、'{ $name }' の重なる場所を &mut で 2 回渡しています
    }
diag-stop_in_mut_head = &mut の場所を回す for と、&mut の場所を調べる if let・while let・match の本体では止まれないので、{ $what ->
        [plain] 素の行
        [quote] 引用行
       *[other] '{ $what }'
    } は書けません（本体の外に出すか、&mut を外して、書き換えた値を代入します）
diag-lost_update = '{ $name }' は '{ $place }' の写しなので、この書き換えは '{ $place }' に入らず、あとで読まれもしません（元を書き換えるには、for・if let・match の先頭に &mut { $place } と書くか、場所に直接書きます）
diag-suspicious_assignment = '{ $written }' は、符号を付けた値の代入です。'{ $new }' のつもりなら、そう書きます（この値を代入するときは、'=' の後ろに空白を入れます）
diag-invalid_mut_ref = この引数には &mut を書けません（{ $what ->
    [label] ラベルの引数です
   *[default] 既定値のある引数です
}。場所を書き換えられるのは、fn・トレイトのメソッド・関数の型・ラムダ式の、既定値のない引数だけです）
diag-unsupported_element_type = '{ $method }' は型 { $type } では使えません（並べ替えと min・max は順序のある型、sum・product は数、unique はキーにできる型、dedup は == で比べられる型、unzip は 2 つの組、flatten は list か Option の列、join は str の列が必要です）
diag-destructure_not_struct = let {"{"} … {"}"} で分解できるのは struct だけです（型: { $type }）
diag-int_literal_not_exact = 整数 { $value } は float で正確に表せません（float として使える整数は、絶対値が 2^53 までです）
diag-invalid_tuple = タプルの要素は 12 個までです（{ $len } 個あります）
diag-tuple_index_out_of_range = タプルに { $index } 番の要素はありません（要素は { $len } 個です）
diag-fixed_literal_out_of_range = { $value } は fixed の範囲の外です（fixed は -2^47 以上 2^47 未満）
diag-invalid_map_key = map のキーにできない型です: { $type }（キーにできるのは、int・fixed・str・bool・char・Identity・タプルと、それらだけを持つ struct・enum です。Eq を自分で impl した型はキーにできません）
diag-not_allowed_in_fn = fn の中には { $what ->
        [plain] 素の行
        [quote] 引用行
        [choice] 選択肢
       *[other] '{ $what }'
    } を書けません（fn は値を計算するだけです。表示・待ち・選択は label に書き、call で呼びます）
diag-assign_in_fn = fn の中から変数 '{ $name }' へ書けません（読むだけです。書けるのは、fn 自身のローカル変数です）
diag-unknown_function = 宣言されていない関数です: '{ $name }'{ $name ->
    [print] （文字を出すときは、label の中で @ui::say("…") と書きます）
    [println] （文字を出すときは、label の中で @ui::say("…") と書きます）
    [max] （メソッドで a.max(b) と書きます）
    [min] （メソッドで a.min(b) と書きます）
   *[other] {""}
}
diag-deprecated_command_name = コマンド { $name } は非推奨です。{ $new } を使ってください
diag-repl_not_allowed = REPL の入力には { $what ->
    [stable_id] 安定 ID の #id
   *[other] '{ $what }'
} を書けません
diag-fn_not_saveable = { $what ->
    [var] 反復子を持つ型 { $type } の値は、モジュールの変数に置けません（セーブに入りません。.collect() した list なら置けます）
    [persistent] 流れ・チャネルの手札を持つ型 { $type } の値は、persistent の変数に置けません（1 回の実行のものなので。save の変数には置けます）
    [lambda] ラムダ式は、型 { $type } のモジュールの変数に入れられません（本体を直すと古いセーブから戻せなくなるので）。名前のある fn を書いて、その名前を入れてください
   *[repl] 関数の値を持つ型 { $type } の値は、REPL の変数に置けません
}
diag-str_unit_changed = 'str' の '{ $method }' は、Rust と同じくバイトで数える（または 'char' を返す）ようになりました。変更の前に書いたものは '{ $new }' にします
diag-iter_held_in_loop = 反復子 { $type } を持ったまま、ループの中で止まります。この停止点のセーブは、回るたびにロードのための入力を 1 つ足します（.collect() した list を回すと増えません）
diag-unknown_loop_label = 囲むループにラベル '{ $name }' がありません
diag-empty_range_pattern = { $start } から { $end } までの範囲のパターンに合う値がありません
diag-deprecated_builtin = 組み込みの { $name } は非推奨です。{ $new } を使ってください
diag-deprecated_syntax = { $what ->
    [pub_super] 'pub(super)' は非推奨で、なくなります。'pub(crate)' と書くか、何も付けずに非公開にしてください（下のモジュールからは使えます）
    [pub_self] 'pub(self)' は非推奨で、なくなります。付けずに書いてください（意味は同じです）
    [pub_in] 'pub(in …)' は非推奨で、なくなります。'pub(crate)' と書くか、何も付けずに非公開にしてください（下のモジュールからは使えます）
    [scope] 'scope' は非推奨で、なくなります。'spawn' の手札を変数に受け、'defer h.cancel()' で終わらせるか、'join h' で待ってください
    [spawn_block] ブロックの 'spawn' は非推奨で、なくなります。ブロックをラベルにして、'spawn 名前(…)' で始めてください
    [broadcast] 'broadcast' は非推奨で、なくなります。受ける側ごとに 'channel()' を作り、それぞれに送ってください
    [subscribe] 'subscribe' は非推奨で、'broadcast' と一緒になくなります。受ける側ごとに 'channel()' を作ってください
    [lagged] 'lagged' は非推奨で、'broadcast' と一緒になくなります。'channel(n)' の 'try_send' は、満杯のとき false を返します
    [select_send] 'select' の 'send' の腕は非推奨で、なくなります。'select' の外で 'send' か 'try_send' で送ってください
   *[select_guard] 'select' の腕の 'if' は非推奨で、なくなります。'select' の外の 'if' で分けてください
}
diag-deprecated_item = { $name } は非推奨です
diag-deprecated_item-since = （{ $since } から）
diag-deprecated_item-note = 。{ $note }
diag-invalid_attribute = 属性 #[{ $name }] の書き方が違います（#[deprecated]・#[deprecated = "理由"]・#[deprecated(since = "…", note = "…")]・#[non_exhaustive]・#[test]・#[history(local)]・#[explore(skip)]・#[requires(条件)]・#[ensures(|r| 条件)] のどれかで書きます）
diag-duplicate_attribute = 属性 #[{ $name }] を、この宣言に 2 回書いています
diag-misplaced_attribute = { $name ->
    [invariant] 属性 #![invariant] は、ここには書けません（モジュールのファイルの先頭、宣言の前に書きます）
   *[other] 属性 #[{ $name }] は、ここには書けません（付けられる宣言の前の行に書きます）
}
diag-contract_side_effect = { $what ->
    [random] 契約の条件では乱数を使えません（'{ $name }'）
    [write] 契約の条件では '{ $name }' を書き換えられません
    [command] 契約の条件では、定数でないコマンド '{ $name }' を呼べません
    [lambda] 契約の条件にはラムダを書けません
    [block] 契約の条件にはブロックを書けません
    [mut_ref] 契約の条件には &mut を書けません
    [question] 契約の条件に '?' は書けません（確かめている関数から抜けてしまうため。'unwrap_or'・'is_some'・'match' を使ってください）
   *[other] 契約の条件には '{ $name }' を書けません
}
diag-old_outside_ensures = old(…) は #[ensures] の条件の中だけで使えます
diag-invalid_test_fn = テスト '{ $name }' は{ $reason ->
    [params] 引数をとれません
    [type_params] 型引数をとれません
    [return] 戻り値の型を持てません（テストは () を返します）
    [yields] ブロックを受け取れません
   *[const] const fn にできません
}
diag-explore_skip_return = ラベル '{ $name }' の戻り値の型 { $type } からは、探索で試す値を作れません（#[explore(skip)] のラベルの戻り値は、なし・bool・データを持たない enum のどれかです）
diag-non_exhaustive_struct = { $name } は #[non_exhaustive] です。そのクレートの外では、リテラルで作れず、パターンには '..' が要ります
diag-missing_text_id = { $kind ->
    [plain] この素の行
    [quote] この引用行
    [choice] この選択肢
   *[command] この @ のコマンドの行
}に安定 ID がありません（require_text_ids が有効なので、訳す文には #id が必要です）
diag-did-you-mean = { $message }（もしかして: { $suggestions }）
editor-action-replace = `{$name}` に置き換える
editor-action-add-missing-arms = 足りない {$count} 個のアームを足す
editor-action-add-id = 安定 ID を足す
editor-action-add-all-ids = このファイルの ID のない {$count} 行に、安定 ID を足す
editor-action-fix-assign_to_immutable = 宣言に mut を付ける
editor-action-fix-unused_mut = mut を消す
editor-action-fix-legacy_sort_value = 新しい書き方に直す
editor-action-fix-unqualified_variant_pattern = `{ $text }` を付ける
editor-action-fix-non_exhaustive_match = 足りないアームを足す
editor-action-fix-stop_call_without_at = '@' を付ける
editor-action-fix-own_module_path = 自分のモジュールの名前を消す
editor-action-fix-module_not_imported = `{ $text }` を足す
editor-action-fix-unknown_module = `{ $text }` に書き換える
editor-action-fix-str_unit_changed = 新しい書き方に直す
editor-action-fix-deprecated_syntax = 残る書き方に直す
editor-action-fix-private_item = 宣言に pub を付ける
editor-action-fix-private_field = フィールドに pub を付ける
editor-action-fix-private_removed = private を消す
editor-action-fix-pub_not_allowed = pub を消す
editor-action-fix-foreign_syntax = `{ $text }` と書く
editor-action-fix-import_hides_builtin_type = この use を消す
editor-action-fix-type_mismatch = join の結果のパターン（Ok・Err）にする
editor-action-fix-possible_missing_dollar = '$' を付ける
editor-action-fix-unknown_name = self:: に書き換える
editor-action-fix-unknown_type = `{ $text }` と書く
editor-rename-invalid-name = 新しい名前は、予約語でない識別子にしてください
editor-rename-not-a-name = 名前の上ではありません
editor-rename-dialect = 方言のファイルの文字を正しく書き換えられないため、名前を変えません
dialect-mapping-line-count = 変換が返した行番号は { $lines } 個ですが、本体のソースは { $core } 行です
dialect-mapping-line = 変換の { $index } 番目の行番号 { $line } が方言のファイルの外です
dialect-mapping-span = 変換の { $index } 番目の範囲が行の外です
dialect-mapping-overlap = 変換の { $first } 番目と { $second } 番目の範囲が重なっています
