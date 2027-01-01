# yomi-contract

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-contract/README.ja.md)

Contracts for Yomi scripts, checked without changing the scripts. A contract file (`name.contract.yomi`) names a module and states what it must keep to:

```text
contract approval for approval {
    invariant amount >= 0           // true at every stop point, idle state and the end
    ensures request != ""           // true at the end
    protocol @shop::approve returns true before @shop::pay   // the order of the stops (and answers)
    protocol @shop::ask leads to @shop::pay     // checked at the end of each path
    reach approved where amount > 0 // some path gets there (the shortest one is the evidence)
    terminates within 10            // every path ends within 10 answers
    can always end                  // the end can be reached from every state
    modifies request, amount        // the module variables its labels may write
    label review {
        uses json::get_int          // the commands the label (and the fns it calls) may call
        modifies amount
        requires amount >= 0        // true each time the label is entered (with its parameters)
    }
    event submitted = {"amount": 0} // answers to try while exploring
    input shop::ask_amount in -100..=100
}
```

- `uses` and `modifies` are checked against the compiled program, without running it (`check_static`).
- The other rules are checked while the branches of the script are explored (`ContractHost`, an `ExploreHost` of `yomi_core::tools::explore`). A broken rule comes back with a shortest path to it: the seed, the answers, and the module variables at that point. A `reach` line met comes back with a shortest path that gets there (`reach_outcomes`). The rules that no path put to the test, which are not shown to hold, are in `untried`.
- Stop commands with no other answers can be tried with values made from their type and the literals of the scripts (`auto_answers`).
- A contract can also be built in code (`Contract::new("approval", "approval").with_invariant("amount >= 0")`) and written as a contract file (`to_source`).
- `format` puts a contract file in its standard form (the order of the lines and the comments are kept), and `editor` gives editors the names on its lines, what can be completed at a position and its outline.
- Contracts name only what compiled programs keep (modules, labels, module variables, commands, stop points), so the same contract applies to modules written in the core language, the script DSL or a dialect.

The `yomi` command runs all of this as `yomi verify`. The `yomi` command also formats contract files (`yomi fmt`) and serves them to editors (`yomi lsp`). The specification is `spec/dsl/contract/` (the contract files) and `spec/host/22-contract.md` (the API) in the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese).

The API and the file format are unstable while the version is 0.x.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
