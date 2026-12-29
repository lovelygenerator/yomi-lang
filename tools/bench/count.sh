#!/usr/bin/env bash
# 命令の数（Callgrind）を数え、基準値（baseline.txt）と比べる。命令の数はマシンの負荷によらないので、コミットの間で比べられる。
#
# 使い方:
#   tools/bench/count.sh                 # 全部を数え、基準値との差を表にする
#   tools/bench/count.sh run             # 名前に「run」を含むものだけ（* を含めば、gungraun のワイルドカードとして渡す）
#   tools/bench/count.sh --update        # 数えた値で baseline.txt を書き換える（意図して変えたとき）
#   tools/bench/count.sh --markdown      # 表を Markdown で出す（CI の要約用）
#   tools/bench/count.sh --out F         # 表を作らず、数えた値（基準値と同じ形）を F に書く
#   tools/bench/count.sh --against F     # baseline.txt の代わりに F と比べる（CI は前のコミットを同じマシンで数えて比べる）
#
# 要るもの: Valgrind と、ライブラリと同じ版の gungraun-runner（`cargo install gungraun-runner --version <版>`）。
# 出力は「名前<TAB>基準値<TAB>今回<TAB>差（%）」。基準値にないものは差を「new」にする。
set -euo pipefail

dir="$(cd "$(dirname "$0")" && pwd)"
update=0
markdown=0
out=""
against="$dir/baseline.txt"
filter=()
while [[ $# -gt 0 ]]; do
  a="$1"
  shift
  case "$a" in
    --update) update=1 ;;
    --markdown) markdown=1 ;;
    --out) out="$1"; shift ;;
    --against) against="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"; shift ;;
    *\**) filter+=("$a") ;;
    *) filter+=("*$a*") ;;
  esac
done

log="$dir/target/count.log"
mkdir -p "$dir/target"
cargo bench -q --manifest-path "$dir/Cargo.toml" --bench count -- "${filter[@]}" >"$log" 2>&1 || {
  tail -40 "$log" >&2
  exit 1
}

# 「count::グループ::関数 id:引数」の行と、その下の「Instructions: 数|…」の行を、「グループ::関数::id<TAB>数」にする
# 色の制御文字（CI の CARGO_TERM_COLOR=always などで付く）を外してから読む
current="$(sed 's/\x1b\[[0-9;]*m//g' "$log" | awk '
  /^count::/ { split($1, p, "::"); id = $2; sub(/:.*/, "", id); name = p[2] "::" p[3] "::" id; next }
  /^  Instructions:/ { v = $2; sub(/\|.*/, "", v); print name "\t" v }
' | sort)"
if [[ -z "$current" ]]; then
  echo "数えたものがない（絞り込みに合う名前がないか、出力を読めなかった。記録は $log）" >&2
  exit 1
fi

if [[ -n "$out" ]]; then
  printf '%s\n' "$current" >"$out"
  exit 0
fi

if [[ $update -eq 1 ]]; then
  if [[ ${#filter[@]} -gt 0 && -f "$dir/baseline.txt" ]]; then
    # 絞り込んだときは、数えたものだけを置き換える
    current="$(join -t $'\t' -v 1 "$dir/baseline.txt" <(printf '%s\n' "$current"); printf '%s\n' "$current")"
    current="$(printf '%s\n' "$current" | sort)"
  fi
  printf '%s\n' "$current" >"$dir/baseline.txt"
  echo "baseline.txt を更新した（$(printf '%s\n' "$current" | wc -l) 件）"
  exit 0
fi

table="$(join -t $'\t' -a 2 -e '-' -o '0,1.2,2.2' "$against" <(printf '%s\n' "$current") |
  awk -F '\t' '{
    if ($2 == "-") d = "new"; else d = sprintf("%+.2f", ($3 - $2) * 100 / $2)
    print $1 "\t" $2 "\t" $3 "\t" d
  }')"

if [[ $markdown -eq 1 ]]; then
  echo "| 名前 | 基準値 | 今回 | 差（%） |"
  echo "| --- | ---: | ---: | ---: |"
  printf '%s\n' "$table" | awk -F '\t' '{ print "| " $1 " | " $2 " | " $3 " | " $4 " |" }'
else
  printf '名前\t基準値\t今回\t差（%%）\n%s\n' "$table"
fi
