#!/usr/bin/env bash
# 予算（budget.txt）を確かめる：命令の数（count.sh）・起動（startup::*）・セーブとプログラムの大きさ（sizes）・
# no_std の大きさ（examples/embedded のリリースの .text と、.rodata で始まるもの）が、上限を超えないこと。
#
# 使い方:
#   tools/bench/budget.sh               # 全部を測って上限と比べ、超えたものがあれば失敗にする
#   tools/bench/budget.sh --markdown    # 表を Markdown で出す（CI の要約用）
#   tools/bench/budget.sh --update      # 測った値の +10%（切り上げ）で budget.txt を書き換える（予算を決め直すとき）
#   tools/bench/budget.sh --from F      # 測らずに、F（CI の bench か release のログ）の表の「今回」の値を使う
#
# 上限は、リリースと同じ環境の値から作る（命令の数は、C ライブラリのメモリの割り当てなど、環境で変わる）。
# 決め直すときは、GitHub の bench を手動で動かし、そのログで `budget.sh --update --from ログ` を実行する。
#
# 要るもの: count.sh と同じもの（Valgrind・gungraun-runner）、thumbv7em-none-eabihf の target、binutils の size。
# 出力は「名前<TAB>上限<TAB>今回<TAB>余り（%）」。上限のないものは測らない（budget.txt にない名前は無視する）。
set -euo pipefail

dir="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$dir/../.." && pwd)"
update=0
markdown=0
from=""
while [[ $# -gt 0 ]]; do
  a="$1"
  shift
  case "$a" in
    --update) update=1 ;;
    --markdown) markdown=1 ;;
    --from) from="$1"; shift ;;
    *) echo "知らない引数: $a" >&2; exit 2 ;;
  esac
done

mkdir -p "$dir/target"
measured="$dir/target/budget-measured.tsv"
if [[ -n "$from" ]]; then
  # 表の行「| 名前 | 上限 | 今回 | 余り |」。同じ名前が 2 度出たら、後の表（予算との比べ）の値にする
  sed -n 's/^[^|]*| \([a-z_]*::[a-z0-9_:]*\) | [^|]* | \([0-9][0-9]*\) | .*/\1\t\2/p' "$from" |
    awk -F '\t' '{ v[$1] = $2 } END { for (n in v) print n "\t" v[n] }' | sort >"$measured"
else
  "$dir/count.sh" --out "$dir/target/budget-count.tsv"
  cargo run -q --release --locked --manifest-path "$dir/Cargo.toml" --bin sizes >"$dir/target/budget-sizes.tsv"
  # target は examples/embedded/.cargo/config.toml で決まるので、そのディレクトリで作る
  (cd "$root/examples/embedded" && cargo build -q --release --locked)
  elf="$root/examples/embedded/target/thumbv7em-none-eabihf/release/yomi-embedded-example"
  no_std="$(size -A "$elf" | awk '$1 == ".text" || $1 ~ /^\.rodata/ { n += $2 } END { print n }')"
  {
    cat "$dir/target/budget-count.tsv" "$dir/target/budget-sizes.tsv"
    printf 'size::no_std::embedded\t%s\n' "$no_std"
  } | sort >"$measured"
fi

if [[ $update -eq 1 ]]; then
  {
    echo "# 予算の上限（budget.sh）。名前<TAB>上限。命令の数・起動は命令の数、size:: はバイト。"
    echo "# リリースと同じ環境（GitHub の bench）で測った値の +10%（切り上げ）。上限を上げるときは、その理由を残す。"
    awk -F '\t' '{ printf "%s\t%d\n", $1, int(($2 * 11 + 9) / 10) }' "$measured"
  } >"$dir/budget.txt"
  echo "budget.txt を更新した（$(wc -l <"$measured") 件）"
  exit 0
fi

table="$(grep -v '^#' "$dir/budget.txt" | sort | join -t $'\t' -a 1 -e '-' -o '0,1.2,2.2' - "$measured" |
  awk -F '\t' '{
    if ($3 == "-") r = "missing"; else r = sprintf("%+.2f", ($2 - $3) * 100 / $2)
    print $1 "\t" $2 "\t" $3 "\t" r
  }')"

if [[ $markdown -eq 1 ]]; then
  echo "| 名前 | 上限 | 今回 | 余り（%） |"
  echo "| --- | ---: | ---: | ---: |"
  printf '%s\n' "$table" | awk -F '\t' '{ print "| " $1 " | " $2 " | " $3 " | " $4 " |" }'
else
  printf '名前\t上限\t今回\t余り（%%）\n%s\n' "$table"
fi

over="$(printf '%s\n' "$table" | awk -F '\t' '$3 == "-" || $3 + 0 > $2 + 0 { print $1 }')"
if [[ -n "$over" ]]; then
  echo "予算を超えた（または測れなかった）もの:" >&2
  printf '  %s\n' $over >&2
  exit 1
fi
