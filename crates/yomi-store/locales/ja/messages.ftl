# 診断・エラーの文面（feature `messages`）。

std-error-store-invalid_name = 「{ $name }」は、表・列の名前にできない（英字・数字・_ で、数字で始めない）
std-error-store-not_a_cell = { $type } の値は、列と比べられない（数・bool・str・それらの Option・引数のない列挙子を使う）
std-error-store-no_id = { $type } は行にできない（フィールド id: int を持つ struct を使う）
std-error-store-not_a_number = { $type } の値は、列に足せない（int か float を使う）
