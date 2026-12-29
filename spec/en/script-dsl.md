# The script DSL: an English summary

This is a summary of [`spec/dsl/script/`](../dsl/script/README.md), the specification of the script DSL, which is written in Japanese. The chapters below have the same numbers as the full text, and each links to it. Where this summary and the full text differ, the full text is right.

The script DSL (files named `name.script.yomi`) is a domain-specific language for dialogue, layered on [the core language](language.md). It has the whole core language, plus lines of text, quote lines with a speaker, options written as text, stable IDs, `jump`, `once` and `seen`. A script DSL file stops, saves, resumes and reproduces just like a core language file: each line of text is a stop point.

```yomi
identity guide = "Guide"
save var gold: int = 50

label start {
    guide "What will you buy?"
    choice {
        "Herb (10 G)" if gold >= 10 #herb => {
            gold -= 10
            guide "Thank you."
        }
        "Nothing" once #leave             => guide "Come again."
    }
    jump farewell
}

label farewell {
    "See you."
    end
}
```

## 1. Lines of the script DSL

[Full text](../dsl/script/01-lines.md).

- **Classifying lines** ([1.1](../dsl/script/01-lines.md#11-行の判定)): lines are classified as in the core language first; the lines left over are quote lines and plain lines.
- **Quote lines** ([1.2](../dsl/script/01-lines.md#12-引用行)) give a speaker (an `identity`) and a line, in either of two forms: `guide "Good morning."` or `案内人「おはよう」`. A line that is one `"…"` or `「…」` is a quote line without a speaker. A quote line may go on over several lines.
- **Plain lines** ([1.3](../dsl/script/01-lines.md#13-素の行)) are text without a speaker or quotes (`The gate opens.`).
- **Stable IDs** ([1.4](../dsl/script/01-lines.md#14-安定-id)): `#name` at the end of a line names its stop point. It is the key of translation tables and finds the place of a save after the script was edited. A `call` can have one too (`call shop(30) #buy`): it finds the caller of a save made inside the called label.
- **Text** ([1.5](../dsl/script/01-lines.md#15-本文)) is read with its own rules, apart from code: `${expr}` interpolates, and a few escapes (`\「`, `\"`, `\#`, …) are read.
- **Differences in core syntax** ([1.6](../dsl/script/01-lines.md#16-コア言語の構文の台本dslでの違い)): in `choice`, an option can be text (`「Accept」 #accept => …` or `"Accept" #accept => …`), which is translated like other text. `once` shows an option until it is chosen once; it needs a stable ID.
- **`jump`** ([1.7](../dsl/script/01-lines.md#17-遷移jump)) leaves the current label for the start of another one and does not come back (unlike `call`). It can only be written in script DSL files.

## 2. Expanding the sugar

[Full text](../dsl/script/02-sugar.md). The lines of text are sugar for calls of stop commands. The host binds each kind to a command of its registry: for example, plain lines to `ui::say(text)`, quote lines to `ui::say_as(speaker, text)` and `choice` to `ui::choose(options, ids)`. The text is passed as a string; Yomi only interpolates `${}`, reads the escapes, joins the lines of a multi-line quote line and, when the host gives a translation table, replaces the text by its translation (by stable ID). Markup inside the text is left to the package that shows it.

## 3. The standard form of the script DSL

[Full text](../dsl/script/03-format.md). `yomi fmt` follows [chapter 15 of the core language](../language/15-format.md), keeps the text and the stable IDs as written, and aligns the `=>` of the options of a `choice`.

## 4. Asking what was seen: `seen`

[Full text](../dsl/script/04-seen.md). `seen("label#id")` tells whether the stop point with that stable ID was passed once. It reads the state in the save, so it goes back with a rollback. The core language has `visited(label)` for labels.

## 5. Diagnostic codes of the script DSL

[Full text](../dsl/script/05-codes.md). The codes that only script DSL files give, such as `once_without_id`. Writing script DSL syntax in a core language file is `script_syntax_in_core`.

## Appendix. Grammar

[Full text](../dsl/script/appendix-grammar.md). The grammar that the script DSL adds, in EBNF.
