// Shared by the board (`main.rs`) and the build script, which compiles the script on the PC: a compiled program is read
// only with a registry that has the same declarations.

/// The registry: the standard packages, and one stop command that shows a line of text.
fn registry() -> Result<yomi_core::Registry, alloc::string::String> {
    let mut reg = yomi_core::Registry::new();
    reg.stop::<(alloc::string::String,), ()>("ui::say")
        .map_err(|e| alloc::format!("{e:?}"))?;
    yomi_std::register_all(&mut reg).map_err(|e| alloc::format!("{e:?}"))?;
    reg.bind(yomi_core::Sugar::Plain, "ui::say")
        .map_err(|e| alloc::format!("{e:?}"))?;
    Ok(reg)
}
