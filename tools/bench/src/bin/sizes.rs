//! Prints the sizes that the budget keeps (`budget.sh`), one `name<TAB>bytes` line each, sorted by name.

fn main() {
    let mut sizes = yomi_bench::sizes();
    sizes.sort();
    for (name, bytes) in sizes {
        println!("{name}\t{bytes}");
    }
}
