//! The colors that the light and the dark theme are made from, by role. The roles have the names of those of a theme of
//! the package `ui` (`yomi_ui::Roles`).

/// The roles in the light mode: name and color (`#rrggbb`).
pub(crate) const LIGHT: [(&str, &str); 14] = [
    ("surface", "#f8f8f9"),
    ("surface_raised", "#ffffff"),
    ("surface_control", "#dcdee2"),
    ("surface_sunken", "#ffffff"),
    ("on_surface", "#14161a"),
    ("on_surface_muted", "#5e6371"),
    ("outline", "#cccdd3"),
    ("outline_strong", "#7b808e"),
    ("primary", "#3260b1"),
    ("on_primary", "#ffffff"),
    ("primary_soft", "#cadfff"),
    ("danger", "#b61d1d"),
    ("on_danger", "#ffffff"),
    ("focus", "#3260b1"),
];

/// The roles in the dark mode: name and color (`#rrggbb`).
pub(crate) const DARK: [(&str, &str); 14] = [
    ("surface", "#14161a"),
    ("surface_raised", "#202127"),
    ("surface_control", "#2b2e35"),
    ("surface_sunken", "#0a0b0e"),
    ("on_surface", "#eeeef0"),
    ("on_surface_muted", "#9a9ea9"),
    ("outline", "#373a43"),
    ("outline_strong", "#5e6371"),
    ("primary", "#3260b1"),
    ("on_primary", "#ffffff"),
    ("primary_soft", "#1b386c"),
    ("danger", "#b61d1d"),
    ("on_danger", "#ffffff"),
    ("focus", "#639cff"),
];
