# 06 Working with JSON

Data from outside and results returned by AI agents are usually JSON. The `json` package works in two ways. When the shape is known, it **reads and writes typed values** of your `struct`s and `enum`s (see "Typed reading and writing" below). When the shape is not known, or you only need a part, JSON stays **as a string**, and the package takes values out **by a path**.

```yomi script
use std::json

label start {
    let data = "{\"title\":\"モニター\",\"amount\":120000,\"items\":[{\"name\":\"arm\"}]}"
    match json::get_int(data, "amount") {
        Some(amount) => {
            金額は${amount}円です。
        }
        None => {
            金額が読めません。
        }
    }
    match json::get_str(data, "items[0].name") {
        Some(name) => {
            最初の品目は${name}です。
        }
        None => {
            品目がありません。
        }
    }
    end
}
```

## Paths

| Written as | Meaning |
| --- | --- |
| `""` | The whole document |
| `a.b` | A key of an object |
| `items[0]` | An index of an array (from 0) |
| `["x.y"]` | A key that contains `.` or the like (quoted) |

They can be chained: `items[0].name`, `a["x.y"][2]`.

## Reading

When a value cannot be read (the JSON is not valid, there is no value at the path, or the type differs), the result is `None`, not a runtime error. The script always handles it with `match`.

| Function | Returns | Meaning |
| --- | --- | --- |
| `json::get_str(s, path)` | `Option<str>` | A string value |
| `json::get_int(s, path)` | `Option<int>` | An integer value (`1.5` and `1e3` are `None`) |
| `json::get_float(s, path)` | `Option<float>` | A number value (integers too) |
| `json::get_bool(s, path)` | `Option<bool>` | A boolean value |
| `json::get_raw(s, path)` | `Option<str>` | The value as a JSON string. Take out an array or object and pass it to the next call |
| `json::kind(s, path)` | `Option<str>` | `"null"`, `"bool"`, `"number"`, `"string"`, `"array"` or `"object"` |
| `json::len(s, path)` | `Option<int>` | The number of elements of an array, or of keys of an object |
| `json::keys(s, path)` | `Option<list<str>>` | The keys of an object (in code point order) |
| `json::has(s, path)` | `bool` | There is a value at the path (`null` is a value) |
| `json::valid(s)` | `bool` | Whether it is valid JSON |

## Writing

Writing is minimal. Values are given as JSON strings; wrap a string with `json::quote`.

```yomi script
use std::json

label start {
    let doc = "{\"status\":\"pending\"}"
    match json::set(doc, "status", json::quote("approved")) {
        Some(updated) => {
            ${updated}
        }
        None => {
            更新できませんでした。
        }
    }
    end
}
```

- `json::set(s, path, value)` returns the document with the value at the path replaced. For an object key, it is added if missing. For an array, an existing index is replaced, and the index equal to the length appends. Keys on the way are not made automatically.
- `json::remove(s, path)` returns the document without the value.
- The output is compact, with keys in code point order (the order of the document is not kept).

## Typed reading and writing

With a `struct` or `enum` declared, `json::from_str` makes a value of that type from JSON, and `json::to_string` turns a value into JSON. The form is the default of Rust's `serde_json`, so the values match Rust types with `#[derive(Serialize, Deserialize)]` on the host.

```yomi script
use std::json

struct Item { name: str, price: int, tags: list<str> = [] }
enum Rarity { Common, Rare(int) }
struct Shop { items: list<Item>, rarity: Rarity, note: Option<str> }

fn load(s: str) -> Result<Shop, json::Error> {
    let shop: Shop = json::from_str(s)?
    return Ok(shop)
}

label start {
    match load("{\"items\":[{\"name\":\"Herb\",\"price\":10}],\"rarity\":{\"Rare\":2}}") {
        Ok(shop) => {
            "Items: ${shop.items.len()}"
            ${json::to_string(shop)}
        }
        Err(e) => {
            "Cannot read it (${e.kind}, ${e.path})."
        }
    }
    end
}
```

- The type to read comes from where the value goes (`let shop: Shop = …`, the return type). When it cannot be decided, it is the compile error `cannot_infer_type`.
- A missing field takes its default value (`= []`), or `None` for an `Option`; otherwise it is an `Err` (`MissingField`). Unknown keys are ignored.
- An `enum` is `"Common"` without arguments and `{"Rare": 2}` with them.
- Errors are `json::Error`, with a kind (`kind`) and a place (`path`, in the path notation above, such as `items[0].price`).
- The types that can be read and written meet `Serializable`. Function values, `Iter`, types with fields the host hides and `map`s whose keys are not `str` or `int` cannot (the compile error `constraint_not_met`).
- `json::to_string_pretty` returns indented JSON.

## Limits

- Nesting goes up to 128 levels. A deeper document is treated as not valid (`None`, `false`).
- Integers beyond `u64` are read as `float` (digits may be lost).

The full rules are in [packages/json.md](../../spec/packages/json.md).

## Next

On to [07 Running safely](07-running-safely.md).
